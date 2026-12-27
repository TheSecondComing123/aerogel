//! File contents stay with the sender until a room participant requests them.
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use futures_util::StreamExt;
use livekit::data_stream::api::{ByteStreamReader, SendTextOptions, StreamByteOptions, StreamReader, StreamWriter, TextStreamReader};
use livekit::e2ee::EncryptionType;
use livekit::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout, timeout_at};

use crate::{Event, wire::CHAT};

pub const MAX_BYTES: usize = 10 * 1024 * 1024;
const MAX_OFFER_BYTES: usize = 20 * 1024 * 1024;
const MAX_OFFERS: usize = 5;
const MAX_REMOTE: usize = 100;
const MAX_JOBS: usize = 12;
const MAX_CONTROL: usize = 2048;
const LIMIT: Duration = Duration::from_secs(120);
pub const OFFER: &str = "file-offer";
pub const REQUEST: &str = "file-request";
pub const CANCEL: &str = "file-cancel";
pub const BYTES: &str = "file-bytes";
/// Marks a chat message only meant for apps that don't know about files. The others drop it.
pub const NOTE: &str = "file";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileOffer {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(default = "default_mime")]
    pub mime: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Request {
    id: String,
    request_id: String,
}

fn uuid() -> String { uuid::Uuid::new_v4().to_string() }

fn valid_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|value| value.to_string() == id)
}

fn clean_name(name: &str) -> String {
    static UNSAFE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"[\\/:\p{Cc}\p{Cf}\p{Zl}\p{Zp}]").unwrap());
    UNSAFE.replace_all(name, "_").trim().to_owned()
}

fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && name.encode_utf16().count() <= 120 && clean_name(name) == name
}

fn default_mime() -> String { "application/octet-stream".into() }

fn valid_mime(mime: &str) -> bool {
    mime.len() <= 120 && !mime.is_empty() && mime.bytes().all(|b| b.is_ascii_graphic())
}

fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

impl FileOffer {
    fn valid(&self) -> bool {
        valid_id(&self.id) && valid_name(&self.name) && valid_mime(&self.mime)
            && (1..=MAX_BYTES as u64).contains(&self.size)
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    fn matches(&self, data: &[u8]) -> bool {
        self.size == data.len() as u64 && digest(data) == self.sha256
    }
}

impl Request {
    fn valid(&self) -> bool { valid_id(&self.id) && valid_id(&self.request_id) }
}

pub fn control(topic: &str) -> bool { matches!(topic, OFFER | REQUEST | CANCEL) }

pub enum Incoming {
    Offer(FileOffer),
    Request(Request),
    Cancel(Request),
}

pub enum Done {
    Heard(u64, String, Incoming),
    Offered(String, bool),
    Requested(String, bool),
    Sent(String, bool),
    Received(String, Option<Vec<u8>>),
    Ignore,
}

struct Transfer {
    by: String,
    request: Request,
    stop: watch::Sender<bool>,
}
struct Download {
    transfer: Transfer,
    offer: FileOffer,
    deadline: Instant,
    reading: bool,
}
struct Kept {
    offer: FileOffer,
    data: Arc<Vec<u8>>,
}

pub struct Files {
    room: Arc<Room>,
    tx: mpsc::UnboundedSender<Event>,
    sealed: bool,
    local: HashMap<String, Kept>,
    remote: HashMap<(String, String), FileOffer>,
    send: Option<Transfer>,
    receive: Option<Download>,
    recent: VecDeque<(String, String)>,
    epoch: u64,
    away: bool,
    pub jobs: JoinSet<Done>,
}

impl Files {
    pub fn new(room: Arc<Room>, tx: mpsc::UnboundedSender<Event>, sealed: bool) -> Self {
        Self { room, tx, sealed, local: HashMap::new(), remote: HashMap::new(), send: None, receive: None, recent: VecDeque::new(), epoch: 0, away: false, jobs: JoinSet::new() }
    }

    fn encrypted(&self) -> bool {
        self.sealed && encrypted(&self.room)
    }

    fn peer(&self, by: &str) -> bool {
        self.room.remote_participants().contains_key(&ParticipantIdentity::from(by.to_string()))
    }

    fn fail(&self, by: Option<String>, id: String, request_id: Option<String>, message: &str) {
        self.tx.send(Event::FileTransferFailed { by, id, request_id, message: message.into() }).ok();
    }

    fn expired(&self, by: String, id: String) {
        self.tx.send(Event::FileExpired { by, id }).ok();
    }

    pub fn offer(&mut self, name: String, mime: String, bytes: Vec<u8>) {
        let name = clean_name(&name);
        let id = uuid();
        if !self.encrypted() || self.jobs.len() >= MAX_JOBS || self.local.len() >= MAX_OFFERS
            || !valid_name(&name) || bytes.is_empty() || bytes.len() > MAX_BYTES
            || self.local.values().map(|file| file.data.len()).sum::<usize>() + bytes.len() > MAX_OFFER_BYTES {
            return self.fail(None, id, None, "couldn't offer this file. files are limited to 10 MB each and 20 MB per call.");
        }
        let offer = FileOffer { id: id.clone(), name, size: bytes.len() as u64, mime: if valid_mime(&mime) { mime } else { "application/octet-stream".into() }, sha256: digest(&bytes) };
        let text = serde_json::to_string(&offer).unwrap();
        let note = format!("sent a file that needs the newest aerogel: {}", offer.name);
        self.local.insert(id.clone(), Kept { offer, data: Arc::new(bytes) });
        let room = self.room.clone();
        self.jobs.spawn(async move {
            let sent = say(&room, OFFER, &text, None).await;
            if sent {
                let mut options = SendTextOptions::new_with_topic(CHAT);
                options.attributes.insert(NOTE.into(), id.clone());
                room.local_participant().send_text(&note, options).await.ok();
            }
            Done::Offered(id, sent)
        });
    }

    pub fn request(&mut self, by: String, id: String) {
        if !self.encrypted() || !self.peer(&by) || self.receive.is_some() || self.jobs.len() >= MAX_JOBS {
            return self.fail(Some(by), id, None, "a file can't be downloaded right now.");
        }
        let Some(offer) = self.remote.get(&(by.clone(), id.clone())).cloned() else {
            return self.fail(Some(by), id, None, "this file is no longer available.");
        };
        let request = Request { id, request_id: uuid() };
        let (stop, _) = watch::channel(false);
        let transfer = Transfer { by: by.clone(), request: request.clone(), stop };
        self.receive = Some(Download { transfer, offer, deadline: Instant::now() + LIMIT, reading: false });
        let room = self.room.clone();
        self.jobs.spawn(async move {
            let text = serde_json::to_string(&request).unwrap();
            Done::Requested(request.request_id, say(&room, REQUEST, &text, Some(&by)).await)
        });
    }

    pub fn cancel(&mut self, by: String, id: String) {
        let Some(download) = self.receive.as_mut().filter(|d| d.transfer.by == by && d.offer.id == id) else { return };
        let request = download.transfer.request.clone();
        let pending = !download.reading;
        download.transfer.stop.send_replace(true);
        if pending {
            self.receive = None;
            self.fail(Some(by.clone()), id, Some(request.request_id.clone()), "download cancelled.");
        }
        self.cancel_peer(by, request);
    }

    fn cancel_peer(&mut self, by: String, request: Request) {
        if self.jobs.len() >= MAX_JOBS || !self.encrypted() || !self.peer(&by) { return }
        let room = self.room.clone();
        self.jobs.spawn(async move {
            say(&room, CANCEL, &serde_json::to_string(&request).unwrap(), Some(&by)).await;
            Done::Ignore
        });
    }

    pub fn hear(&mut self, mut reader: TextStreamReader, topic: String, by: String) {
        let info = reader.info();
        if !self.encrypted() || info.encryption_type != EncryptionType::Gcm || !self.peer(&by)
            || !info.total_length.is_some_and(|n| n > 0 && n <= MAX_CONTROL as u64)
            || self.jobs.len() >= MAX_JOBS {
            reader.closer().close();
            return;
        }
        let epoch = self.epoch;
        self.jobs.spawn(async move {
            let closer = reader.closer();
            let read = timeout(Duration::from_secs(10), async {
                let mut text = String::new();
                let mut left = MAX_CONTROL;
                while let Some(part) = reader.next().await {
                    let part = part.ok()?;
                    left = left.checked_sub(part.len().max(1))?;
                    text.push_str(&part);
                }
                match topic.as_str() {
                    OFFER => serde_json::from_str::<FileOffer>(&text).ok().filter(FileOffer::valid).map(Incoming::Offer),
                    REQUEST => serde_json::from_str::<Request>(&text).ok().filter(Request::valid).map(Incoming::Request),
                    CANCEL => serde_json::from_str::<Request>(&text).ok().filter(Request::valid).map(Incoming::Cancel),
                    _ => None,
                }
            }).await.ok().flatten();
            closer.close();
            read.map_or(Done::Ignore, |incoming| Done::Heard(epoch, by, incoming))
        });
    }

    pub fn bytes(&mut self, mut reader: ByteStreamReader, by: String) {
        let info = reader.info();
        let accepting = self.encrypted() && self.peer(&by);
        let Some(download) = self.receive.as_mut().filter(|d| accepting && !d.reading && !*d.transfer.stop.borrow()
            && d.transfer.by == by && d.transfer.request.request_id == info.id
            && info.attributes().get("offerId") == Some(&d.offer.id)
            && info.total_length == Some(d.offer.size) && info.encryption_type == EncryptionType::Gcm
            && Instant::now() < d.deadline) else {
                reader.closer().close();
                return;
            };
        download.reading = true;
        let offer = download.offer.clone();
        let request_id = download.transfer.request.request_id.clone();
        let mut stop = download.transfer.stop.subscribe();
        let deadline = download.deadline;
        self.jobs.spawn(async move {
            let closer = reader.closer();
            let read = timeout_at(deadline, async {
                let mut bytes = Vec::with_capacity(offer.size as usize);
                loop {
                    let next = tokio::select! {
                        _ = stop.changed() => return None,
                        next = reader.next() => next,
                    };
                    let Some(part) = next else { break };
                    let part = part.ok()?;
                    if part.is_empty() || bytes.len() + part.len() > offer.size as usize { return None }
                    bytes.extend_from_slice(&part);
                }
                offer.matches(&bytes).then_some(bytes)
            }).await.ok().flatten();
            closer.close();
            Done::Received(request_id, read)
        });
    }

    fn send(&mut self, by: String, request: Request) {
        if self.recent.iter().any(|(peer, id)| peer == &by && id == &request.request_id) { return }
        if self.send.is_some() || self.jobs.len() >= MAX_JOBS || !self.encrypted() || !self.peer(&by) || !self.local.contains_key(&request.id) {
            return self.cancel_peer(by, request);
        }
        let kept = &self.local[&request.id];
        let (offer, data) = (kept.offer.clone(), kept.data.clone());
        self.recent.push_back((by.clone(), request.request_id.clone()));
        if self.recent.len() > 128 { self.recent.pop_front(); }
        let (stop, mut cancelled) = watch::channel(false);
        self.send = Some(Transfer { by: by.clone(), request: request.clone(), stop });
        let room = self.room.clone();
        self.jobs.spawn(async move {
            let sending = async {
                if !encrypted(&room) { return false }
                let mut options = StreamByteOptions::new_with_topic(BYTES);
                options.id = Some(request.request_id.clone());
                options.attributes.insert("offerId".into(), offer.id);
                options.name = Some(offer.name);
                options.mime_type = Some(offer.mime);
                options.total_length = Some(offer.size);
                options.destination_identities = vec![by.into()];
                let Ok(writer) = room.local_participant().stream_bytes(options).await else { return false };
                for part in data.chunks(16 * 1024) {
                    if !encrypted(&room) || *cancelled.borrow() {
                        timeout(Duration::from_secs(1), writer.close_with_reason("cancelled")).await.ok();
                        return false;
                    }
                    let sent = tokio::select! {
                        _ = cancelled.changed() => false,
                        reply = writer.write(part) => reply.is_ok(),
                    };
                    if !sent {
                        timeout(Duration::from_secs(1), writer.close_with_reason("cancelled")).await.ok();
                        return false;
                    }
                }
                if encrypted(&room) && !*cancelled.borrow() { writer.close().await.is_ok() } else { false }
            };
            let sent = timeout(LIMIT, sending).await.unwrap_or(false);
            Done::Sent(request.request_id, sent)
        });
    }

    pub fn done(&mut self, done: Done) {
        match done {
            Done::Offered(id, sent) => {
                if sent && let Some(file) = self.local.get(&id) {
                    self.tx.send(Event::FileOffered { by: self.room.local_participant().identity().to_string(), offer: file.offer.clone() }).ok();
                } else if !sent {
                    self.local.remove(&id);
                    self.fail(None, id, None, "file offer didn't get out.");
                }
            }
            Done::Requested(id, false) => {
                if let Some(download) = self.receive.as_ref().filter(|d| d.transfer.request.request_id == id) {
                    download.transfer.stop.send_replace(true);
                    if !download.reading {
                        let download = self.receive.take().unwrap();
                        self.fail(Some(download.transfer.by), download.offer.id, Some(id), "file request didn't get out.");
                    }
                }
            }
            Done::Heard(epoch, by, incoming) if epoch == self.epoch && self.encrypted() && self.peer(&by) => match incoming {
                Incoming::Offer(offer) => {
                    let key = (by.clone(), offer.id.clone());
                    if self.remote.contains_key(&key) || self.remote.len() >= MAX_REMOTE
                        || self.remote.keys().filter(|(peer, _)| peer == &by).count() >= MAX_OFFERS
                        || self.remote.iter().filter(|((peer, _), _)| peer == &by).map(|(_, file)| file.size).sum::<u64>() + offer.size > MAX_OFFER_BYTES as u64 { return }
                    self.remote.insert(key, offer.clone());
                    self.tx.send(Event::FileOffered { by, offer }).ok();
                }
                Incoming::Request(request) => self.send(by, request),
                Incoming::Cancel(request) => {
                    if let Some(send) = self.send.as_ref().filter(|s| s.by == by && s.request.id == request.id && s.request.request_id == request.request_id) {
                        send.stop.send_replace(true);
                    }
                    if let Some(download) = self.receive.as_ref().filter(|d| d.transfer.by == by && d.transfer.request.id == request.id && d.transfer.request.request_id == request.request_id) {
                        download.transfer.stop.send_replace(true);
                        if !download.reading {
                            let download = self.receive.take().unwrap();
                            self.fail(Some(download.transfer.by), download.offer.id, Some(request.request_id), "file sender cannot send right now.");
                        }
                    }
                }
            },
            Done::Sent(id, sent) => {
                if self.send.as_ref().is_some_and(|s| s.request.request_id == id) {
                    let transfer = self.send.take().unwrap();
                    if !sent { self.cancel_peer(transfer.by, transfer.request); }
                }
            }
            Done::Received(request_id, data) => {
                if self.receive.as_ref().is_some_and(|d| d.transfer.request.request_id == request_id) {
                    let download = self.receive.take().unwrap();
                    if let Some(data) = data.filter(|_| self.peer(&download.transfer.by) && self.encrypted() && !*download.transfer.stop.borrow() && Instant::now() <= download.deadline) {
                        self.tx.send(Event::FileReceived { by: download.transfer.by, id: download.offer.id, request_id, data }).ok();
                    } else {
                        self.fail(Some(download.transfer.by), download.offer.id, Some(request_id), "file download didn't finish.");
                    }
                }
            }
            _ => {}
        }
    }

    pub fn tick(&mut self) {
        if let Some(d) = self.receive.as_ref().filter(|d| Instant::now() >= d.deadline && !d.reading) {
            let (by, id, req) = (d.transfer.by.clone(), d.offer.id.clone(), d.transfer.request.request_id.clone());
            self.receive = None;
            self.fail(Some(by), id, Some(req), "file download timed out.");
        }
    }

    pub fn left(&mut self, by: &str) {
        // Everyone goes when our own line starts over.
        if self.away { return }
        self.epoch = self.epoch.wrapping_add(1);
        let expired: Vec<_> = self.remote.keys().filter(|(peer, _)| peer == by).cloned().collect();
        for (by, id) in expired {
            self.remote.remove(&(by.clone(), id.clone()));
            self.expired(by, id);
        }
        if let Some(send) = self.send.as_ref().filter(|s| s.by == by) { send.stop.send_replace(true); }
        if let Some(download) = self.receive.as_ref().filter(|d| d.transfer.by == by) {
            download.transfer.stop.send_replace(true);
            if !download.reading {
                let download = self.receive.take().unwrap();
                self.fail(Some(download.transfer.by), download.offer.id, Some(download.transfer.request.request_id), "file sender left.");
            }
        }
    }

    /// Offers survive a temporary reconnect; requests do not.
    pub fn reconnecting(&mut self) {
        self.away = true;
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(send) = self.send.as_ref() { send.stop.send_replace(true); }
        if let Some(download) = self.receive.as_ref() {
            download.transfer.stop.send_replace(true);
            if !download.reading {
                let download = self.receive.take().unwrap();
                self.fail(Some(download.transfer.by), download.offer.id, Some(download.transfer.request.request_id), "connection dropped during download.");
            }
        }
    }

    pub fn reconnected(&mut self) {
        self.away = false;
        let gone: Vec<_> = self.remote.keys().map(|(peer, _)| peer.clone()).filter(|peer| !self.peer(peer)).collect();
        for peer in gone { self.left(&peer); }
    }

    pub fn stop(&mut self) {
        if let Some(send) = self.send.as_ref() { send.stop.send_replace(true); }
        if let Some(download) = self.receive.as_ref() { download.transfer.stop.send_replace(true); }
        self.jobs.abort_all();
        self.local.clear();
        self.remote.clear();
        self.send = None;
        self.receive = None;
    }
}

fn encrypted(room: &Room) -> bool {
    room.e2ee_manager().is_dc_encryption_enabled() && room.e2ee_manager().encryption_type() == EncryptionType::Gcm
}

async fn say(room: &Room, topic: &str, text: &str, to: Option<&str>) -> bool {
    if !encrypted(room) { return false }
    let mut options = SendTextOptions::new_with_topic(topic);
    if let Some(to) = to { options.destination_identities = vec![to.to_string().into()]; }
    timeout(Duration::from_secs(10), room.local_participant().send_text(text, options)).await.is_ok_and(|sent| sent.is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offer_metadata_and_digest_are_bounded() {
        let offer = FileOffer { id: uuid(), name: "score.pdf".into(), mime: "application/pdf".into(), size: 3, sha256: digest(b"abc") };
        assert!(offer.valid());
        assert!(offer.matches(b"abc"));
        assert!(!offer.matches(b"abd"), "same-size corruption");
        assert!(!offer.matches(b"abcx"));
        assert!(!FileOffer { name: "../score".into(), ..offer.clone() }.valid());
        assert!(!FileOffer { size: (MAX_BYTES + 1) as u64, ..offer.clone() }.valid());
        assert!(!FileOffer { sha256: "x".repeat(64), ..offer.clone() }.valid());
        assert_eq!(clean_name("path/foo\n.pdf"), "path_foo_.pdf");
        assert_eq!(clean_name("file\u{202e}exe\u{200b}.pdf"), "file_exe_.pdf");
        assert_eq!(clean_name("line\u{2028}para\u{2029}.pdf"), "line_para_.pdf");
        assert!(!valid_name(&"🎹".repeat(61)));
        assert!(valid_name(&"🎹".repeat(60)));
        let request = Request { id: offer.id, request_id: uuid() };
        assert!(request.valid());
        assert!(serde_json::to_string(&request).unwrap().contains("requestId"));
    }
}
