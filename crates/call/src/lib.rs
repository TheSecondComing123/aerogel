// Call core. Must not depend on GPUI, so it can run headless.
mod ask;
pub use ask::Crowd;
mod camera;
mod consent;
mod draw;
mod ear;
#[cfg(feature = "fake-camera")]
mod fake_camera;
#[cfg(feature = "fake-camera")]
mod fake_mic;
mod film;
mod files;
pub use files::FileOffer;
mod patience;
mod place;
mod record;
mod share;
mod share_policy;
mod share_sound;
mod sign;
mod sleep;
mod spare;
mod speech;
mod wire;
pub use wire::{LONGEST, Phrase};
use wire::{CHAT, WORDS};
mod state;
mod studio;
mod voice;
#[cfg(any(test, feature = "fake-camera"))]
mod vowel;

use std::collections::HashMap;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use futures_util::{FutureExt, StreamExt};
use livekit::data_stream::api::{SendTextOptions, StreamReader, TextStreamReader};
use livekit::e2ee::key_provider::{KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::webrtc::stats::RtcStats;

use livekit::{PlatformAudio, PlayoutDeviceId, RecordingDeviceId};
use livekit::options::AudioEncoding;
use livekit::options::audio::{MUSIC_HIGH_QUALITY, MUSIC_HIGH_QUALITY_STEREO};
use livekit::options::{TrackPublishOptions, VideoCodec, VideoEncoding, VideoPreset};
use livekit::prelude::*;
use livekit::rtc_engine::EngineError;
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
use livekit::webrtc::audio_track::RtcAudioTrack;
use livekit::webrtc::video_frame::BoxVideoFrame;
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::{RtcVideoSource, VideoResolution};
pub use livekit::webrtc::video_stream::native::NativeVideoStream;
use objc2_av_foundation::AVMediaTypeAudio;
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use tokio::sync::{mpsc, watch};
use tokio::task::AbortHandle;

pub use camera::{Picture, has_effects, mic_allowed, show_effects};
pub use ear::uid;
pub use consent::{At, Keep, Rec};
pub use draw::{COLORS, Cut, Look, Mark, Tool};
pub use place::area as shared_area;
pub use record::Still;
use state::Input;
pub use sign::{React, Sign};
pub use state::{Reason, State};
pub use speech::Speech;
use voice::{Voice, rms};
pub use voice::STEPS as VOICE_STEPS;

/// Frames that arrived as a decoder-owned CVPixelBuffer, against frames in CPU memory
/// that would need a copy to reach the screen.
#[derive(Default)]
pub struct FrameStats {
    pub native: AtomicU64,
    pub needs_copy: AtomicU64,
}

/// What the call reports. `State(Ended(_))` is always the last event.
pub enum Event {
    State(State),
    /// Who is in this room, which we aren't.
    Crowd { room: String, crowd: Crowd },
    /// A remote video track. The stream keeps only the latest frame.
    VideoAdded {
        participant: String,
        track: String,
        /// Their screen, not their camera.
        screen: bool,
        /// The track's name. A screen's is new with each pick, and stays when it is sent again.
        name: String,
        stream: NativeVideoStream,
    },
    VideoRemoved {
        participant: String,
        track: String,
    },
    /// Someone else in the room. Sent for everyone already there on connect, then as they
    /// come and go; can repeat for the same id after a reconnect. The site's word is what makes
    /// someone the `host`, who started the call.
    ParticipantJoined { id: String, name: String, host: bool },
    ParticipantLeft { id: String },
    /// Whether the host made someone a co-host, or us.
    Cohost { id: String, on: bool },
    /// Our own microphone or camera can't be used: access denied, or none there.
    MicUnavailable,
    CameraUnavailable,
    /// There is one again.
    CameraFound,
    /// We talk while muted. Sent once a second as long as we do.
    Unheard,
    /// Too much of what someone sends or gets is lost on the way, or no longer. No `id` is us.
    Weak { id: Option<String>, weak: bool },
    /// Whose pictures stand still for now, so that the sound has the line to itself.
    Away(Vec<String>),
    /// Sent on join and whenever either changes. A track not published counts as muted.
    Muted { id: String, mic: bool, camera: bool },
    /// How loud someone is talking, from 0 (silent) to `VOICE_STEPS`. Sent when it changes.
    Voice { id: String, step: u8 },
    /// The same for our own microphone, before a call too.
    OwnVoice { step: u8 },
    /// Whether others see our screen. False also when nothing was picked to share, and true once
    /// more when something else was.
    Sharing(bool),
    /// Whether others hear what we share.
    ShareSound(bool),
    /// The recording someone asks for or makes, each time anything about it changes.
    Recording(Option<Rec>),
    /// Ours is finished: how many ms are in the file, and why it stopped if we didn't stop it.
    Recorded { ms: u64, trouble: Option<String> },
    /// Whether the call is locked: nobody new gets in.
    Shut(bool),
    /// Whether people have to be let in.
    Held(bool),
    /// Who may show their screen besides the host, as for `Call::let_share`.
    Show(String),
    /// Who waits for that, if we can let them in: the id and the name of each.
    Queue(Vec<(String, String)>),
    /// What we asked for as the host and didn't get.
    Failed(&'static str),
    /// Someone wrote something: we did, without an id.
    Said { id: Option<String>, text: String },
    /// Someone draws on a shared screen, or we do.
    Drawn(Mark),
    /// Someone took lines away.
    Cut { by: String, on: Option<String>, cut: Cut },
    /// Someone wiped their screen then, as for `Call::page`.
    Paged { on: String, page: u64 },
    /// Someone wants the lines of ours that stay.
    Asked(String),
    /// Our own id in this call.
    Us(String),
    /// What we wrote didn't get out.
    Unsaid(String),
    FileOffered { by: String, offer: FileOffer },
    FileReceived { by: String, id: String, request_id: String, data: Vec<u8> },
    FileTransferFailed { by: Option<String>, id: String, request_id: Option<String>, message: String },
    FileExpired { by: String, id: String },
    /// Something someone said aloud, as their own Mac wrote it down.
    Told { id: String, phrase: Phrase },
    /// Someone shows this in front of their name, or asks who does.
    Signed { id: String, sign: Sign },
    /// Why we can't see or hear someone, or None once we can.
    Locked { id: String, lock: Option<Lock> },
    /// The answer to `Call::list_devices`.
    Devices { mics: Vec<Choice>, cameras: Vec<Choice>, speakers: Vec<Choice> },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum View {
    Off,
    Small,
    #[default]
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lock {
    /// Their key is not ours.
    Key,
    /// They send unencrypted, which we don't take in an encrypted call.
    Open,
}

/// A microphone, camera or speaker to pick from.
#[derive(Clone)]
pub struct Choice {
    pub id: String,
    /// Finds it again another day; an audio device gets a new id when it is plugged in again.
    pub keep: String,
    pub name: String,
    /// The one in use, or that would be if it were on.
    pub used: bool,
    /// A camera whose background macOS can blur or replace.
    pub effects: bool,
}

pub type Events = mpsc::UnboundedReceiver<Event>;

/// The running call. Dropping it leaves, like `leave`.
pub struct Call {
    commands: mpsc::UnboundedSender<Command>,
    /// Never sent on; closes when the call thread exits.
    running: watch::Receiver<()>,
    own_video: watch::Receiver<Option<Picture>>,
}

impl Call {
    /// Goes in, if the call is still waiting.
    pub fn enter(&self, entry: Entry) {
        self.commands.send(Command::Enter(entry)).ok();
    }

    /// Sees who is in a call without going in. Answered with `Event::Crowd`, if at all.
    /// With its `secret`, if we would be the host, also how many wait.
    pub fn look(&self, site: String, room: String, secret: Option<String>) {
        self.commands.send(Command::Look(site, room, secret)).ok();
    }

    pub fn leave(&self) {
        self.commands.send(Command::Leave).ok();
    }

    pub fn set_mic(&self, on: bool) {
        self.commands.send(Command::Mic(on)).ok();
    }

    /// Sends the microphone as it is, for music, and not cleaned up for talking.
    pub fn set_original(&self, on: bool) {
        self.commands.send(Command::Original(on)).ok();
    }

    /// Off also stops the camera itself, so its light goes out.
    pub fn set_camera(&self, on: bool) {
        self.commands.send(Command::Camera(on)).ok();
    }

    /// Answered with `Event::Devices`.
    pub fn list_devices(&self) {
        self.commands.send(Command::Device(DeviceCommand::List)).ok();
    }

    /// Changes over at once if the microphone is on.
    pub fn use_mic(&self, id: String) {
        self.commands.send(Command::Device(DeviceCommand::Mic(id))).ok();
    }

    /// Changes over at once.
    pub fn use_speaker(&self, id: String) {
        self.commands.send(Command::Device(DeviceCommand::Speaker(id))).ok();
    }

    /// Changes over at once if the camera is on.
    pub fn use_camera(&self, id: String) {
        self.commands.send(Command::Device(DeviceCommand::Camera(id))).ok();
    }

    /// Asks which screen or window to share, or stops sharing it.
    pub fn share(&self, on: bool, sound: bool) {
        self.commands.send(Command::Share(on, sound)).ok();
    }

    /// Whether others hear what we share, for as long as we share it.
    pub fn share_sound(&self, on: bool) {
        self.commands.send(Command::ShareSound(on)).ok();
    }

    /// Leaves others with the last picture of our screen, until it goes on.
    pub fn pause_share(&self, on: bool) {
        self.commands.send(Command::PauseShare(on)).ok();
    }

    /// Asks what to share instead of what we share now, which goes on until something is picked.
    pub fn share_other(&self) {
        self.commands.send(Command::ShareOther).ok();
    }

    /// Asks everyone whether we may record, and starts once they all say yes. `place` is only asked
    /// for a file then. Nobody answers unless we started the call.
    pub fn record(&self, keep: Keep, place: impl FnOnce() -> std::io::Result<PathBuf> + Send + 'static) {
        self.commands.send(Command::Record(keep, Box::new(place))).ok();
    }

    /// Ends our recording, or stops asking.
    pub fn stop_recording(&self) {
        self.commands.send(Command::StopRecording).ok();
    }

    /// How the screen that `on` shares, or we do, was last recorded. None if it isn't.
    pub fn still(&self, on: Option<String>) -> impl Future<Output = Option<Still>> + use<> {
        let (to, still) = tokio::sync::oneshot::channel();
        self.commands.send(Command::Still(on, to)).ok();
        async { still.await.ok() }
    }

    /// Whether we may be recorded. Can be taken back.
    pub fn answer(&self, yes: bool) {
        self.commands.send(Command::Answer(yes)).ok();
    }

    /// Lets nobody new in. Only for whoever started the call.
    pub fn lock(&self, on: bool) {
        self.commands.send(Command::Lock(on)).ok();
    }

    /// Makes people wait until we let them in, or not.
    pub fn hold(&self, on: bool) {
        self.commands.send(Command::Hold(on)).ok();
    }

    /// Says who may show their screen besides us: `anyone`, `hosts` for nobody, or someone's id.
    pub fn let_share(&self, who: String) {
        self.commands.send(Command::LetShare(who)).ok();
    }

    /// Ends what someone shows. They can start again if they may.
    pub fn stop_share(&self, id: String) {
        self.commands.send(Command::StopShare(id)).ok();
    }

    /// Makes someone a co-host until they leave, or takes that back.
    pub fn cohost(&self, id: String, on: bool) {
        self.commands.send(Command::Cohost(id, on)).ok();
    }

    /// Lets in someone who waits, or `all` of them.
    pub fn admit(&self, id: String) {
        self.commands.send(Command::Admit(id)).ok();
    }

    pub fn deny(&self, id: String) {
        self.commands.send(Command::Deny(id)).ok();
    }

    /// Takes someone out, and locks the call so they stay out.
    pub fn remove(&self, id: String) {
        self.commands.send(Command::Remove(id)).ok();
    }

    /// Says something to everyone in the call. Comes back as `Event::Said`, or `Unsaid`.
    pub fn say(&self, text: String) {
        self.commands.send(Command::Say(text)).ok();
    }

    /// Offers immutable bytes, only sent to a peer who requests them.
    pub fn offer_file(&self, name: String, mime: String, bytes: Vec<u8>) {
        self.commands.send(Command::OfferFile(name, mime, bytes)).ok();
    }

    pub fn request_file(&self, by: String, id: String) {
        self.commands.send(Command::RequestFile(by, id)).ok();
    }

    pub fn cancel_file(&self, by: String, id: String) {
        self.commands.send(Command::CancelFile(by, id)).ok();
    }

    /// Sends what we just said aloud, as text, to everyone in the call.
    pub fn tell(&self, phrase: Phrase) {
        self.commands.send(Command::Tell(phrase)).ok();
    }

    /// Shows this in front of our name, to everyone or only `to`.
    pub fn sign(&self, sign: Sign, to: Option<String>) {
        self.commands.send(Command::Sign(sign, to)).ok();
    }

    /// Draws on the screen `on` shares, to a point across and down it, from 0 to 1.
    pub fn draw(&self, on: String, look: Look, page: u64, to: (f32, f32)) {
        self.commands.send(Command::Draw(on, look, page, to)).ok();
    }

    /// Ends the line.
    pub fn lift(&self) {
        self.commands.send(Command::Lift).ok();
    }

    /// Puts words at a point on the screen `on` shares.
    pub fn write(&self, on: String, look: Look, page: u64, at: (f32, f32), text: String) {
        self.commands.send(Command::Write(on, look, page, at, text)).ok();
    }

    /// Takes lines away from someone's screen, or from ours without `on`, for everyone else.
    pub fn cut(&self, on: Option<String>, cut: Cut) {
        self.commands.send(Command::Cut(on, cut)).ok();
    }

    /// Says when we last wiped our screen, so that older lines on it are dropped.
    pub fn page(&self, page: u64, to: Option<String>) {
        self.commands.send(Command::Page(page, to)).ok();
    }

    /// Has the others send the lines of theirs that stay.
    pub fn ask(&self) {
        self.commands.send(Command::Ask).ok();
    }

    /// Sends lines of ours once more, to one person or to all.
    pub fn again(&self, to: Option<String>, lines: Vec<Mark>) {
        self.commands.send(Command::Again(to, lines)).ok();
    }

    /// How large someone's video is on show. The server sends no more than that.
    pub fn watch(&self, id: String, view: View) {
        self.commands.send(Command::Watch(id, view)).ok();
    }

    /// The same for the screens people share.
    pub fn watch_shares(&self, on: bool) {
        self.commands.send(Command::WatchShares(on)).ok();
    }

    /// Our own camera's latest picture, not mirrored. None until it starts and while it is off.
    pub fn own_video(&self) -> watch::Receiver<Option<Picture>> {
        self.own_video.clone()
    }

    /// Resolves once the call has ended and its thread is gone.
    pub async fn ended(&self) {
        let mut running = self.running.clone();
        while running.changed().await.is_ok() {}
    }
}

enum Command {
    Look(String, String, Option<String>),
    Draw(String, Look, u64, (f32, f32)),
    Page(u64, Option<String>),
    Lift,
    Write(String, Look, u64, (f32, f32), String),
    Cut(Option<String>, Cut),
    Ask,
    Again(Option<String>, Vec<Mark>),
    Enter(Entry),
    Leave,
    Mic(bool),
    Original(bool),
    Camera(bool),
    Device(DeviceCommand),
    Watch(String, View),
    WatchShares(bool),
    Share(bool, bool),
    ShareSound(bool),
    ShareOther,
    PauseShare(bool),
    Record(Keep, Place),
    StopRecording,
    Still(Option<String>, tokio::sync::oneshot::Sender<Still>),
    Answer(bool),
    Lock(bool),
    Hold(bool),
    LetShare(String),
    StopShare(String),
    Cohost(String, bool),
    Admit(String),
    Deny(String),
    Remove(String),
    Say(String),
    OfferFile(String, String, Vec<u8>),
    RequestFile(String, String),
    CancelFile(String, String),
    Tell(Phrase),
    Sign(Sign, Option<String>),
}

type Place = Box<dyn FnOnce() -> std::io::Result<PathBuf> + Send>;

enum DeviceCommand {
    List,
    Mic(String),
    Speaker(String),
    Camera(String),
}

enum CameraOrder {
    On(bool),
    Use(String),
}

/// False when the call which requested the camera no longer exists.
fn drain_camera_orders(orders: &std::sync::mpsc::Receiver<CameraOrder>, on: &mut bool, chosen: &mut Option<String>) -> bool {
    loop {
        match orders.try_recv() {
            Ok(CameraOrder::On(now)) => *on = now,
            Ok(CameraOrder::Use(id)) => *chosen = Some(id),
            Err(std::sync::mpsc::TryRecvError::Empty) => return true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return false,
        }
    }
}

/// What we listen to the microphone for ourselves.
#[derive(Clone, Copy, PartialEq)]
enum Ear {
    Shut,
    /// How loud it is.
    Check,
    /// Whether we talk while muted.
    Muted,
    /// To send it as it is.
    Send,
}

/// And on which one, by its id.
type Listen = (Ear, String);

/// Which devices the call uses, each by `Choice::id` or `keep`. None is whatever fits best.
struct Devices {
    audio: Option<PlatformAudio>,
    mic: Option<String>,
    speaker: Option<String>,
    camera: Option<String>,
    orders: std::sync::mpsc::Sender<CameraOrder>,
    ear: std::sync::mpsc::Sender<Listen>,
    heard: Listen,
    tx: mpsc::UnboundedSender<Event>,
}

impl Devices {
    fn hear(&mut self, to: Ear) {
        let id = || find(&self.mics(), self.mic.as_deref()).unwrap_or("default").to_string();
        let heard = (to, if to == Ear::Shut { String::new() } else { id() });
        if heard != self.heard {
            self.heard = heard.clone();
            self.ear.send(heard).ok();
        }
    }

    /// Whether anyone would hear us. What we send as it is, we keep listening to.
    fn mute(&mut self, muted: bool) {
        if self.heard.0 != Ear::Send {
            self.hear(if muted { Ear::Muted } else { Ear::Shut });
        }
    }

    fn handle(&mut self, command: DeviceCommand) {
        match command {
            DeviceCommand::List => {
                let mics = choices(self.mics(), self.mic.as_deref());
                let speakers = choices(self.speakers(), self.speaker.as_deref());
                let cameras = camera::list(self.camera.as_deref());
                self.tx.send(Event::Devices { mics, cameras, speakers }).ok();
            }
            DeviceCommand::Mic(id) => {
                self.mic = Some(id);
                self.apply_mic();
                self.hear(self.heard.0);
            }
            DeviceCommand::Speaker(id) => {
                self.speaker = Some(id);
                self.apply_speaker();
            }
            DeviceCommand::Camera(id) => {
                self.camera = Some(id.clone());
                self.orders.send(CameraOrder::Use(id)).ok();
            }
        }
    }

    /// Ids and names. The first is the system's default.
    fn mics(&self) -> Vec<(String, String)> {
        let all = self.audio.iter().flat_map(|a| a.recording_devices());
        all.map(|d| (d.id.as_str().into(), d.name)).collect()
    }

    fn speakers(&self) -> Vec<(String, String)> {
        let all = self.audio.iter().flat_map(|a| a.playout_devices());
        all.map(|d| (d.id.as_str().into(), d.name)).collect()
    }

    // ponytail: blocks the call's loop while CoreAudio switches; its own thread if a slow headset
    // ever makes that felt.
    fn apply_mic(&self) {
        if let (Some(audio), Some(id)) = (&self.audio, find(&self.mics(), self.mic.as_deref())) {
            match audio.switch_recording_device(&RecordingDeviceId::from_unchecked_guid(id)) {
                Ok(()) => eprintln!("mic: {id}"),
                Err(e) => eprintln!("mic: {e}"),
            }
        }
    }

    fn apply_speaker(&self) {
        if let (Some(audio), Some(id)) = (&self.audio, find(&self.speakers(), self.speaker.as_deref())) {
            match audio.switch_playout_device(&PlayoutDeviceId::from_unchecked_guid(id)) {
                Ok(()) => eprintln!("speaker: {id}"),
                Err(e) => eprintln!("speaker: {e}"),
            }
        }
    }
}

/// The id of the audio device wanted, by its id or else its name. None if it isn't here.
fn find<'a>(devices: &'a [(String, String)], wanted: Option<&str>) -> Option<&'a str> {
    let wanted = wanted?;
    let by_id = devices.iter().find(|(id, _)| id == wanted);
    by_id.or_else(|| devices.iter().find(|(_, name)| name == wanted)).map(|(id, _)| id.as_str())
}

fn choices(devices: Vec<(String, String)>, wanted: Option<&str>) -> Vec<Choice> {
    let used = find(&devices, wanted).or(devices.first().map(|(id, _)| id.as_str())).map(String::from);
    let choice = |(id, name): (String, String)| Choice {
        used: Some(&id) == used.as_ref(),
        keep: if id == "default" { id.clone() } else { name.clone() },
        name: if id == "default" { format!("system {name}") } else { name },
        effects: false,
        id,
    };
    devices.into_iter().map(choice).collect()
}

/// Sends `Ended(Failed)` if the call thread unwinds, so a panic never leaves the app
/// waiting on a call that is gone.
struct EndOnPanic(mpsc::UnboundedSender<Event>);

impl Drop for EndOnPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.send(Event::State(State::Ended(Reason::Failed))).ok();
        }
    }
}

/// The way into one call.
#[derive(Clone)]
pub struct Entry {
    pub door: Door,
    /// Media is end-to-end encrypted with it.
    pub key: Option<String>,
}

#[derive(Clone)]
pub enum Door {
    Token { url: String, token: String },
    /// Ask `site`, such as "https://example.com", for a token under this name.
    Ask {
        site: String,
        room: String,
        name: String,
        /// Shows that we started the call, which lets us lock it and remove people.
        secret: Option<String>,
        /// The last token we were given, to come back as the same person.
        last: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    },
}

/// What to join, and how.
#[derive(Clone)]
pub struct Join {
    /// None waits for `Call::enter`.
    pub entry: Option<Entry>,
    /// Only for `Call::look`: leaves the camera and sound alone, and doesn't ask for them.
    pub idle: bool,
    /// Whether each starts on. The camera's light stays out until it does.
    pub mic: bool,
    pub camera: bool,
    /// Sends the microphone as it is.
    pub original: bool,
    /// A `Choice::id` or `keep`. None, or one that is gone, is whatever fits best.
    pub mic_device: Option<String>,
    pub speaker_device: Option<String>,
    pub camera_device: Option<String>,
}

/// Turns on the camera, joins the room, publishes camera and microphone, and reports state and
/// remote video as events. Remote audio plays on the default output device.
pub fn join(join: Join) -> (Call, Events) {
    let (tx, rx) = mpsc::unbounded_channel();
    let (commands, command_rx) = mpsc::unbounded_channel();
    let (_running, running) = watch::channel(());
    let (own, own_video) = watch::channel(None);
    let pictured = own_video.clone();
    let camera_on = std::sync::Arc::new(AtomicBool::new(false));
    std::thread::spawn(move || {
        let _running = _running;
        let _end_on_panic = EndOnPanic(tx.clone());
        let first = if join.entry.is_some() { State::Connecting } else { State::Waiting };
        tx.send(Event::State(first)).ok();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        // The source spawns a keepalive task, so it needs the runtime entered.
        let _guard = runtime.enter();
        let source = NativeVideoSource::new(
            VideoResolution {
                width: 1280,
                height: 720,
            },
            false,
        );
        // ponytail: dev switch so receive-side tests run without a camera prompt; the
        // source then sends its black keepalive frames. Goes when the app gets real settings.
        let (camera_orders, orders) = std::sync::mpsc::channel();
        if join.idle {
            // macOS takes 70 ms to find the cameras the first time. Found at home, the first call doesn't wait for it.
            std::thread::spawn(cameras);
        }
        if std::env::var_os("AEROGEL_NO_CAMERA").is_none() {
            let sink = camera::Sink { source: source.clone(), own, on: camera_on.clone() };
            // Own thread: starting blocks on the permission prompt, which must not hold up
            // connect, and Camera is not Send. Ends when the call does and drops the sender.
            let tx = tx.clone();
            let mut chosen = join.camera_device.clone();
            std::thread::spawn(move || {
                let mut camera: Option<Capture> = None;
                let mut on = false;
                // The cameras there were when none would start.
                let mut without: Option<Vec<String>> = None;
                loop {
                    // ponytail: asks once a second whether the camera is still plugged in, or whether
                    // there is another, which saves an observer and a run loop.
                    let order = match camera.is_some() || without.is_some() {
                        true => orders.recv_timeout(Duration::from_secs(1)),
                        false => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };
                    match order {
                        Ok(CameraOrder::On(now)) => on = now,
                        Ok(CameraOrder::Use(id)) => {
                            chosen = Some(id);
                            camera = None;
                        }
                        // Another one takes over below, if there is any.
                        Err(RecvTimeoutError::Timeout) if camera.as_ref().is_some_and(Capture::gone) => {
                            eprintln!("camera: unplugged");
                            camera = None;
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            if without.as_ref().is_some_and(|without| cameras().iter().any(|id| !without.contains(id))) {
                                without = None;
                                tx.send(Event::CameraFound).ok();
                            } else if let Some(without) = &mut without {
                                *without = cameras();
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    if on {
                        without = None;
                    }
                    if !on {
                        camera = None;
                        sink.own.send_replace(None);
                    } else if camera.is_none() {
                        let allowed = camera_allowed();
                        // Permission may take minutes. Apply every order that arrived during
                        // the prompt before starting a physical camera.
                        if !drain_camera_orders(&orders, &mut on, &mut chosen) {
                            return;
                        }
                        if !on {
                            sink.own.send_replace(None);
                            continue;
                        }
                        if !allowed {
                            tx.send(Event::CameraUnavailable).ok();
                            continue;
                        }
                        sink.on.store(true, Relaxed);
                        match start_camera(sink.clone(), chosen.as_deref()) {
                            Ok(started) => camera = Some(started),
                            Err(e) => {
                                eprintln!("camera: {e}");
                                without = Some(cameras());
                                tx.send(Event::CameraUnavailable).ok();
                            }
                        }
                    }
                }
            });
            camera_orders.send(CameraOrder::On(join.camera && !join.idle)).ok();
        }
        let reason = runtime
            .block_on(run(
                join,
                source,
                pictured,
                camera_on,
                camera_orders,
                tx.clone(),
                command_rx,
            ))
            .unwrap_or_else(Reason::JoinFailed);
        tx.send(Event::State(State::Ended(reason))).ok();
    });
    (
        Call {
            commands,
            running,
            own_video,
        },
        rx,
    )
}

/// A camera running until dropped.
enum Capture {
    Real(camera::Camera),
    #[cfg(feature = "fake-camera")]
    Fake(fake_camera::FakeCamera),
}

impl Capture {
    fn gone(&self) -> bool {
        match self {
            Self::Real(camera) => camera.gone(),
            #[cfg(feature = "fake-camera")]
            Self::Fake(camera) => camera.gone(),
        }
    }
}

fn camera_allowed() -> bool {
    #[cfg(feature = "fake-camera")]
    if std::env::var_os("AEROGEL_FAKE_CAMERA").is_some() {
        return true;
    }
    camera::allowed()
}

/// What there is by now.
fn cameras() -> Vec<String> {
    #[cfg(feature = "fake-camera")]
    if std::env::var_os("AEROGEL_FAKE_CAMERA").is_some() {
        return if fake_camera::here() { vec!["fake".into()] } else { vec![] };
    }
    camera::list(None).into_iter().map(|camera| camera.id).collect()
}

/// AEROGEL_FAKE_CAMERA swaps in a test picture. While "unplugged" there is no other.
fn start_camera(sink: camera::Sink, chosen: Option<&str>) -> Result<Capture, String> {
    #[cfg(feature = "fake-camera")]
    if std::env::var_os("AEROGEL_FAKE_CAMERA").is_some() {
        if !fake_camera::here() {
            return Err("no camera".into());
        }
        eprintln!("camera: fake, for {chosen:?}");
        return Ok(Capture::Fake(fake_camera::start(sink)));
    }
    Ok(Capture::Real(camera::start(sink, chosen)?))
}

/// Prints a timing mark for the spike measurements.
pub fn mark(name: &str, since: Instant) {
    eprintln!("mark {name} {} ms", since.elapsed().as_millis());
}

async fn run(
    mut join: Join,
    source: NativeVideoSource,
    mut pictured: watch::Receiver<Option<Picture>>,
    camera_on: std::sync::Arc<AtomicBool>,
    camera_orders: std::sync::mpsc::Sender<CameraOrder>,
    tx: mpsc::UnboundedSender<Event>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) -> Result<Reason, &'static str> {
    // Playout needs no permission, so remote audio plays from the start; recording
    // starts only with a published track. Opened before connect because opening the
    // output device holds libwebrtc's worker thread, which would delay the first frame.
    // ponytail: dev switch so tests with talking guests stay silent. No devices, so no mic.
    let audio = match std::env::var_os("AEROGEL_NO_AUDIO") {
        _ if join.idle => None,
        Some(_) => None,
        None => Some(PlatformAudio::new().map_err(|e| {
            eprintln!("audio devices: {e}");
            "couldn't open your sound devices."
        })?),
    };
    // Without a queue, which would only make it late.
    let raw = NativeAudioSource::new(AudioSourceOptions::default(), ear::RATE, 1, 0);
    let mut devices = Devices {
        audio: audio.clone(),
        mic: join.mic_device.take(),
        speaker: join.speaker_device.take(),
        camera: join.camera_device.take(),
        orders: camera_orders,
        ear: ears(raw.clone(), tx.clone()),
        heard: (Ear::Shut, String::new()),
        tx: tx.clone(),
    };
    devices.apply_mic();
    devices.apply_speaker();
    // One for the whole visit: seeing who is there leaves a connection ready for the join.
    let web = reqwest::Client::new();
    // Asked for now, so both prompts come before the call and not in it. Opening the mic before
    // this is decided blocks libwebrtc's worker thread in CoreAudio, stalling received video too.
    let (allow, mut access) = watch::channel(None);
    if audio.is_some() {
        let answer = camera::request_access(unsafe { AVMediaTypeAudio }.unwrap());
        let tx = tx.clone();
        tokio::spawn(async move {
            let granted = answer.await.unwrap_or(false);
            if !granted {
                tx.send(Event::MicUnavailable).ok();
            }
            allow.send(Some(granted)).ok();
        });
    } else if cfg!(feature = "fake-camera") && std::env::var_os("AEROGEL_FAKE_MIC").is_some() {
        allow.send(Some(true)).ok();
    }
    let check = |join: &Join, access: &watch::Receiver<Option<bool>>| match join.mic && *access.borrow() == Some(true) {
        true => Ear::Check,
        false => Ear::Shut,
    };
    let entry = loop {
        if let Some(entry) = join.entry.take() {
            break entry;
        }
        devices.hear(check(&join, &access));
        tokio::select! {
            command = commands.recv() => if !early(command, &mut join, &mut devices, &web) {
                return Ok(Reason::HungUp);
            },
            Ok(()) = access.changed() => {}
        }
    };
    devices.hear(Ear::Shut);
    let started = Instant::now();
    let mut options = RoomOptions::default();
    options.dynacast = true;
    options.data_stream = options.data_stream.with_max_payload_byte_length(files::MAX_BYTES);
    // In an encrypted call we pick what to take ourselves, see `take`.
    let sealed = entry.key.is_some();
    let host = match &entry.door {
        Door::Ask { site, room, secret: Some(secret), .. } => {
            Some(ask::Host { web: web.clone(), site: site.clone(), room: room.clone(), proof: ("host", secret.clone()) })
        }
        _ => None,
    };
    // What we would be as a co-host.
    let mut helper = None;
    options.auto_subscribe = !sealed;
    // With one connection for both ways, someone's video sometimes froze on its first frame:
    // libwebrtc logs "Receive stream for SSRC already exists". Two cost about 90 ms at the start.
    options.single_peer_connection = false;
    // Same text on both sides: the browser derives the key with PBKDF2 only from a string.
    options.encryption = entry.key.map(|key| E2eeOptions {
        encryption_type: EncryptionType::Gcm,
        key_provider: KeyProvider::with_shared_key(KeyProviderOptions::default(), key.into_bytes()),
    });
    const SILENT: &str = "the server didn't answer in 15 seconds.";
    // A room's name can say that people wait there.
    let mut named = String::new();
    let (url, token) = match entry.door {
        Door::Token { url, token } => (url, token),
        Door::Ask { site, room, name, secret, last } => {
            named = room.clone();
            let mut ticket = None;
            let mut patience = Duration::from_secs(15);
            let pass = loop {
                let again = last.lock().unwrap().clone();
                let asking = ask::ask(&web, &site, &room, &name, again, secret.as_deref(), ticket.clone());
                let asking = tokio::time::timeout(patience, asking);
                tokio::pin!(asking);
                let answer = loop {
                    tokio::select! {
                        answer = &mut asking => break answer,
                        command = commands.recv() => if !early(command, &mut join, &mut devices, &web) {
                            return Ok(Reason::HungUp);
                        },
                    }
                    if ticket.is_some() {
                        devices.hear(check(&join, &access));
                    }
                };
                let last_ticket = match (answer, ticket) {
                    (Ok(answer), was) => match answer? {
                        ask::Answer::Pass(pass) => {
                            if was.is_some() {
                                tx.send(Event::State(State::Connecting)).ok();
                                devices.hear(Ear::Shut);
                            }
                            break pass;
                        }
                        ask::Answer::Wait(next) => (was.is_some(), next),
                    },
                    (Err(_), Some(ticket)) => (true, ticket),
                    (Err(_), None) => return Err(SILENT),
                };
                match last_ticket {
                    // However quickly the server answers.
                    (true, _) => tokio::time::sleep(Duration::from_secs(1)).await,
                    (false, _) => {
                        tx.send(Event::State(State::Knocking)).ok();
                        devices.hear(check(&join, &access));
                        // It takes up to 25 s to say that nobody has said anything.
                        patience = Duration::from_secs(40);
                    }
                }
                ticket = Some(last_ticket.1);
            };
            mark("token", started);
            helper = Some(ask::Host { web: web.clone(), site, room, proof: ("again", pass.token.clone()) });
            *last.lock().unwrap() = Some(pass.token.clone());
            (pass.url, pass.token)
        }
    };
    // The SDK's own timeouts are per attempt and per step, so one bound for all of them.
    let connect = tokio::time::timeout(Duration::from_secs(15), async {
        Room::connect(&url, &token, options).await.map_err(|e| {
            eprintln!("join: {e}");
            why(&e)
        })
    });
    tokio::pin!(connect);
    let connected = loop {
        tokio::select! {
            connected = &mut connect => break connected,
            command = commands.recv() => if !early(command, &mut join, &mut devices, &web) {
                return Ok(Reason::HungUp);
            },
        }
    };
    let (room, mut events) = connected
        .map_err(|_| SILENT)??;
    let room = std::sync::Arc::new(room);
    mark("connected", started);
    let _awake = sleep::Awake::start();
    #[cfg(feature = "fake-camera")]
    if let Some(ms) = std::env::var("AEROGEL_LOG_VIDEO").ok().and_then(|ms| ms.parse().ok()) {
        tokio::spawn(log_video(room.clone(), Duration::from_millis(ms)));
    }
    let mut state = State::Connected;
    tx.send(Event::State(state.clone())).ok();
    tx.send(Event::Us(room.local_participant().identity().to_string())).ok();
    // People already in the room come with the join, not as events. Oldest first, as for those to come.
    let mut rules = Rules::read(&room.metadata());
    // Who lets people in and ends what someone shows: the host, and us while we are a co-host.
    let mut front = host.clone();
    let mut here: Vec<_> = room.remote_participants().into_values().collect();
    here.sort_by_key(|participant| participant.joined_at());
    for participant in &here {
        if host.is_some() && rules.unwelcome(participant.identity().as_str()) {
            order(&host, Order::Remove(participant.identity().to_string()), &tx);
            continue;
        }
        joined(participant, &tx);
        take(participant, sealed, &tx);
    }
    tx.send(Event::Shut(rules.locked)).ok();
    tx.send(Event::Held(rules.held(&named))).ok();
    tx.send(Event::Show(rules.show())).ok();
    if rules.held(&named) {
        look_at_queue(&front, &tx);
    }
    let camera = LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(source));
    // macOS can take seconds to hand over the first picture. Until it does the others see us as with
    // the camera off, and not the black that the source sends meanwhile.
    if !(join.camera && pictured.borrow().is_some()) {
        camera.mute();
    }
    let options = TrackPublishOptions {
        source: TrackSource::Camera,
        video_codec: VideoCodec::H264,
        // Small enough to fit beside the sound on a weak line. The same on the site.
        simulcast_layers: Some(vec![VideoPreset::new(320, 180, 80_000, 12.), VideoPreset::new(640, 360, 300_000, 20.)]),
        ..Default::default()
    };
    // On its own, so that leaving still works if the server is slow to answer.
    tokio::spawn({
        let (room, camera, tx) = (room.clone(), camera.clone(), tx.clone());
        async move {
            let sent = room.local_participant().publish_track(LocalTrack::Video(camera), options).await;
            if let Err(e) = sent {
                eprintln!("publish camera: {e}");
                tx.send(Event::CameraUnavailable).ok();
            }
        }
    });

    let mics = Mics { room: room.clone(), access, turn: Default::default(), tx: tx.clone() };
    let source = |original| match &audio {
        Some(_) if original => Some(RtcAudioSource::Native(raw.clone())),
        Some(audio) => Some(audio.rtc_source()),
        #[cfg(feature = "fake-camera")]
        None if std::env::var_os("AEROGEL_FAKE_MIC").is_some() => Some(fake_mic::start()),
        None => None,
    };
    if join.original {
        devices.hear(Ear::Send);
    }
    let mut mic = source(join.original).map(|source| mics.publish(source, join.original, join.mic));
    if !join.mic && *mics.access.borrow() == Some(true) {
        devices.mute(true);
    }

    // As long as the SDK tries, and the site. Whoever has enough of it can leave.
    const GIVE_UP_AFTER: Duration = Duration::from_secs(120);
    // By then the server has told the others that we left.
    const TOO_LONG_ASLEEP: Duration = Duration::from_secs(60);
    let mut give_up = tokio::time::Instant::now();
    let mut sleep = sleep::Sleep::start();
    let mut each_second = tokio::time::interval(Duration::from_secs(1));
    let mut tasks: HashMap<String, Vec<AbortHandle>> = HashMap::new();
    let opened = Opened::default();
    let mut share: Option<share::Share> = None;
    // Whether its sound goes with it from the start.
    let mut loud = false;
    let mut desk = draw::Desk::new(room.local_participant(), tx.clone());
    let mut studio = studio::Studio::new(room.clone(), tx.clone());
    let mut files = files::Files::new(room.clone(), tx.clone(), sealed);
    loop {
        studio.look(state == State::Connected, || {
            (audio.is_some() && devices.heard.0 != Ear::Send)
                .then(|| find(&devices.mics(), devices.mic.as_deref()).and_then(ear::uid))
        });
        let input = tokio::select! {
            event = events.recv() => match event {
                Some(RoomEvent::RoomMetadataChanged { metadata, .. }) => {
                    let knocks = rules.knocks;
                    rules = Rules::read(&metadata);
                    tx.send(Event::Shut(rules.locked)).ok();
                    tx.send(Event::Held(rules.held(&named))).ok();
                    tx.send(Event::Show(rules.show())).ok();
                    if rules.knocks != knocks {
                        look_at_queue(&front, &tx);
                    }
                    continue;
                }
                Some(RoomEvent::ParticipantAttributesChanged { participant, .. }) => {
                    let on = cohost(&participant.attributes());
                    if let (Participant::Local(_), None) = (&participant, &host) {
                        front = helper.clone().filter(|_| on);
                        look_at_queue(&front, &tx);
                    }
                    tx.send(Event::Cohost { id: participant.identity().to_string(), on }).ok();
                    continue;
                }
                Some(RoomEvent::ParticipantConnected(p))
                    if host.is_some() && rules.unwelcome(p.identity().as_str()) =>
                {
                    order(&host, Order::Remove(p.identity().to_string()), &tx);
                    continue;
                }
                // The host stops a share by taking away what allows it. The SDK leaves the rest to us.
                Some(RoomEvent::ParticipantPermissionChanged { participant: Participant::Local(_), permission: Some(may) }) => {
                    if share.is_some() && !may.can_publish_sources().any(|of| TrackSource::from(of) == TrackSource::Screenshare) {
                        share = None;
                        tx.send(Event::Sharing(false)).ok();
                        tx.send(Event::Failed("the host stopped your sharing.")).ok();
                    }
                    continue;
                }
                // Stopped while it was being sent again after a reconnect.
                Some(RoomEvent::LocalTrackRepublished { publication, participant, .. })
                    if publication.source() == TrackSource::Screenshare && share.is_none()
                        || publication.source() == TrackSource::ScreenshareAudio && share.as_ref().is_none_or(|share| share.sound.is_none()) =>
                {
                    tokio::spawn(async move { participant.unpublish_track(&publication.sid()).await.ok() });
                    continue;
                }
                Some(RoomEvent::TextStreamOpened { reader, topic, participant_identity }) if topic == draw::TOPIC => {
                    let reader = reader.take().filter(|reader| {
                        // As with the chat.
                        !sealed || reader.info().encryption_type != EncryptionType::None
                    });
                    if let Some(reader) = reader {
                        let us = room.local_participant().identity().to_string();
                        draw::hear(reader, participant_identity.to_string(), &us, &tx);
                    }
                    continue;
                }
                Some(RoomEvent::TextStreamOpened { reader, topic, participant_identity }) if files::control(&topic) => {
                    if let Some(reader) = reader.take() { files.hear(reader, topic, participant_identity.to_string()); }
                    continue;
                }
                Some(RoomEvent::ByteStreamOpened { reader, topic, participant_identity }) if topic == files::BYTES => {
                    if let Some(reader) = reader.take() { files.bytes(reader, participant_identity.to_string()); }
                    continue;
                }
                Some(RoomEvent::TextStreamOpened { reader, topic, participant_identity }) if topic == consent::TOPIC => {
                    if let Some(reader) = reader.take() {
                        studio.receive(reader, participant_identity.to_string(), sealed);
                    }
                    continue;
                }
                Some(event) => {
                    if let RoomEvent::ParticipantDisconnected(who) = &event { files.left(who.identity().as_str()); }
                    if matches!(&event, RoomEvent::Reconnecting) { files.reconnecting(); }
                    if matches!(&event, RoomEvent::Reconnected) { files.reconnected(); }
                    match handle(studio.notice(event), &tx, &mut tasks, sealed, started, &opened) {
                        Some(input) => input,
                        None => continue,
                    }
                },
                None => Input::Disconnected(livekit::DisconnectReason::UnknownReason),
            },
            Ok(()) = async { pictured.wait_for(|picture| picture.is_some() && camera_on.load(Relaxed)).await.map(drop) }, if join.camera && camera.is_muted() => {
                camera.unmute();
                continue;
            }
            command = commands.recv() => match command {
                // Muting before the mic is published holds: it is then published muted.
                Some(Command::Mic(on)) => {
                    if let Some(Mic { track, .. }) = &mic {
                        if on { track.unmute() } else { track.mute() }
                    }
                    if *mics.access.borrow() == Some(true) {
                        devices.mute(!on);
                    }
                    continue;
                }
                Some(Command::Original(on)) => {
                    let muted = mic.as_ref().is_some_and(|mic| mic.track.is_muted());
                    devices.hear(match on {
                        true => Ear::Send,
                        false if muted => Ear::Muted,
                        false => Ear::Shut,
                    });
                    if let (Some(old), Some(source)) = (mic.take(), source(on)) {
                        let talking = !old.track.is_muted();
                        // Retire and mute the old sender before the new publication can wait.
                        drop(old);
                        mic = Some(mics.publish(source, on, talking));
                    }
                    continue;
                }
                Some(Command::Camera(on)) => {
                    devices.orders.send(CameraOrder::On(on)).ok();
                    join.camera = on;
                    // It goes on with its first picture, see above.
                    if !on {
                        camera_on.store(false, Relaxed);
                        camera.mute();
                    }
                    continue;
                }
                Some(Command::Device(command)) => {
                    devices.handle(command);
                    continue;
                }
                Some(Command::Watch(id, view)) => {
                    studio.watch(id, view);
                    continue;
                }
                Some(Command::Record(keep, place)) => {
                    studio.ask(keep, place);
                    continue;
                }
                Some(Command::StopRecording) => {
                    studio.stop();
                    continue;
                }
                Some(Command::Still(on, to)) => {
                    studio.still(on, to);
                    continue;
                }
                Some(Command::Answer(yes)) => {
                    studio.answer(yes);
                    continue;
                }
                Some(Command::OfferFile(name, mime, bytes)) => {
                    files.offer(name, mime, bytes);
                    continue;
                }
                Some(Command::RequestFile(by, id)) => {
                    files.request(by, id);
                    continue;
                }
                Some(Command::CancelFile(by, id)) => {
                    files.cancel(by, id);
                    continue;
                }
                Some(Command::Say(text)) => {
                    tokio::spawn(say(room.local_participant(), text, tx.clone()));
                    continue;
                }
                Some(Command::Sign(sign, to)) => {
                    let us = room.local_participant();
                    tokio::spawn(async move {
                        let mut options = SendTextOptions::new_with_topic(sign::TOPIC);
                        options.destination_identities = to.into_iter().map(Into::into).collect();
                        if let Err(e) = us.send_text(&sign::write(sign), options).await {
                            eprintln!("sign: {e}");
                        }
                    });
                    continue;
                }
                Some(Command::Tell(phrase)) => {
                    let us = room.local_participant();
                    tokio::spawn(async move {
                        let text = serde_json::to_string(&phrase).unwrap();
                        if let Err(e) = us.send_text(&text, SendTextOptions::new_with_topic(WORDS)).await {
                            eprintln!("tell: {e}");
                        }
                    });
                    continue;
                }
                Some(Command::Draw(on, look, page, to)) => {
                    desk.draw(on, look, page, to);
                    continue;
                }
                Some(Command::Write(on, look, page, at, text)) => {
                    desk.write(on, look, page, at, text);
                    continue;
                }
                Some(Command::Lift) => {
                    desk.lift();
                    continue;
                }
                Some(Command::Cut(on, cut)) => {
                    desk.cut(on, cut);
                    continue;
                }
                Some(Command::Page(page, to)) => {
                    desk.page(page, to);
                    continue;
                }
                Some(Command::Ask) => {
                    desk.ask();
                    continue;
                }
                Some(Command::Again(to, lines)) => {
                    desk.again(to, lines);
                    continue;
                }
                Some(Command::WatchShares(on)) => {
                    studio.watch_shares(on);
                    continue;
                }
                // Still asking.
                Some(Command::Share(true, _)) if share.is_some() => continue,
                Some(Command::Share(on, sound)) => {
                    loud = sound;
                    share = on.then(share::start);
                    if !on {
                        tx.send(Event::Sharing(false)).ok();
                    }
                    continue;
                }
                Some(Command::ShareSound(on)) => {
                    if let Some(share) = share.as_mut().filter(|share| share.published.is_some()) {
                        // Only one can listen.
                        share.sound = None;
                        share.sound = on.then(|| publish_sound(&room, share.paused.clone(), &tx));
                    }
                    continue;
                }
                Some(Command::ShareOther) => {
                    if let Some(share) = &share {
                        share.other.send(()).ok();
                    }
                    continue;
                }
                Some(Command::PauseShare(on)) => {
                    if let Some(share) = &share {
                        share.paused.store(on, Relaxed);
                    }
                    continue;
                }
                Some(Command::Lock(on)) => {
                    order(&host, Order::Lock(on), &tx);
                    continue;
                }
                Some(Command::Hold(on)) => {
                    order(&host, Order::Hold(on), &tx);
                    continue;
                }
                Some(Command::LetShare(who)) => {
                    order(&host, Order::Show(who), &tx);
                    continue;
                }
                Some(Command::StopShare(id)) => {
                    order(&front, Order::Stop(id), &tx);
                    continue;
                }
                Some(Command::Cohost(id, on)) => {
                    order(&host, Order::Cohost(id, on), &tx);
                    continue;
                }
                Some(Command::Admit(id)) => {
                    order(&front, Order::Admit(id), &tx);
                    continue;
                }
                Some(Command::Deny(id)) => {
                    order(&front, Order::Deny(id), &tx);
                    continue;
                }
                Some(Command::Remove(id)) => {
                    order(&host, Order::Remove(id), &tx);
                    continue;
                }
                Some(Command::Enter(_) | Command::Look(..)) => continue,
                // A closed channel means the Call was dropped, which also leaves.
                Some(Command::Leave) | None => {
                    files.stop();
                    // Closing takes a while without a connection, and nobody expects to be heard then.
                    if let Some(mic) = &mic {
                        mic.track.mute();
                    }
                    // ponytail: close can await many tasks during a reconnect; bounded so
                    // leaving always finishes.
                    let unlock = async {
                        // Nobody else can, unless a space has another host there. Someone we removed would walk back in, though.
                        let others = room.remote_participants();
                        let stuck = rules.locked && rules.removed.is_empty() && !others.is_empty() && !others.values().any(|other| other.attributes().contains_key("host"));
                        if let Some(host) = host.as_ref().filter(|_| stuck) {
                            host.lock(false).await.map_err(|e| eprintln!("host: {e}")).ok();
                        }
                    };
                    tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(unlock, room.close()) }).await.ok();
                    Input::Left
                }
            },
            source = async { share.as_mut().unwrap().source.recv().await }, if share.is_some() => {
                tx.send(Event::Sharing(source.is_some())).ok();
                match (source, &mut share) {
                    // The same track shows what was picked instead.
                    (Some(_), Some(share)) if share.published.is_some() => {}
                    // Someone else began while the picker was open. The app turns ours off when it hears that it began.
                    (Some(_), Some(_)) if shown(&room) => {}
                    (Some(source), Some(share)) => {
                        share.published = Some(publish_share(&room, source, share.stop.clone()));
                        share.sound = loud.then(|| publish_sound(&room, share.paused.clone(), &tx));
                    }
                    _ => share = None,
                }
                continue;
            }
            Some(done) = files.jobs.join_next() => {
                if let Ok(done) = done { files.done(done); }
                continue;
            }
            Some((from, word)) = studio.words.recv() => {
                studio.hear(from, word);
                continue;
            }
            Some((plan, stopped)) = studio.spare.recv() => {
                studio.spare_now(plan, &stopped);
                continue;
            }
            // Not back in by ourselves: nobody wants to open their Mac into a call with the camera on.
            _ = each_second.tick() => {
                if sleep.lately() < TOO_LONG_ASLEEP {
                    files.tick();
                    studio.tick();
                    continue;
                }
                if let Some(mic) = &mic {
                    mic.track.mute();
                }
                files.stop();
                tokio::time::timeout(Duration::from_secs(5), room.close()).await.ok();
                Input::Slept
            }
            _ = tokio::time::sleep_until(give_up), if state == State::Reconnecting => {
                if let Some(mic) = &mic {
                    mic.track.mute();
                }
                files.stop();
                tokio::time::timeout(Duration::from_secs(5), room.close()).await.ok();
                Input::GaveUp
            }
        };
        let next = state::step(&state, input);
        if next == state {
            continue;
        }
        state = next;
        if state == State::Reconnecting {
            give_up = tokio::time::Instant::now() + GIVE_UP_AFTER;
        }
        // The call thread sends Ended itself, once, after the room is gone.
        if let State::Ended(reason) = state {
            return Ok(reason);
        }
        tx.send(Event::State(state.clone())).ok();
        if state == State::Connected {
            // What was asked for on the way back went to the server's old idea of us, if it forgot us.
            for participant in room.remote_participants().values() {
                muted(participant, &tx);
                take_again(participant, sealed);
            }
        }
    }
}

/// What the host decided, which the server keeps with the room.
#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Rules {
    locked: bool,
    removed: Vec<String>,
    inside: Vec<String>,
    waits: Option<bool>,
    show: Option<String>,
    /// Another number whenever the queue changes.
    knocks: u64,
}

impl Rules {
    fn read(metadata: &str) -> Self {
        serde_json::from_str(metadata).unwrap_or_default()
    }

    /// Whether people wait to be let in. The site has the same rule, web/src/lib/door.ts.
    fn held(&self, room: &str) -> bool {
        self.waits.unwrap_or(room.starts_with('w'))
    }

    fn show(&self) -> String {
        self.show.clone().unwrap_or_else(|| "anyone".into())
    }

    /// Someone who was removed, or came past the lock. A token still works for a few minutes
    /// after the site would refuse a new one.
    fn unwelcome(&self, id: &str) -> bool {
        let here = |list: &[String]| list.iter().any(|other| other == id);
        here(&self.removed) || self.locked && !here(&self.inside)
    }
}

enum Order {
    Lock(bool),
    Remove(String),
    Hold(bool),
    Show(String),
    Stop(String),
    Cohost(String, bool),
    Admit(String),
    Deny(String),
}

/// Tells the server, if we may. The room's metadata says when it's done.
fn order(host: &Option<ask::Host>, order: Order, tx: &mpsc::UnboundedSender<Event>) {
    let Some(host) = host.clone() else {
        return;
    };
    let tx = tx.clone();
    tokio::spawn(async move {
        let answers = matches!(order, Order::Admit(_) | Order::Deny(_));
        let (done, failed) = match order {
            Order::Lock(true) => (host.lock(true).await, "couldn't lock the call. try again."),
            Order::Lock(false) => (host.lock(false).await, "couldn't unlock the call. try again."),
            Order::Remove(id) => (host.remove(&id).await, "couldn't remove them. try again."),
            Order::Hold(on) => (host.hold(on).await, "couldn't change who has to wait. try again."),
            Order::Show(who) => (host.show(&who).await, "couldn't change who can share. try again."),
            Order::Stop(id) => (host.stop(&id).await, "couldn't stop their sharing. try again."),
            Order::Cohost(id, true) => (host.cohost(&id, true).await, "couldn't make them a co-host. try again."),
            Order::Cohost(id, false) => (host.cohost(&id, false).await, "couldn't take that back. try again."),
            Order::Admit(id) => match host.admit(&id).await {
                Ok(()) => (Ok(()), ""),
                Err(e) => (Err(e), e),
            },
            Order::Deny(id) => (host.deny(&id).await, "couldn't say no. try again."),
        };
        if let Err(e) = done {
            eprintln!("host: {e}");
            tx.send(Event::Failed(failed)).ok();
        }
        if answers {
            look_at_queue(&Some(host), &tx);
        }
    });
}

/// Asks who waits, if we may let them in.
fn look_at_queue(host: &Option<ask::Host>, tx: &mpsc::UnboundedSender<Event>) {
    let Some(host) = host.clone() else { return };
    let tx = tx.clone();
    tokio::spawn(async move {
        // Nothing else asks until someone new comes.
        while !tx.is_closed() {
            match host.queue().await {
                Ok(queue) => return drop(tx.send(Event::Queue(queue))),
                Err(e) => eprintln!("queue: {e}"),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

/// Handles a command given before there is a room. False means leave.
fn early(command: Option<Command>, join: &mut Join, devices: &mut Devices, web: &reqwest::Client) -> bool {
    match command {
        Some(Command::Enter(entry)) => join.entry = Some(entry),
        Some(Command::Look(site, room, secret)) => {
            let (tx, web) = (devices.tx.clone(), web.clone());
            tokio::spawn(async move {
                match ask::crowd(&web, &site, &room, secret).await {
                    Ok(crowd) => drop(tx.send(Event::Crowd { room, crowd })),
                    Err(e) => eprintln!("look: {e}"),
                }
            });
        }
        Some(Command::Mic(on)) => join.mic = on,
        Some(Command::Original(on)) => join.original = on,
        Some(Command::Camera(on)) => {
            devices.orders.send(CameraOrder::On(on)).ok();
            join.camera = on;
        }
        Some(Command::Device(command)) => devices.handle(command),
        Some(Command::Draw(..) | Command::Write(..) | Command::Lift | Command::Cut(..) | Command::Ask | Command::Page(..) | Command::Again(..) | Command::Watch(..) | Command::WatchShares(_) | Command::Share(..) | Command::ShareSound(_) | Command::ShareOther | Command::PauseShare(_) | Command::Record(..) | Command::StopRecording | Command::Still(..) | Command::Answer(_) | Command::Lock(_) | Command::Hold(_) | Command::LetShare(_) | Command::StopShare(_) | Command::Cohost(..) | Command::Admit(_) | Command::Deny(_) | Command::Remove(_) | Command::Say(_) | Command::Tell(_) | Command::Sign(..) | Command::OfferFile(..) | Command::RequestFile(..) | Command::CancelFile(..)) => {}
        Some(Command::Leave) | None => return false,
    }
    true
}

/// Why joining failed, as a sentence to show.
fn why(error: &RoomError) -> &'static str {
    use livekit_signaling::SignalError as S;
    match error {
        RoomError::Engine(EngineError::Signal(error)) => match error {
            S::Client(..) | S::TokenFormat => "this invite isn't valid, or it has run out.",
            S::UrlParse(_) => "that server address doesn't make sense.",
            S::Server(..) => "the server had a problem of its own.",
            _ => "couldn't reach the server.",
        },
        RoomError::Engine(EngineError::Connection(_)) => "couldn't reach the server.",
        _ => "something went wrong while connecting.",
    }
}

/// Whether we get someone's screen.
fn shown(room: &Room) -> bool {
    room.remote_participants().values().any(|person| {
        person.track_publications().values().any(|of| of.source() == TrackSource::Screenshare && of.is_subscribed())
    })
}

/// Sends our screen until what this returns is dropped.
fn publish_share(
    room: &std::sync::Arc<Room>,
    source: NativeVideoSource,
    capture: std::sync::mpsc::Sender<()>,
) -> tokio::sync::oneshot::Sender<()> {
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let room = room.clone();
    tokio::spawn(async move {
        let size = source.video_resolution();
        // At most 1280 on the longest side.
        let small = |side: u32| (side * 1280 / size.width.max(size.height).max(1280)).max(2);
        let track = LocalVideoTrack::create_video_track(&format!("screen {}", uuid::Uuid::new_v4().simple()), RtcVideoSource::Native(source));
        let options = TrackPublishOptions {
            source: TrackSource::Screenshare,
            video_codec: VideoCodec::H264,
            // The server gives each viewer the best their line carries. A third version freezes
            // everyone for seconds on an uneven line: its full pictures hold up the others.
            simulcast_layers: Some(vec![VideoPreset::new(
                small(size.width),
                small(size.height),
                800_000,
                15.,
            )]),
            video_encoding: Some(VideoEncoding { max_bitrate: 10_000_000, max_framerate: share::FPS }),
            ..Default::default()
        };
        let us = room.local_participant();
        match us.publish_track(LocalTrack::Video(track.clone()), options).await {
            Ok(_) => {
                tokio::select! {
                    _ = stopped => {}
                    _ = fit_line(&track) => {}
                }
                // The track's own, which changes when the SDK sends everything again after a reconnect.
                if let Err(e) = us.unpublish_track(&track.sid()).await {
                    eprintln!("unpublish screen: {e}");
                }
            }
            Err(e) => {
                eprintln!("publish screen: {e}");
                capture.send(()).ok();
            }
        }
    });
    stop
}

/// Holds back the smaller version of our screen while our line has no room for it.
async fn fit_line(track: &LocalVideoTrack) {
    let mut looks = 0;
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let line = track.get_stats().await.unwrap_or_default().iter().find_map(|stat| match stat {
            RtcStats::CandidatePair(pair) if pair.candidate_pair.nominated => Some(pair.candidate_pair.available_outgoing_bitrate),
            _ => None,
        });
        let was = looks;
        looks = line.map_or(was, |line| share_policy::hold_small(was, line));
        if (looks > 0) != (was > 0) {
            track.set_alone(looks > 0).inspect_err(|e| eprintln!("screen: {e}")).ok();
        }
    }
}

/// Sends what we share sounds like until what this returns is dropped.
fn publish_sound(
    room: &std::sync::Arc<Room>,
    paused: std::sync::Arc<std::sync::atomic::AtomicBool>,
    tx: &mpsc::UnboundedSender<Event>,
) -> share_sound::Sound {
    let mut sound = share_sound::start(paused);
    let (stop, mut stopped) = tokio::sync::oneshot::channel();
    sound.published = Some(stop);
    let (ready, source) = (sound.ready.take().unwrap(), sound.source.clone());
    let (room, tx) = (room.clone(), tx.clone());
    tokio::spawn(async move {
        let failed = || {
            tx.send(Event::ShareSound(false)).ok();
            tx.send(Event::Failed("couldn't send its sound.")).ok();
        };
        match ready.await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return failed(),
            // Stopped before it began.
            Err(_) => return,
        }
        let track = LocalAudioTrack::create_audio_track("screen-audio", RtcAudioSource::Native(source));
        let options = TrackPublishOptions {
            source: TrackSource::ScreenshareAudio,
            // The pauses in music are part of it.
            dtx: false,
            audio_encoding: Some(MUSIC_HIGH_QUALITY_STEREO.encoding),
            ..Default::default()
        };
        let us = room.local_participant();
        if let Err(e) = us.publish_track(LocalTrack::Audio(track.clone()), options).await {
            eprintln!("publish sound: {e}");
            return failed();
        }
        // Not if it was turned off while it started.
        if let Err(tokio::sync::oneshot::error::TryRecvError::Empty) = stopped.try_recv() {
            tx.send(Event::ShareSound(true)).ok();
            stopped.await.ok();
        }
        if let Err(e) = us.unpublish_track(&track.sid()).await {
            eprintln!("unpublish sound: {e}");
        }
    });
    sound
}

/// Our microphone in the call.
struct Mic {
    track: LocalAudioTrack,
    _retire: tokio::sync::oneshot::Sender<()>,
}

impl Drop for Mic {
    fn drop(&mut self) {
        // Reconciliation in the SDK preserves this mute even during publication.
        self.track.mute();
    }
}

/// Clear for a voice, and fits a weak line. The same on the site.
const VOICE: u64 = 32_000;

#[derive(Clone)]
struct Mics {
    room: std::sync::Arc<Room>,
    access: watch::Receiver<Option<bool>>,
    /// One change at a time, or the first could come out last.
    turn: std::sync::Arc<tokio::sync::Mutex<()>>,
    tx: mpsc::UnboundedSender<Event>,
}

impl Mics {
    /// Publishes only after the preceding microphone has been retired. The track is returned
    /// at once so mute works even while access or publication is pending.
    fn publish(&self, source: RtcAudioSource, original: bool, on: bool) -> Mic {
        let track = LocalAudioTrack::create_audio_track("microphone", source);
        if !on {
            track.mute();
        }
        let Self { room, mut access, turn, tx } = self.clone();
        let mic = track.clone();
        let (retire, mut retired) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let granted = tokio::select! {
                _ = &mut retired => return,
                result = access.wait_for(Option::is_some) => result.is_ok_and(|granted| *granted == Some(true)),
            };
            if !granted {
                eprintln!("microphone access denied, not publishing audio");
                return;
            }
            // Keep this turn until cleanup finishes, including a publication that raced retirement.
            let _turn = turn.lock().await;
            if !matches!(retired.try_recv(), Err(tokio::sync::oneshot::error::TryRecvError::Empty)) {
                return;
            }
            let mut options = TrackPublishOptions { source: TrackSource::Microphone, ..Default::default() };
            if original {
                // The pauses in music are part of it.
                options.dtx = false;
                options.audio_encoding = Some(MUSIC_HIGH_QUALITY.encoding);
            } else {
                options.audio_encoding = Some(AudioEncoding { max_bitrate: VOICE });
            }
            let us = room.local_participant();
            if let Err(e) = us.publish_track(LocalTrack::Audio(mic.clone()), options).await {
                eprintln!("publish microphone: {e}");
                mic.mute();
                if matches!(retired.try_recv(), Err(tokio::sync::oneshot::error::TryRecvError::Empty)) {
                    tx.send(Event::MicUnavailable).ok();
                }
                return;
            }
            if matches!(retired.try_recv(), Err(tokio::sync::oneshot::error::TryRecvError::Empty)) {
                // Numbers only a test reads.
                #[cfg(feature = "fake-camera")]
                tokio::spawn(log_audio(room.clone(), mic.clone()));
                tokio::select! {
                    _ = &mut retired => {},
                    _ = hear_ourselves(mic.clone(), tx) => {},
                }
            }
            mic.mute();
            if let Err(e) = us.unpublish_track(&mic.sid()).await {
                eprintln!("unpublish microphone: {e}");
            }
        });
        Mic { track, _retire: retire }
    }
}

/// Forwards media events and turns connection events into state machine input.
fn handle(
    event: RoomEvent,
    tx: &mpsc::UnboundedSender<Event>,
    // By track.
    tasks: &mut HashMap<String, Vec<AbortHandle>>,
    sealed: bool,
    started: Instant,
    opened: &Opened,
) -> Option<Input> {
    match event {
        RoomEvent::TrackSubscribed {
            track: RemoteTrack::Video(track),
            publication,
            participant,
        } => {
            mark("video subscribed", started);
            if sealed {
                let id = participant.identity().to_string();
                let task = tokio::spawn(check_key(id, RemoteTrack::Video(track.clone()), tx.clone(), opened.clone()));
                tasks.entry(track.sid().to_string()).or_default().push(task.abort_handle());
            }
            tx.send(Event::VideoAdded {
                participant: participant.identity().to_string(),
                track: track.sid().to_string(),
                screen: publication.source() == TrackSource::Screenshare,
                name: publication.name(),
                stream: NativeVideoStream::new(track.rtc_track()),
            })
            .ok();
        }
        RoomEvent::TrackUnsubscribed {
            track: RemoteTrack::Video(track),
            participant,
            ..
        } => {
            tasks.remove(track.sid().as_str()).iter().flatten().for_each(AbortHandle::abort);
            tx.send(Event::VideoRemoved {
                participant: participant.identity().to_string(),
                track: track.sid().to_string(),
            })
            .ok();
        }
        RoomEvent::TextStreamOpened { reader, topic, participant_identity } if [CHAT, WORDS, sign::TOPIC].contains(&&*topic) => {
            if let Some(reader) = reader.take() {
                tokio::spawn(hear(reader, participant_identity.to_string(), sealed, topic, tx.clone()));
            }
        }
        RoomEvent::ParticipantConnected(participant) => {
            joined(&participant, tx);
            take(&participant, sealed, tx);
        }
        RoomEvent::ParticipantDisconnected(participant) => {
            // Who comes back may come with another link.
            opened.lock().unwrap().remove(participant.identity().as_str());
            tx.send(Event::ParticipantLeft {
                id: participant.identity().to_string(),
            })
            .ok();
        }
        RoomEvent::TrackPublished { participant, .. } => {
            muted(&participant, tx);
            take(&participant, sealed, tx);
        }
        RoomEvent::TrackUnpublished { participant, .. }
        | RoomEvent::TrackMuted {
            participant: Participant::Remote(participant),
            ..
        }
        | RoomEvent::TrackUnmuted {
            participant: Participant::Remote(participant),
            ..
        } => muted(&participant, tx),
        RoomEvent::TrackSubscribed {
            track: RemoteTrack::Audio(track),
            publication,
            participant,
        } => {
            mark("audio subscribed", started);
            let id = participant.identity().to_string();
            let mine = tasks.entry(track.sid().to_string()).or_default();
            if publication.source() == TrackSource::Microphone {
                let task = tokio::spawn(listen(id.clone(), track.rtc_track(), tx.clone()));
                mine.push(task.abort_handle());
                mine.push(tokio::spawn(patience::wait(participant.clone(), track.clone())).abort_handle());
            }
            if sealed {
                let task = tokio::spawn(check_key(id, RemoteTrack::Audio(track), tx.clone(), opened.clone()));
                mine.push(task.abort_handle());
            }
        }
        RoomEvent::TrackUnsubscribed {
            track: RemoteTrack::Audio(track),
            publication,
            participant,
        } => {
            if let Some(mine) = tasks.remove(track.sid().as_str()) {
                mine.iter().for_each(AbortHandle::abort);
                if publication.source() == TrackSource::Microphone {
                    // Their picture has nothing to wait for now.
                    patience::set(&participant, None);
                }
                tx.send(Event::Voice {
                    id: participant.identity().to_string(),
                    step: 0,
                })
                .ok();
            }
        }
        RoomEvent::E2eeStateChanged { participant, state } => {
            eprintln!("e2ee {}: {state:?}", participant.identity());
        }
        RoomEvent::ConnectionQualityChanged { quality, participant } => {
            let id = match participant {
                Participant::Local(_) => None,
                Participant::Remote(them) => Some(them.identity().to_string()),
            };
            eprintln!("connection {}: {quality:?}", id.as_deref().unwrap_or("us"));
            tx.send(Event::Weak { id, weak: matches!(quality, ConnectionQuality::Poor | ConnectionQuality::Lost) }).ok();
        }
        RoomEvent::Reconnecting => return Some(Input::Reconnecting),
        RoomEvent::Reconnected => return Some(Input::Connected),
        RoomEvent::Disconnected { reason } => {
            eprintln!("disconnected: {reason:?}");
            return Some(Input::Disconnected(reason));
        }
        _ => {}
    }
    None
}

async fn say(us: LocalParticipant, text: String, tx: mpsc::UnboundedSender<Event>) {
    let event = match us.send_text(&text, SendTextOptions::new_with_topic(CHAT)).await {
        Ok(_) => Event::Said { id: None, text },
        Err(e) => {
            eprintln!("say: {e}");
            Event::Unsaid(text)
        }
    };
    tx.send(event).ok();
}

async fn hear(mut reader: TextStreamReader, id: String, sealed: bool, topic: String, tx: mpsc::UnboundedSender<Event>) {
    let info = reader.info();
    // As with sound and video: unencrypted, it could be from anyone.
    if sealed && info.encryption_type == EncryptionType::None {
        return eprintln!("chat from {id} isn't encrypted");
    }
    if info.attributes().contains_key(files::NOTE) {
        return;
    }
    if !wire::valid_size(&topic, info.total_length) {
        return eprintln!("chat from {id} has an invalid size");
    }
    let Some(text) = wire::read_text(&mut reader, &topic).await else { return };
    match topic.as_str() {
        sign::TOPIC => match sign::read(&text) {
            Some(sign) => drop(tx.send(Event::Signed { id, sign })),
            None => eprintln!("sign from {id} makes no sense"),
        },
        WORDS => match wire::phrase(&text) {
            Some(phrase) => drop(tx.send(Event::Told { id, phrase })),
            None => eprintln!("words from {id} make no sense"),
        },
        CHAT => drop(tx.send(Event::Said { id: Some(id), text })),
        _ => {}
    }
}

/// Takes what someone sends, but in a sealed call only if it's encrypted. Whoever runs the server,
/// or knows the room without the key, could otherwise join in and look like anyone else.
fn take(participant: &RemoteParticipant, sealed: bool, tx: &mpsc::UnboundedSender<Event>) {
    if !sealed {
        return;
    }
    for publication in participant.track_publications().values() {
        let encrypted = publication.encryption_type() != EncryptionType::None;
        if publication.is_desired() != encrypted {
            publication.set_subscribed(encrypted);
        }
        if !encrypted {
            let id = participant.identity().to_string();
            eprintln!("not encrypted: {id}");
            tx.send(Event::Locked { id, lock: Some(Lock::Open) }).ok();
        }
    }
}

/// Asks once more for what we take and don't get.
fn take_again(participant: &RemoteParticipant, sealed: bool) {
    let ours = participant.track_publications().into_values();
    ours.filter(|publication| sealed && publication.is_desired() && publication.track().is_none())
        .for_each(|publication| publication.set_subscribed(true));
}

/// Who has a track that our key opened: their link is ours, whatever another track of theirs does.
type Opened = std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>>;

/// Whether to say that the links differ, after so many seconds that brought packets with nothing in them. A
/// picture can stay dark for a second or for other reasons, and one track that opens proves the key.
fn wrong_key(shut: u32, opened: bool) -> bool {
    !opened && shut >= 4
}

/// Finds out whether our key opens someone's track. The SDK doesn't say when it doesn't, but
/// then packets keep coming and nothing is ever decoded from them.
async fn check_key(id: String, track: RemoteTrack, tx: mpsc::UnboundedSender<Event>, opened: Opened) {
    let (mut locked, mut shut, mut before) = (false, 0, 0);
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let (mut opens, mut packets) = (false, 0);
        for stat in track.get_stats().await.unwrap_or_default() {
            let RtcStats::InboundRtp(stat) = stat else {
                continue;
            };
            let got = &stat.inbound;
            let heard = got.total_samples_received.saturating_sub(got.concealed_samples);
            // A few samples count as heard even with the wrong key.
            opens |= got.frames_decoded > 0 || heard * 10 > got.total_samples_received;
            packets = packets.max(stat.received.packets_received);
        }
        if opens {
            opened.lock().unwrap().insert(id.clone());
        } else if packets > before {
            shut += 1;
        }
        before = packets;
        let wrong = !opens && wrong_key(shut, opened.lock().unwrap().contains(&id));
        if wrong != locked {
            locked = wrong;
            if wrong {
                eprintln!("wrong key: {id}");
            }
            tx.send(Event::Locked { id: id.clone(), lock: wrong.then_some(Lock::Key) }).ok();
        }
        if opens {
            return;
        }
    }
}

/// Follows how loud one person's audio is. LiveKit's own speaker levels are rounded to eighths,
/// which makes a quiet voice and a loud one look the same.
async fn listen(id: String, track: RtcAudioTrack, tx: mpsc::UnboundedSender<Event>) {
    let mut frames = NativeAudioStream::new(track, speech::RATE as i32, 1);
    let mut voice = Voice::default();
    let mut speech = Speech::default();
    while let Some(frame) = frames.next().await {
        let length = Duration::from_secs_f32(frame.samples_per_channel as f32 / speech::RATE as f32);
        // Only talking counts, or a dog gets the picture.
        let loudness = if speech.hear(&frame.data) { rms(&frame.data) } else { 0. };
        if let Some(step) = voice.hear(loudness, length) {
            tx.send(Event::Voice { id: id.clone(), step }).ok();
        }
    }
}

/// Listens to our microphone where libwebrtc doesn't, or not as it is. On its own thread: opening one
/// takes a while.
fn ears(source: NativeAudioSource, tx: mpsc::UnboundedSender<Event>) -> std::sync::mpsc::Sender<Listen> {
    let (orders, order) = std::sync::mpsc::channel::<Listen>();
    std::thread::spawn(move || {
        let (mut to, mut open) = (Ear::Shut, None);
        loop {
            let (next, id) = match order.recv_timeout(Duration::from_secs(1)) {
                Ok(order) => order,
                // Unplugged: the system's takes over.
                Err(RecvTimeoutError::Timeout) if open.as_ref().is_some_and(ear::Ear::gone) => (to, "default".into()),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            drop(open.take());
            if to == Ear::Check {
                tx.send(Event::OwnVoice { step: 0 }).ok();
            }
            to = next;
            #[allow(unused_mut)]
            let mut hear: Box<dyn FnMut(&[i16]) + Send> = match to {
                Ear::Shut => continue,
                Ear::Check => {
                    let (tx, mut voice) = (tx.clone(), Voice::default());
                    Box::new(move |samples| {
                        let length = Duration::from_secs_f32(samples.len() as f32 / ear::RATE as f32);
                        if let Some(step) = voice.hear(rms(samples), length) {
                            tx.send(Event::OwnVoice { step }).ok();
                        }
                    })
                }
                Ear::Muted => {
                    let (tx, mut unheard) = (tx.clone(), voice::Unheard::default());
                    Box::new(move |samples| {
                        let length = Duration::from_secs_f32(samples.len() as f32 / ear::RATE as f32);
                        if unheard.hear(rms(samples), length) {
                            tx.send(Event::Unheard).ok();
                        }
                    })
                }
                Ear::Send => {
                    let (source, mut left) = (source.clone(), Vec::new());
                    Box::new(move |samples| {
                        left.extend_from_slice(samples);
                        send_whole(&mut left, &source, 1);
                    })
                }
            };
            #[cfg(feature = "fake-camera")]
            if std::env::var_os("AEROGEL_FAKE_MIC").is_some() {
                // As loud as it gets, and it stays there.
                vowel::vowel(ear::RATE).repeat(2).chunks(480).for_each(|x| hear(&x.iter().map(|x| (x * 0.6 * 32767.) as i16).collect::<Vec<_>>()));
                continue;
            }
            match ear::start(ear::uid(&id).as_deref(), hear) {
                Ok(started) => open = Some(started),
                Err(e) => eprintln!("ear: {e}"),
            }
        }
    });
    orders
}

/// Sends what fills whole frames of 10 ms, which is all libwebrtc takes, and leaves the rest.
fn send_whole(samples: &mut Vec<i16>, source: &NativeAudioSource, channels: u32) {
    const FRAME: u32 = ear::RATE / 100;
    let size = (FRAME * channels) as usize;
    let whole = samples.len() / size * size;
    for frame in samples[..whole].chunks(size) {
        let frame = AudioFrame { data: frame.into(), sample_rate: ear::RATE, num_channels: channels, samples_per_channel: FRAME };
        // Done at once, as the source has no queue.
        if let Some(Err(e)) = source.capture_frame(&frame).now_or_never() {
            eprintln!("ear: {e}");
        }
    }
    samples.drain(..whole);
}

/// Follows how loud our own microphone is, from the numbers libwebrtc keeps on what it sends.
async fn hear_ourselves(mic: LocalAudioTrack, tx: mpsc::UnboundedSender<Event>) {
    // As often as libwebrtc updates the level.
    const EVERY: Duration = Duration::from_millis(100);
    // The level is the highest peak, where others are measured by their average. This
    // makes the test voice come out the same both ways.
    // ponytail: one number for every voice; tune it on real ones if our name runs heavy or light.
    const PEAK: f32 = 6.;
    let mut voice = Voice::default();
    // The one before may have gone in the middle of a word.
    tx.send(Event::OwnVoice { step: 0 }).ok();
    loop {
        tokio::time::sleep(EVERY).await;
        let level = match mic.is_muted() {
            true => 0.,
            false => mic
                .get_stats()
                .await
                .unwrap_or_default()
                .iter()
                .find_map(|s| match s {
                    RtcStats::MediaSource(m) => Some(m.audio.audio_level as f32),
                    _ => None,
                })
                .unwrap_or(0.),
        };
        if let Some(step) = voice.hear(level / PEAK, EVERY)
            && tx.send(Event::OwnVoice { step }).is_err()
        {
            return;
        }
    }
}

fn joined(participant: &RemoteParticipant, tx: &mpsc::UnboundedSender<Event>) {
    tx.send(Event::ParticipantJoined {
        id: participant.identity().to_string(),
        name: participant.name(),
        host: participant.attributes().contains_key("host"),
    })
    .ok();
    tx.send(Event::Cohost { id: participant.identity().to_string(), on: cohost(&participant.attributes()) }).ok();
    muted(participant, tx);
}

/// The site takes it back by leaving it empty.
fn cohost(attributes: &HashMap<String, String>) -> bool {
    attributes.get("cohost").is_some_and(|yes| yes == "yes")
}

fn muted(participant: &RemoteParticipant, tx: &mpsc::UnboundedSender<Event>) {
    let publications = participant.track_publications();
    let off = |source| {
        !publications
            .values()
            .any(|p| p.source() == source && !p.is_muted())
    };
    tx.send(Event::Muted {
        id: participant.identity().to_string(),
        mic: off(TrackSource::Microphone),
        camera: off(TrackSource::Camera),
    })
    .ok();
}

/// AEROGEL_LOG_VIDEO=<ms>: that often, per remote video track, what has come of it so far and how often we asked for it again,
/// and per size of ours what went out and how often we were asked.
#[cfg(feature = "fake-camera")]
async fn log_video(room: std::sync::Arc<Room>, every: Duration) {
    loop {
        tokio::time::sleep(every).await;
        let mut line = format!("video: {}", std::time::UNIX_EPOCH.elapsed().unwrap().as_millis());
        for participant in room.remote_participants().values() {
            for publication in participant.track_publications().values() {
                let Some(RemoteTrack::Video(track)) = publication.track() else {
                    continue;
                };
                for stat in track.get_stats().await.unwrap_or_default() {
                    if let RtcStats::InboundRtp(i) = stat {
                        line += &format!(
                            " | {} packets {} decoded {} key {} pli {} nack {}",
                            participant.identity(),
                            i.received.packets_received,
                            i.inbound.frames_decoded,
                            i.inbound.key_frames_decoded,
                            i.inbound.pli_count,
                            i.inbound.nack_count
                        );
                    }
                }
            }
        }
        for stat in room.get_stats().await.map(|stats| stats.publisher_stats).unwrap_or_default() {
            if let RtcStats::OutboundRtp(o) = stat {
                if o.stream.kind == "video" {
                    line += &format!(
                        " | ours {} packets {} encoded {} key {} pli {}",
                        o.outbound.rid, o.sent.packets_sent, o.outbound.frames_encoded, o.outbound.key_frames_encoded, o.outbound.pli_count
                    );
                }
            }
        }
        eprintln!("{line}");
    }
}

/// Every 2 s: bytes the mic sent, and per remote audio track the samples played and how
/// many of them were concealment (lost or late audio filled in).
#[cfg(feature = "fake-camera")]
async fn log_audio(room: std::sync::Arc<Room>, mic: LocalAudioTrack) {
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let sent: u64 = mic
            .get_stats()
            .await
            .unwrap_or_default()
            .iter()
            .filter_map(|s| match s {
                RtcStats::OutboundRtp(o) => Some(o.sent.bytes_sent),
                _ => None,
            })
            .sum();
        let mut line = format!("audio: mic sent {sent} B");
        for participant in room.remote_participants().values() {
            for publication in participant.track_publications().values() {
                let Some(RemoteTrack::Audio(track)) = publication.track() else {
                    continue;
                };
                for stat in track.get_stats().await.unwrap_or_default() {
                    if let RtcStats::InboundRtp(i) = stat {
                        line += &format!(
                            " | {} samples {} concealed {}",
                            participant.identity(),
                            i.inbound.total_samples_received,
                            i.inbound.concealed_samples
                        );
                    }
                }
            }
        }
        eprintln!("{line}");
    }
}

/// The frame's CVPixelBuffer, if the decoder produced one. Counts the frame either way.
pub fn pixel_buffer(
    frame: &BoxVideoFrame,
    stats: &FrameStats,
) -> Option<CFRetained<CVPixelBuffer>> {
    // The picture comes in an autoreleased wrapper, which a thread without a pool of its own
    // would keep until it ends (LiveKit issue 1763).
    objc2::rc::autoreleasepool(|_| {
        let Some(native) = frame.buffer.as_native() else {
            stats.needs_copy.fetch_add(1, Relaxed);
            return None;
        };
        let Some(buffer) = NonNull::new(native.get_cv_pixel_buffer().cast()) else {
            stats.needs_copy.fetch_add(1, Relaxed);
            return None;
        };
        let owned = unsafe { CFRetained::retain(buffer) };
        stats.native.fetch_add(1, Relaxed);
        Some(owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture that stays dark for a second is no proof of another link, and none at all once their sound opens
    /// with our key. Four seconds of packets with nothing in them are, also from someone who is muted.
    #[test]
    fn links_differ_only_on_proof() {
        assert!(!wrong_key(1, false));
        assert!(!wrong_key(3, false));
        assert!(wrong_key(4, false));
        assert!(!wrong_key(4, true));
        assert!(!wrong_key(60, true));
    }

    /// What tells a call that is back from one that only looks it: the credentials of the pair that carries it, and of
    /// no other. After a restart the old candidates are still listed, and so is the pair that carried it before.
    #[test]
    fn the_credentials_a_connection_runs_on_are_those_of_its_selected_pair() {
        use livekit::rtc_engine::carrying_ufrag;
        let stats = |selected: &str, new: &str| -> Vec<livekit::webrtc::stats::RtcStats> {
            serde_json::from_value(serde_json::json!([
                { "type": "local-candidate", "id": "old", "usernameFragment": "aaaa" },
                { "type": "local-candidate", "id": "new", "usernameFragment": new },
                { "type": "candidate-pair", "id": "pair-old", "localCandidateId": "old" },
                { "type": "candidate-pair", "id": "pair-new", "localCandidateId": "new" },
                { "type": "transport", "id": "t", "selectedCandidatePairId": selected },
            ])).unwrap()
        };
        assert_eq!(carrying_ufrag(&stats("pair-old", "bbbb")).as_deref(), Some("aaaa"));
        assert_eq!(carrying_ufrag(&stats("pair-new", "bbbb")).as_deref(), Some("bbbb"));
        // Nothing to go by is no evidence: the wait is then as long as it was.
        assert_eq!(carrying_ufrag(&stats("", "bbbb")), None);
        assert_eq!(carrying_ufrag(&stats("pair-new", "")), None);
        assert_eq!(carrying_ufrag(&stats("pair-gone", "bbbb")), None);
        assert_eq!(carrying_ufrag(&[]), None);
    }

    /// Counted, it would unmute the camera when it is turned on again before it has stopped, and the others see black.
    #[tokio::test]
    async fn a_picture_from_a_camera_that_is_stopping_does_not_count() {
        use objc2_core_video::{CVPixelBufferCreate, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange};
        let picture = || unsafe {
            let mut made = std::ptr::null_mut();
            CVPixelBufferCreate(None, 16, 16, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, None, NonNull::from(&mut made));
            CFRetained::from_raw(NonNull::new(made).unwrap())
        };
        let (own, pictured) = watch::channel(None);
        let on = std::sync::Arc::new(AtomicBool::new(false));
        let sink = camera::Sink { source: NativeVideoSource::new(Default::default(), false), own, on: on.clone() };
        sink.deliver(picture());
        assert!(pictured.borrow().is_none());
        on.store(true, Relaxed);
        sink.deliver(picture());
        assert!(pictured.borrow().is_some());
    }

    #[test]
    fn receiver_buffer_owner_outlives_frame_then_releases_without_thread_exit() {
        use std::ffi::c_void;
        use std::sync::Arc;
        use std::sync::atomic::Ordering::SeqCst;
        use livekit::webrtc::video_frame::{VideoBuffer, VideoFrame, VideoRotation, native::NativeBuffer};
        use objc2_core_video::{CVPixelBufferCreateWithBytes, CVPixelBufferGetWidth,
            CVPixelBufferGetHeight, kCVPixelFormatType_32BGRA, kCVReturnSuccess};

        struct TestPixels {
            bytes: [u8; 16*8*4],
            release_count: Arc<AtomicU64>,
        }
        unsafe extern "C-unwind" fn released(context: *mut c_void, _: *const c_void) {
            let pixels = unsafe { Box::from_raw(context.cast::<TestPixels>()) };
            pixels.release_count.fetch_add(1, SeqCst);
        }

        std::thread::spawn(|| {
            let release_count = Arc::new(AtomicU64::new(0));
            let stats = FrameStats::default();
            for expected in 1..=64 {
                let mut pixels = Box::new(TestPixels { bytes: [0; 16*8*4], release_count: release_count.clone() });
                let base = NonNull::from(&mut pixels.bytes[0]).cast();
                let context = Box::into_raw(pixels).cast();
                let mut ptr = std::ptr::null_mut();
                assert_eq!(unsafe {
                    CVPixelBufferCreateWithBytes(None,16,8,kCVPixelFormatType_32BGRA,base,16*4,
                        Some(released),context,None,NonNull::from(&mut ptr))
                }, kCVReturnSuccess);
                let native = unsafe { NativeBuffer::from_cv_pixel_buffer(ptr.cast()) };
                let frame = VideoFrame::new(VideoRotation::VideoRotation0, Box::new(native) as Box<dyn VideoBuffer>);
                let owned = pixel_buffer(&frame, &stats).unwrap();
                assert_eq!(CFRetained::as_ptr(&owned).as_ptr(), ptr);
                drop(frame);
                assert_eq!(release_count.load(SeqCst),expected-1);
                assert_eq!((CVPixelBufferGetWidth(&owned),CVPixelBufferGetHeight(&owned)),(16,8));
                drop(owned);
                assert_eq!(release_count.load(SeqCst),expected, "temporary native wrapper retained a released frame");
            }
            assert_eq!(stats.native.load(Relaxed),64);
            assert_eq!(stats.needs_copy.load(Relaxed),0);
        }).join().unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn muting_again_turns_off_a_microphone_that_came_on() {
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 100);
        let mic = LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(source));
        mic.mute();
        // As when it was published just as we muted it.
        mic.enable();
        mic.mute();
        assert!(mic.is_muted() && !mic.is_enabled());
        mic.unmute();
        assert!(!mic.is_muted() && mic.is_enabled());
    }

    #[test]
    fn camera_obeys_orders_queued_during_permission_prompt() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (mut on, mut chosen) = (true, Some("old".into()));
        tx.send(CameraOrder::Use("new".into())).unwrap();
        tx.send(CameraOrder::On(false)).unwrap();
        assert!(drain_camera_orders(&rx, &mut on, &mut chosen));
        assert!(!on);
        assert_eq!(chosen.as_deref(), Some("new"));
        tx.send(CameraOrder::On(true)).unwrap();
        drop(tx);
        assert!(!drain_camera_orders(&rx, &mut on, &mut chosen));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn retiring_a_microphone_mutes_before_the_publication_worker_can_run() {
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 100);
        let track = LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(source));
        let (retire, mut retired) = tokio::sync::oneshot::channel();
        let mic = Mic { track: track.clone(), _retire: retire };
        assert!(!track.is_muted());
        drop(mic);
        assert!(track.is_muted() && !track.is_enabled());
        assert!(matches!(retired.try_recv(), Err(tokio::sync::oneshot::error::TryRecvError::Closed)));
    }

    #[test]
    fn an_audio_device_is_found_by_id_then_name() {
        let device = |id: &str, name: &str| (id.to_string(), name.to_string());
        let all = [device("default", "Desk"), device("7", "Desk"), device("9", "Headset")];
        assert_eq!(find(&all, Some("9")), Some("9"));
        assert_eq!(find(&all, Some("Headset")), Some("9"));
        assert_eq!(find(&all, Some("gone")), None);
        let used = |wanted| choices(all.to_vec(), wanted).iter().position(|c| c.used);
        assert_eq!((used(None), used(Some("Headset")), used(Some("gone"))), (Some(0), Some(2), Some(0)));
    }
}
