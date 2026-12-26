//! Recording a call as part of being in it: asks and answers, starts and pauses, and picks whom
//! the recorder takes in.
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use livekit::data_stream::api::{SendTextOptions, StreamReader, TextStreamReader};
use livekit::e2ee::EncryptionType;
use livekit::prelude::*;
use rules::spare::Plan;
use tokio::sync::{mpsc, oneshot};

use crate::consent::{self, Consent, Keep, Rec, Word};
use crate::record::{Recorder, Source, Still};
use crate::{Event, Place, View, wire};

pub struct Studio {
    room: Arc<Room>,
    tx: mpsc::UnboundedSender<Event>,
    consent: Consent,
    /// What the app knows.
    told: Option<Rec>,
    /// Where the recording goes, once everyone has said yes.
    place: Option<Place>,
    recorder: Option<Recorder>,
    /// Sent one after the other, as the order matters.
    out: mpsc::UnboundedSender<Vec<Word>>,
    heard: mpsc::UnboundedSender<(String, Word)>,
    pub words: mpsc::UnboundedReceiver<(String, Word)>,
    ticks: u32,
    /// How large everyone is on show, and whether screens are.
    views: HashMap<String, View>,
    shares: bool,
    pub spare: mpsc::UnboundedReceiver<(Plan, Vec<String>)>,
    /// What the sound needs the pictures to do for now.
    plan: Plan,
}

impl Studio {
    pub fn new(room: Arc<Room>, tx: mpsc::UnboundedSender<Event>) -> Self {
        let us = room.local_participant();
        let (out, mut words_out) = mpsc::unbounded_channel::<Vec<Word>>();
        let (heard, words) = mpsc::unbounded_channel();
        let consent = Consent::new(us.identity().to_string());
        tokio::spawn(async move {
            while let Some(words) = words_out.recv().await {
                for word in words {
                    let text = consent::write(&word);
                    let sent = us.send_text(&text, SendTextOptions::new_with_topic(consent::TOPIC));
                    // It is said again anyway.
                    match tokio::time::timeout(Duration::from_secs(5), sent).await {
                        Ok(Ok(_)) => {}
                        Ok(Err(e)) => eprintln!("rec: {e}"),
                        Err(_) => eprintln!("rec: not sent in time"),
                    }
                }
            }
        });
        let (tell, spare) = mpsc::unbounded_channel();
        tokio::spawn(crate::spare::watch(room.clone(), tell));
        Self {
            room, tx, consent, told: None, place: None, recorder: None, out, heard, words, ticks: 0,
            views: HashMap::new(), shares: true, spare, plan: Plan::default(),
        }
    }

    fn say(&self, words: impl IntoIterator<Item = Word>) {
        let words: Vec<_> = words.into_iter().collect();
        if !words.is_empty() {
            self.out.send(words).ok();
        }
    }

    /// How much is recorded.
    fn ms(&self) -> u64 {
        self.recorder.as_ref().map_or(0, Recorder::ms)
    }

    pub fn ask(&mut self, keep: Keep, place: Place) {
        let now = UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as u64;
        if let Some(word) = self.consent.ask(now, keep) {
            self.place = Some(place);
            self.say([word]);
        }
    }

    pub fn stop(&mut self) {
        let word = self.consent.stop();
        self.say(word);
    }

    pub fn answer(&mut self, yes: bool) {
        let word = self.consent.answer(yes);
        self.say(word);
    }

    /// Of the screen that `on` shares, or we do.
    pub fn still(&self, on: Option<String>, to: oneshot::Sender<Still>) {
        let who = match on {
            Some(id) => self.room.remote_participants().remove(&id.into()).map(Participant::Remote),
            None => Some(Participant::Local(self.room.local_participant())),
        };
        let tracks = who.map(|who| who.track_publications()).unwrap_or_default();
        let shared = tracks.into_iter().find(|(_, track)| track.source() == TrackSource::Screenshare);
        if let Some((recorder, (id, _))) = self.recorder.as_ref().zip(shared) {
            recorder.still(id.to_string(), to);
        }
    }

    pub fn receive(&self, mut reader: TextStreamReader, from: String, sealed: bool) {
        let info = reader.info();
        // As with the chat.
        if sealed && info.encryption_type == EncryptionType::None || !wire::valid_size(consent::TOPIC, info.total_length) {
            return eprintln!("rec from {from} can't be right");
        }
        let heard = self.heard.clone();
        tokio::spawn(async move {
            let text = wire::read_text(&mut reader, consent::TOPIC).await;
            if let Some(word) = text.and_then(|text| consent::read(&text)) {
                heard.send((from, word)).ok();
            }
        });
    }

    pub fn hear(&mut self, from: String, word: Word) {
        // Not from someone who has left since.
        if let Some(who) = self.room.remote_participants().get(&from.clone().into()) {
            let word = self.consent.hear(&from, who.attributes().contains_key("host"), word);
            self.say(word);
        }
    }

    /// Looks at what happens in the room, on its way past.
    pub fn notice(&mut self, event: RoomEvent) -> RoomEvent {
        match &event {
            RoomEvent::ParticipantConnected(_) => {
                let words = self.consent.again(self.ms());
                self.say(words);
            }
            RoomEvent::ParticipantDisconnected(who) => {
                self.consent.left(who.identity().as_str());
                self.views.remove(who.identity().as_str());
            }
            RoomEvent::Reconnected => {
                self.consent.away();
                let words = self.consent.again(self.ms());
                self.say(words);
            }
            _ => {}
        }
        event
    }

    /// Once a second.
    pub fn tick(&mut self) {
        self.ticks += 1;
        // Someone may have missed it while their connection was gone.
        if self.ticks.is_multiple_of(5) {
            let words = self.consent.again(self.ms());
            self.say(words);
        }
    }

    /// After anything that happened. `mic` is ours, if it has to be listened to for this, by its
    /// name if it has one.
    pub fn look(&mut self, connected: bool, mic: impl FnOnce() -> Option<Option<String>>) {
        if self.consent.rec.is_none() && self.told.is_none() {
            return;
        }
        if self.recorder.as_ref().is_some_and(Recorder::failed) {
            self.stop();
        }
        let people = self.room.remote_participants();
        let open = connected && self.consent.open(people.keys().map(|id| id.to_string()));
        if open && let Some(place) = self.place.take() {
            let tx = self.tx.clone();
            let done = move |ms, trouble| drop(tx.send(Event::Recorded { ms, trouble }));
            match place().map_err(|e| e.to_string()).and_then(|path| Recorder::start(path, done)) {
                Ok(recorder) => {
                    self.recorder = Some(recorder);
                    self.watch_all();
                }
                Err(e) => {
                    eprintln!("record: {e}");
                    self.tx.send(Event::Failed("couldn't start a file for the recording.")).ok();
                    self.stop();
                }
            }
        }
        let ms = self.ms();
        if let Some(word) = self.consent.turn(open, ms) {
            if let Some(recorder) = &self.recorder {
                recorder.open(open);
            }
            self.say([word]);
        }
        if !self.consent.recording() {
            self.place = None;
            if self.recorder.take().is_some() {
                self.watch_all();
            }
        }
        if let Some(recorder) = &mut self.recorder {
            let mic = mic();
            let (sources, talking) = sources(&self.room, self.consent.rec.as_ref(), mic.is_some());
            recorder.take(sources);
            recorder.mic(mic.filter(|_| talking));
        }
        if self.told != self.consent.rec {
            self.told = self.consent.rec.clone();
            self.tx.send(Event::Recording(self.told.clone())).ok();
        }
    }

    pub fn watch(&mut self, id: String, view: View) {
        self.views.insert(id.clone(), view);
        self.watch_now(&id, view);
    }

    pub fn watch_shares(&mut self, on: bool) {
        self.shares = on;
        self.watch_shares_now();
    }

    pub fn spare_now(&mut self, plan: Plan, stopped: &[String]) {
        self.plan = plan;
        self.watch_all();
        let faces = self.room.remote_participants().into_values().filter(|person| {
            person.track_publications().values().any(|track| {
                track.source() == TrackSource::Camera && (self.away(track) || stopped.iter().any(|id| track.sid().as_str() == id))
            })
        });
        let mut faces: Vec<_> = faces.map(|person| person.identity().to_string()).collect();
        let ours = self.room.local_participant().track_publications().into_values()
            .find(|track| track.source() == TrackSource::Camera);
        // We are "" to the app.
        faces.extend(ours.filter(|track| self.plan.away.contains(&track.sid().to_string())).map(|_| String::new()));
        self.tx.send(Event::Away(faces)).ok();
    }

    fn away(&self, track: &RemoteTrackPublication) -> bool {
        self.plan.away.iter().any(|id| track.sid().as_str() == id)
    }

    fn watch_all(&self) {
        // Nobody said yet how large someone is when they come. They are sent whole then.
        for id in self.room.remote_participants().keys().map(|id| id.to_string()) {
            self.watch_now(&id, self.views.get(&id).copied().unwrap_or(View::Whole));
        }
        self.watch_shares_now();
    }

    /// The server sends only what is on show, but a recording needs it even if our window doesn't.
    fn watch_now(&self, id: &str, view: View) {
        let publications = self.room.remote_participants().get(&id.to_string().into())
            .map(|p| p.track_publications()).unwrap_or_default();
        let filmed = self.recorder.is_some();
        for publication in publications.values() {
            let one_of = |ids: &[String]| ids.iter().any(|id| publication.sid().as_str() == id);
            if publication.source() == TrackSource::Camera {
                publication.set_enabled((view != View::Off || filmed) && !self.away(publication));
                match view {
                    _ if one_of(&self.plan.small) => publication.update_video_dimensions(TrackDimension(320, 180)),
                    View::Whole if one_of(&self.plan.middle) => publication.update_video_dimensions(TrackDimension(640, 360)),
                    View::Whole => publication.update_video_dimensions(TrackDimension(1280, 720)),
                    _ if filmed => publication.update_video_dimensions(TrackDimension(640, 360)),
                    View::Small => publication.update_video_dimensions(TrackDimension(320, 180)),
                    View::Off => {}
                }
            }
        }
    }

    fn watch_shares_now(&self) {
        for person in self.room.remote_participants().values() {
            for publication in person.track_publications().values() {
                if publication.source() == TrackSource::Screenshare {
                    publication.set_enabled((self.shares || self.recorder.is_some()) && !self.away(publication));
                }
            }
        }
    }
}

/// What is seen and heard of everyone who said yes, us last, and whether our microphone is on.
/// Without that itself if it is `listened` to in another way.
fn sources(room: &Room, rec: Option<&Rec>, listened: bool) -> (Vec<(String, Source)>, bool) {
    let mut sources = vec![];
    let mut take = |source, track: Option<Track>| {
        let (id, source) = match (source, track) {
            (TrackSource::Camera, Some(Track::RemoteVideo(track))) => (track.sid(), Source::Face(track.rtc_track())),
            (TrackSource::Camera, Some(Track::LocalVideo(track))) => (track.sid(), Source::Face(track.rtc_track())),
            (TrackSource::Screenshare, Some(Track::RemoteVideo(track))) => (track.sid(), Source::Screen(track.rtc_track())),
            (TrackSource::Screenshare, Some(Track::LocalVideo(track))) => (track.sid(), Source::Screen(track.rtc_track())),
            (_, Some(Track::RemoteAudio(track))) => (track.sid(), Source::Sound(track.rtc_track())),
            (_, Some(Track::LocalAudio(track))) => (track.sid(), Source::Sound(track.rtc_track())),
            _ => return,
        };
        sources.push((id.to_string(), source));
    };
    let mut people: Vec<_> = room.remote_participants().into_values().collect();
    people.retain(|person| rec.is_some_and(|rec| rec.yes.iter().any(|id| id == person.identity().as_str())));
    people.sort_by_key(|person| person.joined_at());
    for person in people {
        // Always in the same order.
        for publication in person.track_publications().into_iter().collect::<BTreeMap<_, _>>().values().filter(|publication| !publication.is_muted()) {
            take(publication.source(), publication.track().map(Track::from));
        }
    }
    let mut talking = false;
    for publication in room.local_participant().track_publications().into_iter().collect::<BTreeMap<_, _>>().values().filter(|publication| !publication.is_muted()) {
        let mic = publication.source() == TrackSource::Microphone;
        talking |= mic;
        if !(mic && listened) {
            take(publication.source(), publication.track().map(Track::from));
        }
    }
    (sources, talking)
}
