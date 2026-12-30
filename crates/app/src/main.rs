use std::sync::Arc;
use crate::theme::{CORNER, HIGH, HIGH_LARGE};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use call::FrameStats;
use futures_util::StreamExt;
use gpui::{
    Animation, AnimationExt, AnyElement, AnyWindowHandle, CursorStyle, Div, FocusHandle, KeyDownEvent, KeyUpEvent, ModifiersChangedEvent, MouseButton, MouseDownEvent, Entity, Stateful, Task, pulsating_between,
    App, Bounds, ClipboardItem, Font, FontWeight, Context, QuitMode, TitlebarOptions, Window, WeakEntity, WindowBackgroundAppearance,
    WindowBounds, WindowOptions, div, point, ObjectFit, Pixels, Point, Rgba, SharedString, Size, Svg, TextRun, font, prelude::*, px, size,
    surface, svg,
};
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::CFRetained;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
};

mod alone;
mod bar;
mod before;
mod bubbles;
mod bubble_policy;
mod calendar;
mod chat;
mod director;
mod door;
mod draw;
mod ended;
mod field;
mod film;
mod folder;
mod grab;
mod home;
mod greet;
mod invite;
mod kept;
mod keys;
mod layout;
mod link;
mod math;
mod menu;
mod motion;
mod note;
mod notes;
mod page;
mod picker;
mod recent;
mod record;
mod settings;
mod sharing;
mod sign;
mod space;
mod strip;
#[cfg(test)]
mod tests;
mod theme;
mod tools;
mod words;

use chat::Chat;
use field::Field;
use link::Link;
use motion::{Fade, Motion};
use theme::{Edge, Theme};

/// Phosphor icons, colored by the theme.
mod icon {
    pub const MIC: &[u8] = include_bytes!("../icons/microphone-duotone.svg");
    pub const MIC_OFF: &[u8] = include_bytes!("../icons/microphone-slash-duotone.svg");
    /// Solid, to stay readable at tile size.
    pub const MIC_OFF_SMALL: &[u8] = include_bytes!("../icons/microphone-slash-fill.svg");
    /// Someone's connection is bad.
    pub const WEAK: &[u8] = include_bytes!("../icons/cell-signal-low-fill.svg");
    pub const CAMERA: &[u8] = include_bytes!("../icons/video-camera-duotone.svg");
    pub const CAMERA_OFF: &[u8] = include_bytes!("../icons/video-camera-slash-duotone.svg");
    pub const BACKGROUND: &[u8] = include_bytes!("../icons/user-focus-duotone.svg");
    pub const CARET: &[u8] = include_bytes!("../icons/caret-up.svg");
    pub const DOWN: &[u8] = include_bytes!("../icons/caret-down.svg");
    pub const PLUS: &[u8] = include_bytes!("../icons/plus.svg");
    pub const MINUS: &[u8] = include_bytes!("../icons/minus.svg");
    pub const CHECK: &[u8] = include_bytes!("../icons/check.svg");
    pub const CLOSE: &[u8] = include_bytes!("../icons/x.svg");
    pub const COPY: &[u8] = include_bytes!("../icons/copy-duotone.svg");
    pub const INVITE: &[u8] = include_bytes!("../icons/user-plus-duotone.svg");
    pub const EVERYONE: &[u8] = include_bytes!("../icons/users-three-duotone.svg");
    pub const LOCK: &[u8] = include_bytes!("../icons/lock-simple-duotone.svg");
    pub const UNLOCK: &[u8] = include_bytes!("../icons/lock-simple-open-duotone.svg");
    pub const RENEW: &[u8] = include_bytes!("../icons/arrows-clockwise-duotone.svg");
    pub const AGAIN: &[u8] = include_bytes!("../icons/arrow-counter-clockwise-duotone.svg");
    pub const HOME: &[u8] = include_bytes!("../icons/house-duotone.svg");
    pub const SETTINGS: &[u8] = include_bytes!("../icons/gear-duotone.svg");
    pub const LINK: &[u8] = include_bytes!("../icons/link-simple-duotone.svg");
    pub const PHONE: &[u8] = include_bytes!("../icons/phone-duotone.svg");
    pub const BAR: &[u8] = include_bytes!("../icons/dots-three-outline-duotone.svg");
    pub const KEYBOARD: &[u8] = include_bytes!("../icons/keyboard-duotone.svg");
    pub const BACK: &[u8] = include_bytes!("../icons/arrow-counter-clockwise-duotone.svg");
    pub const PALETTE: &[u8] = include_bytes!("../icons/palette-duotone.svg");
    pub const MORE: &[u8] = include_bytes!("../icons/dots-three-bold.svg");
    pub const CHAT: &[u8] = include_bytes!("../icons/chat-duotone.svg");
    pub const SHARE: &[u8] = include_bytes!("../icons/monitor-arrow-up-duotone.svg");
    pub const FOLDER: &[u8] = include_bytes!("../icons/folder-open-duotone.svg");
    pub const FILM: &[u8] = include_bytes!("../icons/file-video-duotone.svg");
    pub const CAPTIONS: &[u8] = include_bytes!("../icons/closed-captioning-duotone.svg");
    pub const RECORD: &[u8] = include_bytes!("../icons/record-duotone.svg");
    pub const SPEAKER: &[u8] = include_bytes!("../icons/speaker-high-duotone.svg");
    pub const SPEAKER_OFF: &[u8] = include_bytes!("../icons/speaker-slash-duotone.svg");
    pub const PAUSE: &[u8] = include_bytes!("../icons/pause-duotone.svg");
    pub const PLAY: &[u8] = include_bytes!("../icons/play-duotone.svg");
    pub const LASER: &[u8] = include_bytes!("../icons/flashlight-duotone.svg");
    pub const PEN: &[u8] = include_bytes!("../icons/pencil-simple-duotone.svg");
    pub const MARKER: &[u8] = include_bytes!("../icons/highlighter-duotone.svg");
    pub const ARROW: &[u8] = include_bytes!("../icons/arrow-up-right-duotone.svg");
    pub const BOX: &[u8] = include_bytes!("../icons/rectangle-duotone.svg");
    pub const TEXT: &[u8] = include_bytes!("../icons/text-t-duotone.svg");
    pub const ERASER: &[u8] = include_bytes!("../icons/eraser-duotone.svg");
    pub const PIN: &[u8] = include_bytes!("../icons/push-pin-duotone.svg");
    pub const UNDO: &[u8] = include_bytes!("../icons/arrow-u-up-left-duotone.svg");
    pub const CLEAR: &[u8] = include_bytes!("../icons/trash-duotone.svg");
    pub const CALENDAR: &[u8] = include_bytes!("../icons/calendar-plus-duotone.svg");
    pub const HAND: &[u8] = include_bytes!("../icons/hand-duotone.svg");
    pub const YES: &[u8] = include_bytes!("../icons/thumbs-up-duotone.svg");
    pub const HEART: &[u8] = include_bytes!("../icons/heart-duotone.svg");
    pub const LAUGH: &[u8] = include_bytes!("../icons/smiley-duotone.svg");
    pub const HAND_SMALL: &[u8] = include_bytes!("../icons/hand-fill.svg");
    pub const YES_SMALL: &[u8] = include_bytes!("../icons/thumbs-up-fill.svg");
    pub const HEART_SMALL: &[u8] = include_bytes!("../icons/heart-fill.svg");
    pub const LAUGH_SMALL: &[u8] = include_bytes!("../icons/smiley-fill.svg");
    pub const LEAVE: &[u8] = include_bytes!("../icons/phone-disconnect-duotone.svg");
}

/// How long joining takes before it says so.
const SLOW_JOIN: Duration = Duration::from_millis(400);

/// How long the copy button says it did.
const COPIED: Duration = Duration::from_millis(1500);

/// The voice step that counts as talking. The one below it is often just the room.
const TALKING: u8 = 2;

/// How long the mouse rests before the bars fade, and how long they take to go and come back.
const REST: Duration = Duration::from_secs(3);
/// A camera that takes this long gets a word about it.
const SLOW_CAMERA: Duration = Duration::from_millis(1500);
const FADE_OUT: Duration = Duration::from_millis(600);
/// How long a picture may stand still before it looks like a camera that is off. As on the site.
const STANDS: Duration = Duration::from_secs(10);
const FADE_BLOCK: Duration = Duration::from_millis(400);
const FADE_IN: Duration = Duration::from_millis(160);

/// How often we see who is in the calls on the screen before one.
const LOOK: Duration = Duration::from_secs(20);
/// How long others get to come back after we do; a server restart cuts everyone off.
const COME_BACK: Duration = Duration::from_secs(5);
/// How long two screens are up before one gives way. A picker that came too late has its own up
/// for a moment, and nobody stops for that.
const CROSSED: Duration = Duration::from_secs(1);
/// How long the header says what went wrong.
const FAILED_FOR: Duration = Duration::from_secs(8);

/// One tile per person in the room, camera or not.
struct Stage {
    this: WeakEntity<Self>,
    call: Arc<call::Call>,
    /// What we joined, to join it again.
    join: call::Join,
    /// The link to this call. None if we came in with only a token.
    invite: Option<Link>,
    /// The call is our own, not one we were sent.
    fresh: bool,
    /// On the first screen, with the camera and sound left alone, and not getting ready for a call.
    home: bool,
    /// Where the blocks there look, and when that last moved.
    gaze: Option<Motion>,
    gazed: Option<Instant>,
    /// The name others see.
    name: Entity<Field>,
    /// Who is in the call we were sent a link to.
    crowd: Option<call::Crowd>,
    /// What went wrong with the last link opened.
    trouble: Option<&'static str>,
    /// They pressed the button at the door before giving a name.
    nameless: bool,
    /// Set while the button says the link was copied.
    copied: Option<Task<()>>,
    /// The open list of microphones or cameras.
    picker: Option<picker::Picker>,
    /// The microphone and speaker in use, once we were told.
    using: Option<[Option<call::Choice>; 2]>,
    /// Whether this microphone has heard us.
    audible: bool,
    /// The link is on show.
    inviting: bool,
    /// The reactions are on show.
    reacting: bool,
    /// For how many ticks we have talked with our hand up.
    talked: u32,
    /// When we last told someone that it is.
    told: std::collections::HashMap<String, Instant>,
    /// When we last asked who has a hand up, and the wait for the next time.
    asked_hands: Option<Instant>,
    asking_hands: Option<Task<()>>,
    /// We asked for lines since we last looked.
    asked_lines: bool,
    /// macOS is set to reduce motion.
    still: bool,
    /// The calls of others we were in, newest first, and who is in them now, by room.
    recent: Vec<recent::Recent>,
    spaces: Vec<space::Space>,
    spaces_unavailable: bool,
    /// Whose page is open, on the first screen.
    space: Option<usize>,
    /// A new one's name.
    naming: Option<Entity<field::Field>>,
    form: Option<calendar::Form>,
    there: std::collections::HashMap<String, call::Crowd>,
    /// Who was right-clicked and where, to offer to remove them.
    asked: Option<(String, Point<Pixels>)>,
    /// The host made us a co-host: we can let people in, share, and end what someone shows.
    helps: bool,
    /// Set while the header says so.
    promoted: Option<Task<()>>,
    /// Nobody new gets in.
    shut: bool,
    /// People wait until the host lets them in.
    holds: bool,
    /// Who may show their screen besides the host, as `call::Call::let_share` takes it.
    show: String,
    /// That is being picked.
    picking_show: bool,
    /// Who does, if we are the host: the id and the name of each.
    queue: Vec<(String, String)>,
    /// What we asked for as the host and didn't get, and the wait until it goes.
    failed: Option<(SharedString, Task<()>)>,
    /// Our own connection is what makes it bad.
    weak: bool,
    /// We talked while muted.
    unheard: Option<note::Note>,
    /// Since when our camera is on without a picture.
    warming: Option<Instant>,
    /// The last way in we had to each call, by room: a locked one knows us by it.
    seats: std::collections::HashMap<String, Arc<std::sync::Mutex<Option<String>>>>,
    /// We were told who was here before us.
    looked: bool,
    /// Someone else has been in this call.
    met: bool,
    /// Whether someone coming in makes a sound.
    chimes: bool,
    /// Calls start with the mic off, or the camera.
    muted: bool,
    unseen: bool,
    /// What of `theme` was picked in the settings.
    style: theme::Style,
    settings: Option<gpui::AnyWindowHandle>,
    /// What it shows.
    part: settings::Part,
    /// What is where in the bar.
    bar: bar::Order,
    /// It has no words, also where there is room for them.
    bare: bool,
    /// What of it the mouse is down on.
    carry: Option<bar::Carry>,
    /// Where it was right clicked, and on what.
    bar_asked: Option<(Point<Pixels>, Option<bar::Item>)>,
    /// When it was last let go.
    shifted: Option<Instant>,
    /// Of the bar here, and of the one in the settings.
    spots: [bar::Spots; 2],
    keys: keys::Keys,
    learning: Option<keys::Learning>,
    /// The settings show the keys for drawing, not those for a call.
    draw_keys: bool,
    /// The theme or the key the mouse is on in the settings.
    pointed: Option<&'static str>,
    /// Which color the panel of macOS changes, by its place in `Style::picked`, while that is open.
    dyeing: Option<usize>,
    chime: greet::Chime,
    /// What we are told while nobody is here.
    alone: Fade,
    /// What is around our picture before a call.
    around: Fade,
    /// We closed it. It comes back once someone has been here since.
    alone_closed: bool,
    bars: Fade,
    /// When the mouse last moved, or something else called for the bars.
    stirred: Instant,
    /// Waits for the mouse to rest. None once it has.
    resting: Option<Task<()>>,
    /// Follow the current call; dropped with it.
    listening: Vec<Task<()>>,
    /// Own each remote video sink until its subscription ends. Dropping a task closes its stream.
    videos: std::collections::HashMap<String, Task<()>>,
    /// Lets go of people who didn't come back with us.
    sweep: Option<Task<()>>,
    joined: Instant,
    connected: Option<Instant>,
    /// How long the call that ended was.
    lasted: Option<Duration>,
    /// Everyone who was in the call, with their color, and whose screens were shown: ours is "".
    /// To say once it is over, and gone with the next call.
    company: Vec<(String, String, usize)>,
    showed: Vec<String>,
    stats: Arc<FrameStats>,
    mic: Device,
    camera: Device,
    state: call::State,
    tiles: Vec<Tile>,
    /// Shared screens. Only the first is shown; two people can start at the same moment.
    shares: Vec<Tile>,
    /// We share ours, or are picking what.
    sharing: bool,
    /// Others keep the last picture of it.
    paused: bool,
    /// Others hear it.
    share_heard: bool,
    /// What to share is being asked, and whether with its sound.
    asking_share: bool,
    share_loud: bool,
    tape: record::Tape,
    /// A recording that was cut short, until we have been told.
    cut: Option<std::path::PathBuf>,
    /// Our own tile.
    me: Tile,
    /// The tiles as last drawn.
    drawn: Vec<Tile>,
    /// People who left, still fading out.
    leaving: Vec<Tile>,
    chat: Chat,
    /// The window we are in.
    window: Option<AnyWindowHandle>,
    /// Whether to fold into bubbles while another app is in front.
    folds: bool,
    /// The bubbles didn't open in this call.
    unfoldable: bool,
    /// Another app is in front.
    away: bool,
    /// No part of the window is on a screen: behind others, minimized or on another desktop.
    covered: bool,
    /// The window made way for bubbles.
    folded: bool,
    bubbles: Option<AnyWindowHandle>,
    /// The floating window itself is out of sight.
    bubbles_covered: bool,
    opening: Option<Task<()>>,
    /// Who has one, by id.
    bubbled: Vec<String>,
    bubble_mode: bubble_policy::Mode,
    bubble_pin: Option<String>,
    /// Where they were dragged: their bottom right.
    bubbles_at: Option<Point<Pixels>>,
    /// The bar over other apps while we share.
    strip: Option<AnyWindowHandle>,
    strip_opening: Option<Task<()>>,
    /// We closed it. It stays away until we share again.
    strip_closed: bool,
    /// The middle of where it was dragged.
    strip_at: Option<Point<Pixels>>,
    /// Who waits at our link is shown over other apps, and the window that does.
    waits: bool,
    before: Option<AnyWindowHandle>,
    before_opening: Option<Task<()>>,
    /// We closed it. It stays away while the same people wait.
    before_closed: bool,
    /// Where the mouse went down on the bubbles or that bar.
    pressed: Option<Point<Pixels>>,
    /// Waits to see which app stays in front.
    looking: Option<Task<()>>,
    /// Whether to leave is being asked.
    asking: bool,
    /// Waits for the end of this call.
    over: Option<futures_channel::oneshot::Sender<()>>,
    /// Takes the keys that no text field wants.
    focus: FocusHandle,
    /// Unmuted only for as long as the space bar is down.
    held_open: bool,
    drawing: draw::Drawing,
    /// Calls are cut like a film, not shown as a grid.
    film: bool,
    /// Who we keep in the picture.
    held: Option<String>,
    /// Our own picture is put away.
    unshown: bool,
    /// How many are large in a film, and whether one of them only keeps the place.
    front: usize,
    spare: bool,
    /// How many places in it are large, also those of people nobody looks at right now.
    wide: usize,
    director: director::Director,
    directing: Option<Task<()>>,
    /// Write down who talks when, and what there is so far of this call.
    noting: bool,
    notes: Option<notes::Notes>,
    /// Send what we say as text, if this Mac can write it down, and whether it does so now.
    writing: bool,
    able: words::Able,
    scribing: bool,
    cutter: words::Cutter,
    /// Takes what the Mac hears us say.
    ear: Option<Task<()>>,
    /// What was said, by us and the others.
    words: words::Words,
    /// It is open to be read again, and how far down.
    missing: bool,
    missed: gpui::ScrollHandle,
    /// Our own picture, while it is held.
    grab: Option<grab::Grab>,
    /// Where we sit in a call of two.
    corner: layout::Corner,
    /// The space last laid out in and the gap between tiles.
    room: (Size<Pixels>, Pixels),
    /// Who talked last. Those with the camera off look at them.
    heard: Option<String>,
    /// When tiles were last moved, while any are moving.
    moved: Option<Instant>,
    launched: Instant,
    theme: Theme,
    /// The window background last applied, so render only sets it when the theme changes it.
    background: WindowBackgroundAppearance,
    painted: bool,
    /// Window paints, to tell drawn frames from frames that arrived while the window was
    /// hidden (GPUI skips painting an occluded window).
    renders: Arc<AtomicU64>,
}

/// Our own microphone or camera.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Device {
    On,
    Off,
    /// Access denied, or none there.
    Unavailable,
}

#[derive(Clone, Default)]
struct Tile {
    /// The participant's identity.
    id: String,
    name: String,
    /// Index into the theme's tints, kept while they're here.
    tint: usize,
    mic_off: bool,
    /// How loud they are talking, 0 to `call::VOICE_STEPS`.
    voice: u8,
    camera_off: bool,
    /// Reported gone while we were cut off. A reconnect reports everyone as gone, then as here.
    missing: bool,
    /// Why we can't see or hear them.
    lock: Option<call::Lock>,
    /// Their own connection is what makes them hard to see or hear.
    weak: bool,
    /// Since when their picture stands still, so that the sound has the line to itself. And how far it is gone, once
    /// that took long.
    away: Option<Instant>,
    gone: Option<Fade>,
    /// They started the call.
    host: bool,
    /// The host made them a co-host.
    helps: bool,
    /// It is what they share, not them.
    screen: bool,
    /// The name of that share's track.
    capture: String,
    /// The picture is not about them now.
    small: bool,
    /// The camera track subscribed, if any.
    track: Option<String>,
    /// How large we asked the server to send it.
    view: call::View,
    /// When their hand went up, in ms since 1970, and what they show for a moment.
    hand: Option<u64>,
    react: Option<(call::React, Instant)>,
    /// When they last talked.
    spoke: Option<Instant>,
    frame: Option<CFRetained<CVPixelBuffer>>,
    /// None until first laid out.
    motion: Option<Motion>,
    /// Where the eyes go with the camera off, in hundredths.
    eyes: Option<Motion>,
}

impl Stage {
    fn new(
        join: call::Join,
        launched: Instant,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        let stats = Arc::new(FrameStats::default());
        #[cfg(feature = "shot")]
        let counted = stats.clone();

        // Leave so the far side sees us go at once instead of after a timeout.
        cx.on_app_quit(|this: &mut Self, _| {
            this.notes.take().into_iter().for_each(notes::Notes::save);
            let call = this.call.clone();
            call.leave();
            let folder = this.tape.folder.take();
            async move {
                call.ended().await;
                folder.inspect(folder::Folder::settle);
            }
        })
        .detach();

        let path = Theme::path();
        cx.spawn(async move |this, cx| {
            // ponytail: polls the file's mtime twice a second; a file watcher if this ever shows in CPU.
            let modified = |path: &std::path::Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
            let mut seen = modified(&path);
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let now = modified(&path);
                if now == seen {
                    continue;
                }
                seen = now;
                if this.update(cx, |this, cx| this.restyle(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();

        let renders = Arc::new(AtomicU64::new(0));
        // Numbers only a test reads.
        #[cfg(feature = "shot")]
        let paints = renders.clone();
        #[cfg(feature = "shot")]
        let executor = cx.background_executor().clone();
        #[cfg(feature = "shot")]
        cx.background_executor()
            .spawn(async move {
                loop {
                    executor.timer(Duration::from_secs(2)).await;
                    eprintln!(
                        "frames: native {} needs_copy {} renders {}",
                        counted.native.load(Relaxed),
                        counted.needs_copy.load(Relaxed),
                        paints.load(Relaxed)
                    );
                }
            })
            .detach();

        let state = match join.entry {
            Some(_) => call::State::Connecting,
            None => call::State::Waiting,
        };
        let (call, events) = call::join(join.clone());
        let spaces = space::load();
        if let Err(e) = &spaces { eprintln!("spaces: {e}"); }
        let spaces_unavailable = spaces.is_err();
        let mut stage = Self {
            call: Arc::new(call),
            join: join.clone(),
            invite: None,
            fresh: true,
            home: join.idle,
            gaze: None,
            gazed: None,
            name: cx.new(|cx| Field::new(door::remembered(), door::LONGEST_NAME, cx)),
            crowd: None,
            trouble: None,
            nameless: false,
            copied: None,
            this: cx.weak_entity(),
            inviting: false,
            reacting: false,
            talked: 0,
            told: Default::default(),
            asked_hands: None,
            asking_hands: None,
            asked_lines: false,
            still: false,
            recent: recent::load(),
            spaces: spaces.unwrap_or_default(),
            spaces_unavailable,
            space: None,
            naming: None,
            form: None,
            there: std::collections::HashMap::new(),
            picker: None,
            using: None,
            audible: false,
            asked: None,
            helps: false,
            promoted: None,
            failed: None,
            weak: false,
            unheard: None,
            warming: None,
            seats: Default::default(),
            shut: false,
            holds: false,
            show: "anyone".into(),
            picking_show: false,
            queue: Vec::new(),
            looked: false,
            met: false,
            chimes: true,
            muted: !join.mic,
            unseen: !join.camera,
            style: Default::default(),
            settings: None,
            part: settings::Part::Calls,
            bar: bar::usual(),
            bare: false,
            carry: None,
            bar_asked: None,
            shifted: None,
            spots: Default::default(),
            keys: Default::default(),
            learning: None,
            draw_keys: false,
            pointed: None,
            dyeing: None,
            chime: None,
            alone: Fade::still(0.),
            around: Fade::still(1.),
            alone_closed: false,
            bars: Fade::still(1.),
            stirred: Instant::now(),
            resting: None,
            listening: Vec::new(),
            videos: Default::default(),
            sweep: None,
            joined: Instant::now(),
            connected: None,
            lasted: None,
            company: Vec::new(),
            showed: Vec::new(),
            stats,
            mic: if join.mic { Device::On } else { Device::Off },
            camera: if join.camera { Device::On } else { Device::Off },
            state,
            tiles: Vec::new(),
            shares: Vec::new(),
            sharing: false,
            paused: false,
            share_heard: false,
            asking_share: false,
            share_loud: false,
            tape: Default::default(),
            cut: None,
            me: Tile {
                name: "you".into(),
                ..Default::default()
            },
            drawn: Vec::new(),
            leaving: Vec::new(),
            chat: Chat::new(cx),
            window: None,
            folds: true,
            unfoldable: false,
            away: false,
            covered: false,
            folded: false,
            bubbles: None,
            bubbles_covered: false,
            opening: None,
            bubbled: Vec::new(),
            bubble_mode: Default::default(),
            bubble_pin: None,
            bubbles_at: None,
            strip: None,
            strip_opening: None,
            strip_closed: false,
            strip_at: None,
            waits: true,
            before: None,
            before_opening: None,
            before_closed: false,
            pressed: None,
            looking: None,
            asking: false,
            over: None,
            focus: cx.focus_handle(),
            held_open: false,
            drawing: draw::Drawing::new(&Default::default()),
            film: true,
            held: None,
            unshown: false,
            front: 0,
            spare: false,
            wide: 0,
            director: director::Director::new(Instant::now()),
            directing: None,
            noting: false,
            notes: None,
            writing: false,
            able: Default::default(),
            scribing: false,
            cutter: Default::default(),
            ear: None,
            words: Default::default(),
            missing: false,
            missed: Default::default(),
            grab: None,
            corner: layout::Corner::BOTTOM_RIGHT,
            room: Default::default(),
            heard: None,
            moved: None,
            launched,
            background: theme.appearance(),
            theme,
            painted: false,
            renders,
        };
        stage.listen(events, cx);
        stage
    }
}

impl Stage {
    /// Follows the call just joined.
    fn listen(&mut self, mut events: call::Events, cx: &mut Context<Self>) {
        // A test has only its own thread, and says itself what happens.
        if cfg!(test) {
            return;
        }
        let mut own_video = self.call.own_video();
        let own = cx.spawn(async move |this, cx| {
            while own_video.changed().await.is_ok() {
                let picture = own_video.borrow_and_update().clone();
                let alive = this.update(cx, |this, cx| {
                    // A picture can trail the camera being stopped.
                    let on = this.camera == Device::On;
                    this.me.frame = picture.filter(|_| on).map(|picture| picture.0);
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        });

        let frame_stats = self.stats.clone();
        let events = cx.spawn(async move |this, cx| {
            while let Some(event) = events.recv().await {
                let (participant, track, screen, name, mut stream) = match event {
                    call::Event::VideoAdded {
                        participant,
                        track,
                        screen,
                        name,
                        stream,
                    } => (participant, track, screen, name, stream),
                    event => {
                        let alive = this.update(cx, |this, cx| {
                            this.apply(event, cx);
                            cx.notify();
                        });
                        if alive.is_err() {
                            return;
                        }
                        continue;
                    }
                };
                let frame_stats = frame_stats.clone();
                let added = this.update(cx, |this, cx| {
                    this.attach_video(&participant, &track, screen, &name, cx);
                    let sid = track.clone();
                    let task = cx.spawn(async move |this, cx| {
                        while let Some(frame) = stream.next().await {
                            let Some(buffer) = call::pixel_buffer(&frame, &frame_stats) else {
                                continue;
                            };
                            if frame_stats.native.load(Relaxed) == 1 {
                                // Read now: pressing enter starts the clock again after this task began.
                                if let Ok(joined) = this.update(cx, |this, _| this.joined) {
                                    call::mark("first video frame", joined);
                                }
                                let format = CVPixelBufferGetPixelFormatType(&buffer).to_be_bytes();
                                eprintln!(
                                    "first frame pixel format: {}",
                                    String::from_utf8_lossy(&format)
                                );
                            }
                            let shown = this.update(cx, |this, cx| {
                                let mut tiles = this.tiles.iter_mut().chain(&mut this.shares);
                                let tile = tiles.find(|t| t.track.as_ref() == Some(&track))?;
                                // A frame can trail the mute; the tile goes blank, not frozen.
                                if !tile.camera_off {
                                    tile.frame = Some(buffer);
                                    cx.notify();
                                }
                                Some(())
                            });
                            if !matches!(shown, Ok(Some(()))) {
                                return;
                            }
                        }
                    });
                    this.videos.insert(sid, task);
                });
                if added.is_err() {
                    return;
                }
            }
        });

        self.listening = vec![own, events];
        self.follow_slow_join(cx);
    }

    /// A replacement stops its old listener even when no more frames will arrive.
    fn attach_video(&mut self, participant: &str, track: &str, screen: bool, capture: &str, cx: &mut Context<Self>) {
        self.videos.remove(track);
        let tile = self.tile(participant);
        if screen {
            let (id, name) = (tile.id.clone(), tile.name.clone());
            if !self.showed.contains(&id) {
                self.showed.push(id.clone());
            }
            if !self.shares.iter().any(|share| share.track.as_deref() == Some(track)) {
                self.screen_back(&id, capture);
                self.shares.push(Tile { id, name, track: Some(track.into()), screen, capture: capture.into(), ..Default::default() });
            }
            self.call.ask();
            self.asked_lines = true;
            self.call.watch_shares(!self.folded && !self.covered);
            self.give_way(cx);
        } else {
            let old = tile.track.replace(track.into());
            // Their last picture stays up until the new one comes.
            tile.view = call::View::Whole;
            if let Some(old) = old {
                self.videos.remove(&old);
            }
            self.watch();
        }
    }

    /// Two who began at once both have their screen up. The lower id stays, for everyone alike, as
    /// on the page.
    fn give_way(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CROSSED).await;
            this.update(cx, |this, cx| {
                let winner = this.shares.iter().find(|share| share.id < this.drawing.us);
                let Some(name) = winner.map(|share| share.name.clone()).filter(|_| this.sharing) else { return };
                this.call.share(false, false);
                this.sharing = false;
                this.fail(format!("{name} is sharing already, so yours didn't start."), cx);
            })
            .ok();
        })
        .detach();
    }

    /// Unsubscribing must cancel the pending read, not wait for a frame that may never come.
    fn remove_video(&mut self, participant: &str, track: &str) {
        self.videos.remove(track);
        if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == participant)
            && tile.track.as_deref() == Some(track)
        {
            tile.track = None;
            tile.frame = None;
        }
        if let Some(i) = self.shares.iter().position(|t| t.track.as_deref() == Some(track)) {
            let mut share = self.shares.remove(i);
            self.screen_gone(&share.id, &share.capture);
            self.turn_page(&Some(share.id.clone()));
            if let Some(motion) = &mut share.motion {
                motion.leave();
            }
            self.leaving.push(share);
        }
    }

    fn remove_participant_video(&mut self, participant: &str) {
        // Normally TrackUnsubscribed arrives first, but do not retain a sink if it doesn't.
        let tracks: Vec<_> = self.tiles.iter().chain(&self.shares)
            .filter(|tile| tile.id == participant)
            .filter_map(|tile| tile.track.clone()).collect();
        for track in tracks {
            self.remove_video(participant, &track);
        }
    }

    /// Says "connecting" once it has taken a while. Most joins are over before it could be read.
    fn follow_slow_join(&mut self, cx: &mut Context<Self>) {
        self.listening.push(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW_JOIN).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
    }

    /// Joins the same call again.
    fn rejoin(&mut self, cx: &mut Context<Self>) {
        self.start(self.join.entry.clone(), cx);
    }

    /// Leaves whatever call there is for a new one, with the microphone and camera as they were.
    /// Without an entry it waits.
    fn start(&mut self, entry: Option<call::Entry>, cx: &mut Context<Self>) {
        // One that didn't work gets another try.
        let again = |device| match device {
            Device::Off => Device::Off,
            _ => Device::On,
        };
        self.mic = again(self.mic);
        self.camera = again(self.camera);
        self.join.mic = self.mic == Device::On;
        self.join.camera = self.camera == Device::On;
        self.state = match entry {
            Some(_) => call::State::Connecting,
            None => call::State::Waiting,
        };
        self.join.entry = entry;
        self.join.idle = self.home;
        self.videos.clear();
        let (call, events) = call::join(self.join.clone());
        self.call = Arc::new(call);
        self.joined = Instant::now();
        self.connected = None;
        self.company.clear();
        self.showed.clear();
        self.tape.done.clear();
        self.tape.exported = None;
        self.listen(events, cx);
        cx.notify();
    }
}

impl Stage {
    fn apply(&mut self, event: call::Event, cx: &mut Context<Self>) {
        let greet = matches!(&event, call::Event::ParticipantJoined { id, .. } if self.newcomer(id));
        match event {
            call::Event::State(state) => {
                eprintln!("state {state:?}");
                match state {
                    call::State::Connected => {
                        self.connected.get_or_insert_with(Instant::now);
                        self.roll(cx);
                        let again = self.state == call::State::Reconnecting;
                        if again {
                            self.catch_up();
                        }
                        self.ask_hands(again, cx);
                        self.sweep = Some(cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(COME_BACK).await;
                            this.update(cx, |this, cx| {
                                let missing = this.tiles.iter().filter(|t| t.missing);
                                let missing: Vec<_> = missing.map(|t| t.id.clone()).collect();
                                missing.iter().for_each(|id| this.depart(id));
                                cx.notify();
                            })
                            .ok();
                        }));
                    }
                    // Blank, not frozen, until pictures come again.
                    call::State::Reconnecting => {
                        let tiles = self.tiles.iter_mut().chain(&mut self.shares);
                        tiles.for_each(|tile| tile.frame = None);
                        self.sweep = None;
                        self.asking_hands = None;
                    }
                    call::State::Ended(_) => {
                        self.lasted = self.connected.map(|at| at.elapsed());
                        self.space_over();
                        self.close(cx);
                        self.over.take().map(|over| over.send(()));
                    }
                    call::State::Connecting if self.state == call::State::Knocking => self.let_in(cx),
                    call::State::Waiting | call::State::Knocking | call::State::Connecting => {}
                }
                self.state = state;
                self.stir(cx);
            }
            call::Event::ParticipantJoined { id, name, host } => {
                self.keep_recent(&name);
                let tile = self.tile(&id);
                tile.missing = false;
                tile.host = host;
                if !name.is_empty() {
                    tile.name = name;
                }
                let came = (tile.id.clone(), tile.name.clone(), tile.tint);
                match self.company.iter_mut().find(|known| known.0 == came.0) {
                    Some(known) => *known = came,
                    None => self.company.push(came),
                }
                self.met = true;
                self.alone_closed = false;
                // A silent guest without a camera track still needs a bubble.
                self.choose_bubbles();
                eprintln!("tiles {}", self.tiles.len());
            }
            call::Event::Cohost { id, on } if id == self.drawing.us => {
                if on && !self.helps {
                    self.promoted = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(10)).await;
                        this.update(cx, |this, cx| {
                            this.promoted = None;
                            cx.notify();
                        })
                        .ok();
                    }));
                }
                self.helps = on;
                if !on {
                    self.promoted = None;
                    self.queue.clear();
                }
                self.stir(cx);
            }
            call::Event::Cohost { id, on } => {
                if let Some(tile) = self.tiles.iter_mut().find(|tile| tile.id == id) {
                    tile.helps = on;
                }
            }
            call::Event::ParticipantLeft { id } => {
                if self.state == call::State::Reconnecting {
                    self.remove_participant_video(&id);
                    // Losing their tracks also marked them muted, which we can't know.
                    let was = self.drawn.iter().find(|t| t.id == id).map(|t| t.mic_off);
                    let tile = self.tile(&id);
                    tile.missing = true;
                    tile.mic_off = was.unwrap_or(tile.mic_off);
                } else {
                    self.depart(&id);
                }
                eprintln!("tiles {}", self.tiles.len());
            }
            // Everyone's things go while we are cut off, and nobody did that.
            call::Event::Muted { .. } if self.state == call::State::Reconnecting => {}
            call::Event::Muted { id, mic, camera } => {
                let tile = self.tile(&id);
                tile.mic_off = mic;
                tile.camera_off = camera;
                if camera {
                    tile.frame = None;
                }
            }
            call::Event::VideoRemoved { participant, track } => {
                self.remove_video(&participant, &track);
            }
            call::Event::Voice { id, step } => {
                if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == id) {
                    tile.voice = step;
                    if step >= TALKING {
                        tile.spoke = Some(Instant::now());
                        self.come_forward(&id);
                        self.watch();
                    }
                }
            }
            call::Event::Devices { mics, cameras, speakers } => {
                self.used(&mics, &speakers);
                if let Some(picker) = &mut self.picker {
                    picker.fill(mics, cameras, speakers);
                }
            }
            // Someone else began while the picker was open.
            call::Event::Sharing(true) if !self.sharing && !self.shares.is_empty() => {
                self.call.share(false, false);
                self.fail(format!("{} is sharing already, so yours didn't start.", self.shares[0].name), cx);
            }
            call::Event::Sharing(sharing) => {
                self.sharing = sharing;
                match sharing {
                    // Something else than before, maybe, and then nothing drawn is in its place.
                    true => {
                        if !self.showed.contains(&String::new()) {
                            self.showed.insert(0, String::new());
                        }
                        self.clear_lines(None, cx)
                    }
                    false => {
                        self.paused = false;
                        self.share_heard = false;
                        self.strip_closed = false;
                        self.wipe(cx);
                    }
                }
            }
            call::Event::Drawn(mark) => self.drawn(mark, cx),
            call::Event::Cut { by, on, cut } => self.cut(Some(by), on, cut, cx),
            call::Event::Paged { on, page } => self.paged(on, page, cx),
            call::Event::Asked(by) => self.asked_for_lines(by, cx),
            call::Event::Us(id) => self.known_as(id),
            call::Event::Shut(shut) => {
                eprintln!("shut {shut}");
                self.shut = shut;
                // The first one comes right after everyone who was here before us.
                self.looked = true;
            }
            call::Event::Held(holds) => {
                self.holds = holds;
                if !holds {
                    self.queue.clear();
                }
            }
            call::Event::Recording(rec) => self.taped(rec, cx),
            call::Event::Recorded { ms, trouble } => self.recorded(ms, trouble, cx),
            call::Event::ShareSound(on) => self.share_heard = on,
            call::Event::Show(who) => self.show = who,
            call::Event::Queue(queue) => {
                let new = queue.iter().any(|(id, _)| !self.queue.iter().any(|(known, _)| known == id));
                self.queue = queue;
                if new {
                    self.greet();
                }
                self.stir(cx);
            }
            call::Event::Failed(what) => self.fail(what, cx),
            call::Event::Crowd { room, crowd } => {
                if self.invite.as_ref().is_some_and(|link| link.room == room) {
                    self.crowd = Some(crowd);
                }
                self.there.insert(room, crowd);
            }
            call::Event::OwnVoice { step } => {
                self.me.voice = step;
                words::us(step >= TALKING);
                if step >= TALKING {
                    self.audible = true;
                    self.me.spoke = Some(Instant::now());
                }
            }
            call::Event::Unheard => {
                // It may be them, out of our own speaker.
                let theirs = |tile: &Tile| tile.voice >= TALKING || tile.spoke.is_some_and(|at| at.elapsed() < Duration::from_secs(1));
                if self.mic == Device::Off && !self.tiles.iter().any(theirs) {
                    note::Note::say(&mut self.unheard, cx);
                    self.stir(cx);
                }
            }
            call::Event::Weak { id: None, weak } => self.weak = weak,
            call::Event::Weak { id: Some(id), weak } => {
                if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == id) {
                    tile.weak = weak;
                }
            }
            call::Event::Away(away) => self.stand_still(&away, cx),
            call::Event::MicUnavailable => self.mic = Device::Unavailable,
            call::Event::CameraUnavailable => {
                self.camera = Device::Unavailable;
                // Others should see it off, not black.
                self.call.set_camera(false);
                self.me.frame = None;
            }
            // It was on when it went away.
            call::Event::CameraFound if self.camera == Device::Unavailable => {
                self.camera = Device::On;
                self.call.set_camera(true);
            }
            call::Event::CameraFound => {}
            call::Event::Locked { id, lock } => {
                if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == id) {
                    tile.lock = lock;
                }
            }
            call::Event::FileOffered { by, offer } => {
                let own = by == self.drawing.us;
                let tile = self.tiles.iter().find(|tile| tile.id == by);
                let name = if own { "you".into() } else { tile.map_or("someone".into(), |tile| SharedString::from(tile.name.clone())) };
                self.chat.offer(by, own, name, tile.map_or(0, |tile| tile.tint), offer, cx);
                if !own {
                    self.news(cx);
                }
                self.stir(cx);
            }
            call::Event::FileReceived { by, id, request_id: _, data } => self.chat.received(&by, &id, data),
            call::Event::FileTransferFailed { by, id, request_id: _, message } => self.chat.transfer_failed(by.as_deref(), &id, message),
            call::Event::FileExpired { by, id } => self.chat.expire(&by, &id),
            call::Event::Said { id, text } => {
                let from = id.map(|id| {
                    let tile = self.tiles.iter().find(|tile| tile.id == id);
                    let name = tile.map_or("someone".into(), |tile| SharedString::from(tile.name.clone()));
                    (id, name, tile.map_or(0, |tile| tile.tint))
                });
                if let Some((folder, at, _)) = self.taping_into() {
                    folder.message(from.as_ref().map(|(_, name, _)| name.as_ref()), &text, at);
                }
                let theirs = from.is_some();
                self.chat.add(from, text, false, &self.theme, cx);
                if theirs {
                    self.news(cx);
                }
                self.stir(cx);
            }
            call::Event::Unsaid(text) => self.chat.add(None, text, true, &self.theme, cx),
            call::Event::Told { id, phrase } => self.told(&id, phrase, Instant::now()),
            call::Event::Signed { id, sign } => {
                self.signed(id, sign, Instant::now());
                if sign == call::Sign::Down {
                    self.watch();
                }
            }
            call::Event::VideoAdded { .. } => unreachable!("handled by the event loop"),
        }
        if self.shares.first().is_none_or(|share| share.frame.is_none()) {
            self.lift();
        }
        self.refold(cx);
        self.scribe();
        if greet {
            self.greet();
        }
        self.time_held(cx);
    }

    /// Something new in the chat.
    fn news(&mut self, cx: &mut Context<Self>) {
        if self.chat.unread > 0 {
            note::Note::say(&mut self.chat.fresh, cx);
        }
        // Once for all of them.
        if self.chat.unread == 1 {
            self.nudge();
        }
    }

    /// Ends the call as it began: we go back to where we were before it, and the others fade.
    fn close(&mut self, cx: &mut Context<Self>) {
        let home = self.mirror();
        let mut going = std::mem::take(&mut self.leaving);
        going.extend(self.shares.drain(..).chain(self.drawn.drain(..)).filter_map(|mut tile| {
            tile.motion.as_mut()?.leave();
            Some(tile)
        }));
        let mut me = self.me.clone();
        if let Some(motion) = &mut me.motion {
            motion.leave_to(home);
            going.push(me);
        }
        self.clear(cx);
        self.leaving = going;
    }

    /// Where our picture is before a call, seen from the stage of one.
    fn mirror(&self) -> Bounds<Pixels> {
        let (stage, bar) = (self.room.0, px(self.theme.bar));
        let mut mirror = layout::mirror(size(stage.width, stage.height + bar));
        if self.theme.bar_at == Edge::Top {
            mirror.origin.y -= bar;
        }
        mirror
    }

    /// Forgets everyone in the call.
    fn clear(&mut self, cx: &mut Context<Self>) {
        self.videos.clear();
        self.sweep = None;
        self.picker = None;
        self.audible = false;
        self.inviting = false;
        self.reacting = false;
        self.talked = 0;
        self.told.clear();
        self.asking_hands = None;
        self.me.hand = None;
        self.me.react = None;
        self.asked = None;
        self.helps = false;
        self.promoted = None;
        self.failed = None;
        self.weak = false;
        self.unheard = None;
        self.shut = false;
        self.holds = false;
        self.show = "anyone".into();
        self.picking_show = false;
        self.queue.clear();
        self.looked = false;
        self.met = false;
        self.alone = Fade::still(0.);
        self.alone_closed = false;
        self.chat.shut();
        self.tiles.clear();
        self.bubbled.clear();
        self.bubble_pin = None;
        self.unfoldable = false;
        self.shares.clear();
        self.sharing = false;
        self.paused = false;
        self.share_heard = false;
        self.strip_closed = false;
        self.asking_share = false;
        self.tape.over();
        self.drawn.clear();
        self.leaving.clear();
        self.grab = None;
        self.held = None;
        self.unshown = false;
        self.director = director::Director::new(Instant::now());
        self.directing = None;
        self.notes.take().into_iter().for_each(notes::Notes::save);
        self.words = Default::default();
        self.missing = false;
        self.drawing.clear();
        self.wipe(cx);
        self.hush();
        self.me.frame = None;
        self.me.voice = 0;
        self.me.motion = None;
        self.me.small = false;
        (self.me.away, self.me.gone) = (None, None);
        self.me.eyes = None;
        self.heard = None;
    }

    /// How many of the others have a tile.
    fn shown(&self) -> usize {
        let room = match self.shares.is_empty() {
            true => layout::SHOWN,
            false => layout::beside(self.room.0, self.room.1) - 1,
        };
        self.tiles.len().min(room)
    }

    /// Has the server send only the video there is room for.
    fn watch(&mut self) {
        self.choose_bubbles();
        let shown = self.shown();
        let shot = self.shot();
        for (i, tile) in self.tiles.iter_mut().enumerate() {
            let soon = tile.spoke.is_some_and(|spoke| spoke.elapsed() < film::SOON);
            let view = match self.folded {
                true if !self.bubbles_covered && self.bubbled.contains(&tile.id) => call::View::Small,
                // The server then sends no video, so none is decrypted or decoded.
                false if self.covered => call::View::Off,
                false if i < shown && i >= self.wide && shot.as_ref().is_some_and(|shot| !soon && !shot.contains(&tile.id)) => call::View::Small,
                false if i < shown => call::View::Whole,
                _ => call::View::Off,
            };
            if tile.track.is_some() && tile.view != view {
                tile.view = view;
                self.call.watch(tile.id.clone(), view);
            }
        }
    }

    /// Gives someone who talks a tile, in place of whoever was quiet the longest. Nobody else
    /// moves. The site does the same, web/src/lib/layout.ts.
    fn come_forward(&mut self, id: &str) {
        let shown = self.shown();
        let Some(at) = self.tiles.iter().position(|tile| tile.id == id).filter(|at| *at >= shown) else {
            return;
        };
        let shot = self.shot().unwrap_or_default();
        let others = (0..shown).rev().filter(|i| !shot.contains(&self.tiles[*i].id) && self.tiles[*i].hand.is_none());
        if let Some(quiet) = others.min_by_key(|i| self.tiles[*i].spoke) {
            self.tiles.swap(at, quiet);
        }
    }

    /// Gives those without a tile theirs, in turn.
    fn take_turns(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown();
        self.tiles.rotate_left(shown);
        cx.notify();
    }

    /// Takes someone out of the call.
    fn depart(&mut self, id: &str) {
        self.remove_participant_video(id);
        self.asked.take_if(|(asked, _)| asked == id);
        self.held.take_if(|held| held == id);
        self.tiles.retain(|t| t.id != id);
        // Its button goes with the last of them.
        self.missing &= !self.tiles.is_empty();
        self.chat.sender_left(id);
        self.drawing.forget(id);
        self.told.remove(id);
        // Their tracks were removed just before this, so the current tile is already
        // blank and muted. They fade out as they last looked.
        if let Some(index) = self.drawn.iter().position(|t| t.id == id) {
            let mut tile = self.drawn.remove(index);
            if let Some(motion) = &mut tile.motion {
                motion.leave();
            }
            self.leaving.push(tile);
        }
        self.watch();
    }

    /// Moves every tile toward its place in `stage`. Returns whether any are still moving.
    fn arrange(&mut self, stage: Size<Pixels>, reduce_motion: bool) -> bool {
        let room = (stage, px(self.theme.gap));
        // Tiles stay glued to the window while it is resized.
        let jump = reduce_motion || room != self.room && !self.chat.turned();
        self.room = room;
        let shot = self.shot();
        shot.iter().flatten().for_each(|id| self.come_forward(id));
        let shown = self.shown();
        if self.tiles.iter().take_while(|tile| tile.motion.is_some()).count() != shown {
            self.tiles[shown..].iter_mut().for_each(|tile| tile.motion = None);
            self.watch();
        }
        if !self.pair() {
            self.grab = None;
        }
        if let Some(shot) = shot {
            self.place(&shot, shown);
            self.watch_talker(shown);
            return self.advance(jump);
        }
        self.tiles.iter_mut().chain([&mut self.me]).for_each(|tile| tile.small = false);
        let held = self.grab.is_some();
        let slots = match self.shares.first_mut() {
            Some(share) => {
                let (slot, slots) = layout::with_share(shown + 1, room.0, room.1);
                share.motion.get_or_insert_with(|| Motion::enter(slot)).go(slot);
                slots
            }
            None => layout::people(shown, self.corner, room.0, room.1),
        };
        for (tile, slot) in self.tiles[..shown].iter_mut().chain([&mut self.me]).zip(slots) {
            let motion = tile.motion.get_or_insert_with(|| Motion::enter(slot));
            // Only our own can be held.
            if !(held && tile.id.is_empty()) {
                motion.go(slot);
            }
        }
        self.watch_talker(shown);
        self.advance(jump)
    }

    /// Turns everyone's eyes to whoever talks. Theirs go straight ahead.
    fn watch_talker(&mut self, shown: usize) {
        let everyone = || self.tiles[..shown].iter().chain([&self.me]);
        let talks = |tile: &&Tile| tile.voice >= TALKING;
        if !everyone().filter(talks).any(|tile| self.heard.as_ref() == Some(&tile.id)) {
            self.heard = everyone().find(talks).map(|tile| tile.id.clone()).or(self.heard.take());
        }
        let middle = |tile: &Tile| tile.motion.map(|motion| motion.goal().center());
        let talker = everyone().find(|tile| self.heard.as_ref() == Some(&tile.id)).and_then(middle);
        for tile in self.tiles[..shown].iter_mut().chain([&mut self.me]) {
            let away = talker.zip(middle(tile)).map_or(Point::default(), |(talker, own)| talker - own);
            let toward = Bounds::new(ended::toward(away).map(|way| px(way * 100.)), Size::default());
            tile.eyes.get_or_insert_with(|| Motion::at(toward)).go(toward);
        }
    }

    /// The pictures of those stand still now. One that does for long makes way for a block.
    fn stand_still(&mut self, away: &[String], cx: &mut Context<Self>) {
        let (now, fade) = (Instant::now(), if self.still { Duration::ZERO } else { FADE_BLOCK });
        let mut news = false;
        for tile in self.tiles.iter_mut().chain([&mut self.me]) {
            if away.contains(&tile.id) == tile.away.is_some() {
                continue;
            }
            // Our own goes on moving.
            news |= tile.away.is_none() && !tile.id.is_empty();
            tile.away = tile.away.is_none().then_some(now);
            if let Some(gone) = &mut tile.gone {
                gone.go(0., fade, now);
            }
        }
        if !news {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STANDS).await;
            this.update(cx, |this, cx| {
                for tile in this.tiles.iter_mut().filter(|tile| tile.away == Some(now)) {
                    tile.gone.get_or_insert(Fade::still(0.)).go(1., fade, Instant::now());
                }
                cx.notify();
            })
            .ok();
            // The small windows draw only when asked.
            cx.background_executor().timer(fade).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// Moves every tile on by the time since the last frame. Returns whether any are still moving.
    fn advance(&mut self, jump: bool) -> bool {
        // Time spent at rest doesn't count, or the first step would skip the whole move.
        let dt = self.moved.map_or(0., |at| at.elapsed().as_secs_f32());
        let mut moving = false;
        let tiles = self.tiles.iter_mut().chain(&mut self.shares);
        let tiles = tiles.chain(&mut self.leaving).chain([&mut self.me]);
        for motion in tiles.flat_map(|tile| tile.motion.iter_mut().chain(&mut tile.eyes)) {
            if jump {
                motion.jump();
            }
            motion.step(dt);
            moving |= !motion.settled();
        }
        let now = Instant::now();
        moving |= self.tiles.iter().any(|tile| tile.gone.is_some_and(|gone| !gone.settled(now)));
        self.leaving
            .retain(|tile| tile.motion.is_some_and(|motion| !motion.settled()));
        self.drawn = self.tiles.clone();
        self.moved = moving.then(Instant::now);
        moving
    }

    /// Whether the bars have something to say: talking with space held, an open list, waiting for
    /// people, our hand up, a message, or a word about the connection. Being muted or sharing too, which we'd forget.
    fn busy(&self) -> bool {
        self.alone()
            || self.mic == Device::Off
            || self.sharing
            || self.chat.unread > 0
            || self.held_open
            || self.picker.is_some()
            || !self.queue.is_empty()
            || self.inviting
            || self.asking_share
            || self.taping()
            || self.reacting
            || self.me.hand.is_some()
            || self.asked.is_some()
            || self.promoted.is_some()
            || self.failed.is_some()
            || self.drawing.open
            || self.carrying()
            || self.bar_asked.is_some()
            || self.state != call::State::Connected
    }

    /// Says in the header what went wrong, long enough to be read.
    fn fail(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        let gone = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FAILED_FOR).await;
            this.update(cx, |this, cx| {
                this.failed = None;
                cx.notify();
            })
            .ok();
        });
        self.failed = Some((what.into(), gone));
        self.stir(cx);
    }

    /// Brings the bars back, until the mouse rests again.
    fn stir(&mut self, cx: &mut Context<Self>) {
        self.stirred = Instant::now();
        if self.resting.is_some() {
            return;
        }
        self.bars.go(1., FADE_IN, self.stirred);
        self.resting = Some(cx.spawn(async move |this, cx| {
            let mut left = REST;
            while !left.is_zero() {
                cx.background_executor().timer(left).await;
                let next = this.update(cx, |this, cx| {
                    if this.busy() {
                        return REST;
                    }
                    let left = REST.saturating_sub(this.stirred.elapsed());
                    if left.is_zero() {
                        this.bars.go(this.theme.rest, FADE_OUT, Instant::now());
                        this.resting = None;
                        cx.notify();
                    }
                    left
                });
                let Ok(next) = next else { return };
                left = next;
            }
        }));
        cx.notify();
    }

    /// In a call or getting ready for one.
    fn live(&self) -> bool {
        !self.home && !matches!(self.state, call::State::Ended(_))
    }

    fn in_call(&self) -> bool {
        self.live() && !matches!(self.state, call::State::Waiting | call::State::Knocking)
    }

    /// The window is to be closed. In a call that would end it, so we ask first, and stay open.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.in_call() {
            return true;
        }
        if !std::mem::replace(&mut self.asking, true) {
            let answers = [gpui::PromptButton::new("Leave"), gpui::PromptButton::cancel("Stay")];
            let answer = window.prompt(gpui::PromptLevel::Info, "Leave this call?", None, &answers, cx);
            cx.spawn(async move |this, cx| {
                let leave = answer.await == Ok(0);
                this.update(cx, |this, _| {
                    this.asking = false;
                    if leave && this.in_call() {
                        this.call.leave();
                    }
                })
                .ok();
            })
            .detach();
        }
        false
    }

    /// Just the two of us, so that we sit in a corner of their picture.
    fn pair(&self) -> bool {
        self.tiles.len() == 1 && self.shares.is_empty()
    }

    /// In a call we started.
    fn hosting(&self) -> bool {
        self.in_call() && self.invite.as_ref().is_some_and(|link| link.secret.is_some())
    }

    /// We let people in, as the host or a co-host.
    fn leads(&self) -> bool {
        self.hosting() || self.helps
    }

    fn copy_icon(&self, color: Rgba) -> Svg {
        icon(if self.copied.is_some() { icon::CHECK } else { icon::COPY }, self.theme.icon(), color)
    }

    fn copy_invite(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self.invite.as_ref().map(Link::web) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(invite));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn follow_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        // What had the keys can go away with the call, like the chat's field.
        cx.on_focus_lost(window, |stage, window, cx| {
            if !stage.folded {
                window.focus(&stage.focus.clone(), cx);
            }
        })
        .detach();
        // The key can come up while another window has the keyboard.
        cx.observe_window_activation(window, |stage, window, cx| {
            if !window.is_window_active() {
                stage.hush();
                cx.notify();
            } else if stage.mic == Device::Unavailable && stage.state == call::State::Waiting && !stage.home && call::mic_allowed() {
                // They turned it on in System Settings.
                stage.start(None, cx);
            }
            stage.look();
            stage.follow_focus(window, cx);
        })
        .detach();
        let stage = cx.weak_entity();
        window
            .observe_window_visibility(move |visibility, _, cx| {
                stage
                    .update(cx, |stage, _| {
                        stage.covered = !visibility.is_visible();
                        stage.watch();
                        stage.call.watch_shares(!stage.folded && !stage.covered);
                    })
                    .ok();
            })
            .detach();
        cx.spawn_in(window, async move |stage, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let looked = stage.update_in(cx, |stage, window, _| {
                    match window.is_window_active() {
                        true => stage.look(),
                        false => stage.look_for_company(),
                    }
                });
                if looked.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Push to talk: holding space while muted.
    fn speak(&mut self) {
        if self.in_call() && self.mic == Device::Off {
            self.toggle_mic();
            self.held_open = true;
        }
    }

    fn hush(&mut self) {
        if std::mem::take(&mut self.held_open) && self.mic == Device::On {
            self.toggle_mic();
        }
    }

    fn toggle_mic(&mut self) {
        self.held_open = false;
        self.mic = match self.mic {
            Device::On => Device::Off,
            Device::Off => Device::On,
            Device::Unavailable => return,
        };
        self.unheard = None;
        self.call.set_mic(self.mic == Device::On);
        self.scribe();
    }

    fn toggle_camera(&mut self) {
        self.camera = match self.camera {
            Device::On => Device::Off,
            // It may be back, or allowed by now.
            Device::Off | Device::Unavailable => Device::On,
        };
        self.call.set_camera(self.camera == Device::On);
        self.me.frame = None;
    }

    /// The tile for this participant, added if new.
    fn tile(&mut self, id: &str) -> &mut Tile {
        let index = match self.tiles.iter().position(|t| t.id == id) {
            Some(index) => index,
            None => {
                // Ours is 0. The lowest slot nobody here holds, so a newcomer never shares a color
                // until there are more people than tints.
                let tint = (1..)
                    .find(|i| !self.tiles.iter().any(|t| t.tint == *i))
                    .unwrap();
                self.tiles.push(Tile {
                    id: id.into(),
                    name: id.into(),
                    tint,
                    ..Default::default()
                });
                self.tiles.len() - 1
            }
        };
        &mut self.tiles[index]
    }
}

/// A click here leaves the keyboard where it was, in a message or a name.
fn stay(_: &MouseDownEvent, window: &mut Window, _: &mut App) {
    window.prevent_default();
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.still = cx.reduce_motion();
        self.renders.fetch_add(1, Relaxed);
        if self.folded {
            // Nobody sees it.
            return div();
        }
        if !self.painted {
            self.painted = true;
            call::mark("first render", self.launched);
        }
        if self.theme.appearance() != self.background {
            self.background = self.theme.appearance();
            window.set_background_appearance(self.background);
        }
        // Its button is gone or takes no click, as when someone else shares, and so is the panel.
        self.asking_share &= self.can_share();
        let now = Instant::now();
        match self.live() && self.camera == Device::On && self.me.frame.is_none() {
            true if self.warming.is_none() => {
                self.warming = Some(now);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SLOW_CAMERA).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                })
                .detach();
            }
            true => {}
            false => self.warming = None,
        }
        let bars = self.bars.at(now);
        if !self.bars.settled(now) {
            window.request_animation_frame();
        }
        let theme = &self.theme;
        // What went wrong needs the room more than who is here does.
        let wordy = self.failed.is_some() && !self.sharing;
        let header = div()
            .h(px(theme.header))
            .on_mouse_down(MouseButton::Left, stay)
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme.quiet)
            .relative()
            // As wide as what is across from it, which keeps the rest in the middle.
            .child(div().flex_1().min_w_0().child(div().pl(px(if self.tape.rec.is_some() { 160. } else { 80. })).children(self.aside_word(cx))))
            .when(!wordy, |header| header.child(self.heading(window)))
            .when(self.sharing, |header| header.child(self.pause_button(cx).ml(px(8.))).child(self.sound_button(cx)).child(self.change_button(cx)))
            .when(!wordy, |header| header.child(div().flex_1()))
            .children(self.ways_out(cx));
        let dot = self.record_dot(window, cx);
        let root = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background())
            .font_family(theme.font.clone())
            .font_weight(FontWeight(theme.weight))
            .text_color(theme.ink)
            .text_size(px(theme.text))
            .on_mouse_move(cx.listener(|this, _, _, cx| {
                this.stir(cx);
                if this.home {
                    cx.notify();
                }
            }))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && (this.drop_words(cx) || this.put_away(cx) || this.put_down(cx) || this.close_chat(window, cx)) {
                    return cx.stop_propagation();
                }
                if this.focus.is_focused(window) && !event.is_held && this.draw_key(&event.keystroke, cx) {
                    return cx.stop_propagation();
                }
                let space = event.keystroke.key == "space" && !event.keystroke.modifiers.modified();
                if !space || !this.in_call() || !this.held_open && this.chat.writing(window, cx) {
                    return;
                }
                // Or the chat's field takes it as a letter.
                cx.stop_propagation();
                if !event.is_held {
                    this.speak();
                    this.stir(cx);
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    this.hush();
                    cx.notify();
                }
            }))
            // macOS keeps the release of space to itself while cmd is held.
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                if event.modifiers.platform {
                    this.hush();
                    cx.notify();
                }
            }))
            .child(header.opacity(bars))
            .children(dot);
        if let call::State::Ended(reason) = &self.state {
            let reason = reason.clone();
            if self.advance(cx.reduce_motion()) {
                window.request_animation_frame();
            }
            let ended = self.grown(ended::fit(window.viewport_size(), 0).words, |this| this.ended(&reason, window, cx).into_any_element());
            return root.child(ended);
        }
        if matches!(self.state, call::State::Waiting | call::State::Knocking) {
            if self.home && self.follow(window.mouse_position(), cx.reduce_motion()) {
                window.request_animation_frame();
            }
            if !self.home && self.me.motion.is_some() {
                let mirror = layout::mirror(size(window.viewport_size().width, window.viewport_size().height - px(self.theme.header)));
                self.me.motion.iter_mut().for_each(|motion| motion.go(mirror));
                match self.advance(cx.reduce_motion()) {
                    true => window.request_animation_frame(),
                    false => self.me.motion = None,
                }
            }
            if !self.around.settled(now) {
                window.request_animation_frame();
            }
            return match (self.home, self.space) {
                (true, Some(i)) => root.child(self.space_page(i, window, cx)),
                (true, None) => root.child(self.grown(ended::fit(window.viewport_size(), self.spaces.len()).words, |this| this.home(window, cx))),
                (false, _) => {
                    let seen = window.viewport_size();
                    let by = layout::grown(size(seen.width, seen.height - px(self.theme.header)));
                    root.child(self.grown(by, |this| this.door(window, cx).into_any_element()))
                }
            };
        }
        let viewport = window.viewport_size();
        let question = self.question_height(cx.reduce_motion(), window);
        let edges = px(self.theme.header + self.theme.bar) + question;
        let room = size(viewport.width - self.chat.takes(viewport.width), viewport.height - edges);
        if !self.chat.settled(now) {
            window.request_animation_frame();
        }
        if self.arrange(room, cx.reduce_motion()) {
            window.request_animation_frame();
        }
        match self.alone() {
            true => self.alone.go(1., FADE_OUT, now),
            false => self.alone.go(0., FADE_IN, now),
        }
        if !self.alone.settled(now) {
            window.request_animation_frame();
        }
        let alone = self.alone.at(now);
        let theme = &self.theme;
        // Newcomers start underneath, uncovered as the others make room; leavers are closed over.
        let mut tiles: Vec<_> = self.leaving.iter().chain(&self.shares).chain(&self.tiles).filter(|tile| tile.motion.is_some()).collect();
        tiles.sort_by_key(|tile| (tile.small, tile.motion.is_some_and(|motion| motion.opacity() == 1.)));
        // Over the others: with one of them we sit in their corner.
        tiles.push(&self.me);
        let pair = self.pair();
        let filming = self.filming();
        let stage = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .children(tiles.into_iter().filter_map(|tile| {
                let cell = self.moving(tile)?.when(filming, |cell| self.film_cell(cell, tile, cx));
                Some(match pair && tile.id.is_empty() {
                    true => cell
                        .cursor(match self.grab {
                            Some(_) => CursorStyle::ClosedHand,
                            None => CursorStyle::OpenHand,
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _, cx| this.grab(event.position, cx)),
                        ),
                    false if self.hosting() && !tile.id.is_empty() && !tile.screen => {
                        let id = tile.id.clone();
                        cell.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                this.asked = Some((id.clone(), event.position));
                                cx.notify();
                            }),
                        )
                    }
                    false if tile.screen && tile.motion.is_some_and(|motion| motion.opacity() == 1.) => {
                        let picture = self.picture(tile);
                        cell.children(picture.map(|picture| {
                            div()
                                .debug_selector(|| "picture".into())
                                .absolute()
                                .left(picture.origin.x)
                                .top(picture.origin.y)
                                .w(picture.size.width)
                                .h(picture.size.height)
                                .child(self.sheet(&tile.id, cx).size_full())
                                .children(self.words(&tile.id, picture.size, window, cx))
                                .child(
                                    self.tag()
                                        .left(px(8.))
                                        .bottom(px(8.))
                                        .max_w(picture.size.width - px(16.))
                                        .bg(self.theme.label)
                                        .child(icon(icon::SHARE, self.theme.name + 2., self.theme.leave))
                                        .child(div().min_w_0().truncate().child(tile.name.clone())),
                                )
                        }))
                    }
                    false => cell,
                })
            }))
            .when(alone > 0., |stage| stage.child(self.company(alone, cx)))
            .children(self.removal(window, cx))
            .children(self.captions(now, window))
            .children(self.column(now, window, cx))
            .when(pair, |stage| stage.child(self.follow_mouse(cx)));
        let apart = px(if self.cramped(window) { 2. } else { 6. });
        let part = |i| self.bar_part_at(0, i).gap(apart);
        let drawing = self.shares.first().filter(|_| self.drawing.open);
        let [left, middle, right] = match drawing {
            Some(_) => self.put_by(window, cx),
            None => self.laid_out(window, cx),
        };
        let clear = drawing.is_none().then(|| self.wiper(self.cramped(window), cx)).flatten();
        // The two ends stay where they are whatever the middle holds.
        let bar = div()
            .opacity(bars)
            .h(px(theme.bar))
            .on_mouse_down(MouseButton::Left, stay)
            .on_mouse_down(MouseButton::Right, cx.listener(|this, event: &MouseDownEvent, _, cx| {
                let on = this.spots[0].borrow().items.iter().find(|(_, at)| at.contains(&event.position)).map(|(item, _)| *item);
                this.bar_asked = Some((event.position, on));
                this.stir(cx);
                cx.notify();
            }))
            .flex()
            .items_center()
            .gap(apart)
            .px(px(8.))
            .child(part(0).flex_1().children(left).children(self.hint(window).filter(|_| drawing.is_none())))
            .child(match drawing {
                Some(share) => self.tools(&share.id, window, cx),
                None => part(1).children(middle),
            })
            .child(part(2).flex_1().justify_end().children(clear).children(right))
            .children(self.bar_menu(window, cx));
        let bar = self.takes(bar, 0, window, cx);
        let question = self.question_line(question, window, cx);
        match theme.bar_at {
            Edge::Top => root.child(bar).children(question).child(stage),
            Edge::Bottom => root.child(stage).children(question).child(bar),
        }
    }
}

impl Stage {
    /// Something in the bar. None if there is no use for it now.
    fn in_bar(&self, item: bar::Item, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        use bar::Item;
        Some(match item {
            Item::Mic => self.mic_switch(window, cx),
            Item::Camera => self.camera_switch(window, cx),
            // Of no use while someone else does: there is room for one.
            // Unless ours is up too, which only this button stops.
            Item::Share if self.can_draw() && !self.sharing => self.draw_button(window, cx).into_any_element(),
            Item::Share => self.share_button(Some(window), cx).into_any_element(),
            Item::Record => self.record_button(window, cx)?.into_any_element(),
            Item::Hand => self.hand_button(window, cx).into_any_element(),
            Item::Everyone => self.everyone_button(window, cx)?.into_any_element(),
            Item::Missed => self.missed_button(window, cx)?.into_any_element(),
            Item::Chat => self.chat_button(window, cx).into_any_element(),
            Item::Invite => self.invite_button(window, cx)?.into_any_element(),
            Item::Leave => self
                .button("leave", icon::LEAVE, "leave", Look::Leave)
                .on_click(cx.listener(|this, _, _, _| this.call.leave()))
                .into_any_element(),
        })
    }

    fn laid_out(&self, window: &Window, cx: &mut Context<Self>) -> [Vec<AnyElement>; 3] {
        self.spots[0].borrow_mut().items.clear();
        [0, 1, 2].map(|part| {
            let on = self.bar[bar::SHELF].iter().filter(|item| self.on(**item) && bar::home(**item) == part);
            self.bar[part].iter().chain(on).filter_map(|&item| Some(self.slot(item, 0, self.in_bar(item, window, cx)?, cx))).collect()
        })
    }

    /// Something that was put away is in the bar while it is on, or it couldn't be stopped, and
    /// while someone waits for an answer there.
    fn on(&self, item: bar::Item) -> bool {
        match item {
            bar::Item::Share => self.sharing || self.asking_share,
            bar::Item::Record => self.tape.rec.as_ref().is_some_and(|rec| self.ours(rec)),
            bar::Item::Hand => self.me.hand.is_some(),
            bar::Item::Chat => self.chat.unread > 0,
            bar::Item::Invite => !self.queue.is_empty(),
            _ => false,
        }
    }

    /// While the tools have the middle: only what can't wait, at the ends.
    fn put_by(&self, window: &Window, cx: &mut Context<Self>) -> [Vec<AnyElement>; 3] {
        use bar::Item::{Chat, Leave, Mic};
        let [left, middle, right] = [0, 1, 2].map(|part| {
            self.bar[part].iter().filter(|item| [Mic, Chat, Leave].contains(item)).filter_map(|&item| self.in_bar(item, window, cx)).collect::<Vec<_>>()
        });
        [left.into_iter().chain(middle).collect(), Vec::new(), right]
    }

    /// Someone's tile where it is now. None until it has a place.
    fn moving(&self, tile: &Tile) -> Option<Div> {
        let motion = tile.motion?;
        let cell = self.draw(tile, motion.bounds(), tile.id.is_empty());
        Some(match motion.opacity() {
            1. => cell,
            // GPUI draws video at full strength whatever the opacity, so it is covered.
            opacity if tile.frame.is_some() => cell.child(
                div().absolute().inset_0().bg(Rgba { a: 1. - opacity, ..self.theme.base }),
            ),
            opacity => cell.opacity(opacity),
        })
    }

    /// The room under a shared screen, once there are words to put there.
    fn under(&self) -> Pixels {
        if self.words.any() || self.scribing { layout::UNDER } else { px(0.) }
    }

    /// Where the picture of a shared screen is in its tile, without the bars beside it.
    fn picture(&self, tile: &Tile) -> Option<Bounds<Pixels>> {
        let room = tile.motion?.bounds().size;
        Some(inside(tile.frame.as_ref()?, size(room.width, room.height - self.under())))
    }

    /// What someone's name is written on.
    fn tag(&self) -> Div {
        div()
            .absolute()
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(7.))
            .pt(px(2.))
            .pb(px(3.))
            .rounded(px(CORNER))
            .text_size(px(self.theme.name))
    }

    /// How far a name moves over to make room for our own picture in the same corner.
    fn aside(&self) -> Pixels {
        let Some(motion) = self.me.motion.filter(|_| self.pair() && !self.folded) else {
            return px(0.);
        };
        let slot = layout::Corner::BOTTOM_LEFT.slot(self.room.0);
        let off = (motion.bounds().origin - slot.origin).magnitude() as f32;
        slot.right() * (1. - off / f32::from(slot.size.width * 1.5)).max(0.)
    }

    /// Where someone's picture is in a tile of this size, which a name and words keep to.
    fn seen(&self, tile: &Tile, room: Size<Pixels>) -> Bounds<Pixels> {
        match &tile.frame {
            Some(frame) if matches!(fit(frame, room, self.footed()), ObjectFit::Contain) => {
                let seen = inside(frame, room);
                match seen.size.width < layout::NARROWEST {
                    // Too narrow to read a name in.
                    true => Bounds::new(point(px(0.), seen.top()), size(room.width, seen.size.height)),
                    false => seen,
                }
            }
            _ => Bounds::new(point(px(0.), px(0.)), room),
        }
    }

    /// With several people or a shared screen, everyone's name is on a foot under their picture.
    fn footed(&self) -> bool {
        !self.folded && (self.tiles.len() > 1 || !self.shares.is_empty())
    }

    /// Someone's picture and name, at `bounds`.
    fn draw(&self, tile: &Tile, bounds: Bounds<Pixels>, mine: bool) -> Div {
        let theme = &self.theme;
        let mic_off = if mine { self.mic != Device::On } else { tile.mic_off };
        let cell = div()
            .absolute()
            .left(bounds.origin.x)
            .top(bounds.origin.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .overflow_hidden();
        if tile.screen {
            // Always all of it.
            return cell.children(tile.frame.clone().map(|frame| {
                surface(frame).object_fit(ObjectFit::Contain).w_full().h(bounds.size.height - self.under())
            }));
        }
        let gone = tile.gone.filter(|_| tile.frame.is_some()).map_or(0., |gone| gone.at(Instant::now()));
        if gone > 0. {
            let inside = Bounds::new(Point::default(), bounds.size);
            let picture = Tile { gone: None, ..tile.clone() };
            let block = Tile { frame: None, camera_off: true, ..picture.clone() };
            // GPUI draws video at full strength whatever the opacity, so it is covered.
            return cell.when(gone < 1., |cell| cell.child(self.draw(&picture, inside, mine))).child(self.draw(&block, inside, mine).opacity(gone));
        }
        let camera_off = if mine { self.camera != Device::On } else { tile.camera_off };
        // Without a picture there is a block, with the name in large letters under it.
        let large = camera_off && tile.frame.is_none() && tile.lock.is_none();
        let filmed = self.filming() && !self.folded;
        // In a film we are a small picture in the corner, as in a call of two.
        let corner = mine && filmed && self.shares.is_empty();
        let footed = self.footed() && !large && !corner;
        let foot = if footed { layout::foot(bounds.size) } else { px(0.) };
        let cell = cell
            .bg(theme.tints[tile.tint % theme.tints.len()])
            // The gap other tiles have between them, where we sit on top of one.
            .when(mine && self.pair() || corner, |cell| cell.border(px(theme.gap)).border_color(theme.base));
        // The level takes a moment to settle, but a mute is at once.
        let voice = if mic_off { 0 } else { tile.voice };
        let loudness = voice as f32 / call::VOICE_STEPS as f32;
        // Beside the large one a picture can be too low for more than a block and a name.
        let low = self.footed() && bounds.size.height < layout::LOW;
        let letters = match large {
            _ if corner => theme.small(),
            true if low => theme.text,
            true => (f32::from(bounds.size.height) / 9.).clamp(theme.name, 48.),
            false if footed && foot < layout::FOOT => theme.text,
            false => theme.name,
        };
        let rest = if large && letters > theme.name { theme.light } else { theme.weight };
        let weight = rest + (theme.loud - rest) * loudness;
        let sign = self.sign(tile, letters, theme.dark);
        let says = footed && self.said(tile, letters, bounds.size.width, theme.ink).is_some();
        // Whoever wants to talk looks like whoever does, and so does whoever is being read.
        let talking = voice >= TALKING || sign.is_some() || says;
        let color = theme.person(tile.tint);
        let ink = match (talking, large) {
            (true, true) => color,
            (true, false) => theme.dark,
            // They tried to talk and someone went over them.
            (false, false) if footed && filmed && self.director.raised(&tile.id) => color,
            (false, _) => theme.ink,
        };
        let paused = || div().flex_none().text_size(px(theme.name)).font_weight(FontWeight(theme.weight)).opacity(0.7).child("picture paused");
        let label = match (large, footed) {
            (true, _) => self.tag().relative().max_w_full().gap(px(letters / 4.)).text_size(px(letters)).line_height(px(letters * 1.25)),
            // The whole of it has their color while they talk, which reads from across a room.
            (false, true) => div()
                .debug_selector(|| format!("foot {}", tile.id))
                .absolute()
                .left_0()
                .bottom_0()
                .w_full()
                .h(foot)
                .flex()
                .items_center()
                .gap(px(letters * 0.4))
                .px(px(10.))
                .text_size(px(letters))
                .when(talking, |foot| foot.bg(color)),
            (false, false) => {
                let seen = self.seen(tile, bounds.size);
                let edge = if corner { px(3.) } else { px(8.) };
                let left = if mine { seen.left() } else { seen.left().max(self.aside()) } + edge;
                self.tag()
                    .left(left)
                    .bottom(bounds.size.height - seen.bottom() + edge)
                    .max_w(seen.right() - left - edge)
                    .bg(if talking { color } else { theme.label })
            }
        };
        let label = label
            .text_color(ink)
            .font_weight(FontWeight(weight))
            .children(sign)
            .when(mic_off, |label| {
                label.child(icon(icon::MIC_OFF_SMALL, (letters * 0.7).max(theme.name + 2.), ink))
            })
            .when(tile.weak, |label| label.child(icon(icon::WEAK, (letters * 0.7).max(theme.name + 2.), ink)))
            .child(div().min_w_0().truncate().child(tile.name.clone()))
            .children(self.said(tile, letters, bounds.size.width, ink).filter(|_| footed))
            .when(tile.away.is_some() && !large && bounds.size.width > px(240.), |label| label.child(paused()))
            .when(filmed && self.held.as_ref() == Some(&tile.id), |label| {
                label.child(icon(icon::PIN, letters * 0.8, ink))
            })
            // As a right click on them does.
            .when(!mine && !self.folded && self.hosting(), |label| {
                let (stage, id) = (self.this.clone(), tile.id.clone());
                label
                    .debug_selector(|| "options".into())
                    .cursor_pointer()
                    .child(icon(icon::MORE, theme.name + 2., ink))
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                        cx.stop_propagation();
                        let asked = Some((id.clone(), event.position));
                        stage.update(cx, |stage, cx| {
                            stage.asked = asked;
                            cx.notify();
                        })
                        .ok();
                    })
            });
        let cell = match &tile.frame {
            // A picture cut to fit is drawn past its own edge, so what holds it ends over the foot.
            Some(frame) => cell.child(div().w_full().h(bounds.size.height - foot).overflow_hidden().child(
                surface(frame.clone())
                    .object_fit(fit(frame, size(bounds.size.width, bounds.size.height - foot), footed))
                    .mirrored(mine)
                    .size_full(),
            )),
            None => cell,
        };
        let cell = cell.children(tile.lock.map(|lock| {
            let why = match lock {
                call::Lock::Key => "your links are different, so you can't see or hear each other.",
                call::Lock::Open => "this one isn't encrypted, so you can't see or hear them.",
            };
            div().absolute().inset_0().bottom(foot).flex().items_center().justify_center().p(px(8.)).child(
                div().debug_selector(|| "why locked".into()).w_full().max_w(px(260.)).text_center().text_color(theme.ink).child(why),
            )
        }));
        // macOS can take a few seconds, the first time above all.
        let cell = cell.when(mine && self.warming.is_some_and(|since| since.elapsed() >= SLOW_CAMERA), |cell| {
            let word = match (call::has_effects(), self.at_door()) {
                // Nothing waits for it: whoever goes in is heard, and seen once there is a picture.
                (true, true) => "macos is still setting up its video effects. you can join already, your picture follows.",
                (false, true) => "getting your camera ready. you can join already, your picture follows.",
                (true, false) => "macos is still setting up its video effects",
                (false, false) => "getting your camera ready",
            };
            let word = div().w_full().max_w(px(260.)).text_center().text_color(theme.quiet).child(word);
            cell.child(div().debug_selector(|| "warming".into()).absolute().inset_0().flex().items_center().justify_center().p(px(16.)).child(word))
        });
        match large {
            true => {
                let host = if mine { self.invite.as_ref().is_some_and(|link| link.secret.is_some()) } else { tile.host };
                let height = f32::from((bounds.size.height * 0.42).min(bounds.size.width * 0.5));
                // The small windows aren't laid out here.
                let eyes = tile.eyes.filter(|_| !self.folded).map_or(Point::default(), |eyes| eyes.bounds().origin.map(|way| f32::from(way) / 100.));
                cell.child(
                    div()
                        .absolute()
                        .inset_0()
                        .px(px(8.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(letters * 0.3))
                        .child(ended::person(color, host, height, eyes).debug_selector(|| format!("block {}", tile.id)))
                        .child(label)
                        .when(tile.away.is_some() && !low, |block| block.child(paused().text_color(theme.ink))),
                )
            }
            false => cell.child(label),
        }
    }

    /// The word in the middle of the header.
    fn heading(&self, window: &Window) -> Div {
        let theme = &self.theme;
        if self.state == call::State::Reconnecting {
            let breath = Animation::new(Duration::from_millis(2400)).repeat().with_easing(pulsating_between(0.55, 1.)).with_max_fps(30.);
            let word = div().child("reconnecting").with_animation("reconnecting", breath, |word, opacity| word.opacity(opacity));
            return div().debug_selector(|| "reconnecting".into()).text_color(theme.ink).font_weight(FontWeight(600.)).child(word);
        }
        // The bar says so too, if there is no room.
        if self.sharing && window.viewport_size().width < px(860.) {
            return div();
        }
        if self.sharing {
            return div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(theme.ink)
                .font_weight(FontWeight(600.))
                .child(icon(icon::SHARE, theme.icon(), theme.leave))
                .child(if self.paused { "paused" } else { "you're sharing" });
        }
        if self.shut {
            return div().child("this call is locked");
        }
        if self.in_call() && !self.tiles.is_empty() {
            let who: Vec<_> = self.tiles.iter().map(|tile| tile.name.clone()).collect();
            return div().max_w(px(320.)).truncate().child(recent::names(&who));
        }
        div().text_color(theme.ink).text_size(px(theme.head())).font_weight(FontWeight(300.)).child("aerogel")
    }

    /// Beside the buttons, if there is room.
    fn hint(&self, window: &Window) -> Option<Div> {
        let wide = window.viewport_size().width >= px(self.theme.wordy() * 1.2);
        // The one who shares may have a button there.
        let said = self.unheard.is_some_and(|note| note.shows(Instant::now()));
        (wide && !said && !self.sharing && self.bar[0].contains(&bar::Item::Mic) && self.mic == Device::Off && self.state == call::State::Connected).then(|| {
            div().ml(px(8.)).text_color(self.theme.quiet).child("hold space to talk")
        })
    }

    /// While someone else shares, `draw_button` is in its place.
    /// The bar over other apps has room for its word, and no `bar`.
    fn share_button(&self, bar: Option<&Window>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (word, look) = match self.sharing {
            true => ("stop sharing", Look::Off),
            false if self.asking_share => ("share", Look::Open),
            false => ("share", Look::Plain),
        };
        let button = match bar {
            // Why they can't is said below, and a button has one hint.
            Some(window) if self.cramped(window) && !self.can_share() => self.button("share", icon::SHARE, "", look),
            Some(window) => self.short("share", icon::SHARE, word, look, window),
            None => self.button("share", icon::SHARE, word, look),
        };
        let button = match self.can_share() {
            true => button.on_click(cx.listener(|this, _, _, cx| this.toggle_share(cx))),
            false => {
                let why = (!self.may_share()).then_some("the host picks who can share");
                button.opacity(0.45).cursor_default().when_some(why, |button, why| button.tooltip(tools::tip(why, &self.theme)))
            }
        };
        let panel = bar.filter(|_| self.asking_share && self.can_share()).map(|window| self.share_panel(window, cx));
        div().relative().child(button).children(panel)
    }

    fn can_share(&self) -> bool {
        self.sharing || self.state == call::State::Connected && self.shares.is_empty() && self.may_share()
    }

    fn may_share(&self) -> bool {
        self.leads() || self.show == "anyone" || self.show == self.drawing.us
    }

    fn toggle_share(&mut self, cx: &mut Context<Self>) {
        if self.sharing {
            self.call.share(false, false);
        } else {
            self.asking_share = !self.asking_share;
            self.share_loud = false;
        }
        self.sharing = false;
        self.paused = false;
        self.strip(cx);
        cx.notify();
    }

    /// To share something else, with what we share now going on until it is picked.
    fn change_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        self.button("change", icon::RENEW, "change window", Look::Plain)
            .on_click(cx.listener(|this, _, _, _| this.call.share_other()))
    }

    /// To look something up without everyone watching.
    fn pause_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (svg, word, look) = match self.paused {
            true => (icon::PLAY, "go on", Look::Open),
            false => (icon::PAUSE, "pause", Look::Plain),
        };
        self.button("pause", svg, word, look).on_click(cx.listener(|this, _, _, cx| {
            this.paused = !this.paused;
            this.call.pause_share(this.paused);
            cx.notify();
        }))
    }

    /// The microphone button with its list.
    fn mic_switch(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let words = div().debug_selector(|| "unheard".into()).child("you're muted. hold space to talk");
        let unheard = self.above(&self.unheard, words, Instant::now(), window);
        let mic = self.mic_button(cx);
        div().relative().child(self.with_picker(picker::Kind::Mic, mic, window, cx)).children(unheard).into_any_element()
    }

    fn camera_switch(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let camera = self.camera_button(cx);
        self.with_picker(picker::Kind::Camera, camera, window, cx).into_any_element()
    }

    fn mic_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (svg, word, look) = self.mic_face();
        let button = self.button("mic", svg, word, look);
        if self.mic == Device::Unavailable {
            return button.cursor_default().tooltip(tools::tip("check microphone access, then try rejoining", &self.theme));
        }
        button.on_click(cx.listener(|this, _, _, cx| {
            this.toggle_mic();
            cx.notify();
        }))
    }

    fn mic_face(&self) -> (&'static [u8], &'static str, Look) {
        match self.mic {
            Device::On if self.held_open => (icon::MIC, "talking", Look::Talking),
            Device::On => (icon::MIC, "mute", Look::Plain),
            Device::Off => (icon::MIC_OFF, "unmute", Look::Off),
            Device::Unavailable => (icon::MIC_OFF, "no mic", Look::Off),
        }
    }

    /// What the mic button leaves of the room its longest word needs. Kept free after it, so the
    /// bar holds still when the word changes.
    fn mic_slack(&self, window: &Window) -> Pixels {
        let theme = &self.theme;
        let wide = |word: &'static str, look: Look| {
            let font = Font { weight: FontWeight(look.weight(theme)), ..font(theme.font.clone()) };
            let run = TextRun { len: word.len(), font, color: theme.ink.into(), background_color: None, underline: None, strikethrough: None };
            window.text_system().shape_line(word.into(), px(theme.text), &[run], None).width
        };
        let (_, word, look) = self.mic_face();
        (wide("unmute", Look::Off) - wide(word, look)).max(px(0.))
    }

    fn camera_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (svg, word, look) = match self.camera {
            Device::On => (icon::CAMERA, "stop camera", Look::Plain),
            Device::Off => (icon::CAMERA_OFF, "start camera", Look::Off),
            Device::Unavailable => (icon::CAMERA_OFF, "no camera", Look::Off),
        };
        let mut button = self.button("camera", svg, word, look);
        if self.camera == Device::Unavailable {
            // The door says how to allow it.
            button = button.when(self.in_call(), |button| button.tooltip(tools::tip("click to try it again", &self.theme)));
        }
        button.on_click(cx.listener(|this, _, _, cx| {
            this.toggle_camera();
            cx.notify();
        }))
    }

    /// The bar has no room for every word.
    fn cramped(&self, window: &Window) -> bool {
        self.in_call() && (self.bare || window.viewport_size().width < px(self.theme.wordy()))
    }

    /// Only its picture then.
    fn short(&self, id: &'static str, svg: &[u8], word: &'static str, look: Look, window: &Window) -> Stateful<Div> {
        match self.cramped(window) {
            // It would lie over what the button opened.
            true => self.button(id, svg, "", look).when(look != Look::Open, |button| button.tooltip(tools::tip(word, &self.theme))),
            false => self.button(id, svg, word, look),
        }
    }

    fn button(&self, id: &'static str, svg: &[u8], word: &'static str, look: Look) -> Stateful<Div> {
        let theme = &self.theme;
        // What a call can't do without weighs more than the rest.
        let main = matches!(id, "mic" | "camera");
        // As wide with the larger picture.
        let (large, beside) = if word.is_empty() { (theme.icon_tool(), 8.) } else { (theme.icon_large(), 10.) };
        let (words, picture) = match look {
            Look::Plain if !main && self.in_call() => (theme.quiet, theme.ink),
            Look::Plain | Look::Open => (theme.ink, theme.ink),
            Look::Off => (theme.ink, theme.leave),
            Look::Talking => (theme.accent, theme.accent),
            Look::Leave => (theme.dark, theme.dark),
        };
        div()
            .id(id)
            .debug_selector(|| id.into())
            .flex()
            .items_center()
            .gap(theme.px(6.))
            .px(theme.px(beside))
            .h(theme.px(HIGH))
            .rounded(theme.px(CORNER))
            .cursor_pointer()
            // The tint sets a device that is off apart from leave, which is coral too.
            .map(|button| match look {
                Look::Off => button
                    .bg(Rgba { a: 0.2, ..theme.leave })
                    .hover(|button| button.bg(Rgba { a: 0.28, ..theme.leave }))
                    .active(|button| button.bg(Rgba { a: 0.36, ..theme.leave })),
                Look::Leave if self.carrying() => button.bg(theme.leave),
                Look::Leave => button.bg(theme.leave).hover(|button| button.opacity(0.88)).active(|button| button.opacity(0.76)),
                Look::Open => button.bg(Rgba { a: 0.12, ..theme.ink }),
                _ if main => button.bg(Rgba { a: 0.08, ..theme.ink }).hover(|button| button.bg(Rgba { a: 0.14, ..theme.ink })).active(|button| button.bg(Rgba { a: 0.2, ..theme.ink })),
                _ => button.hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })).active(|button| button.bg(Rgba { a: 0.16, ..theme.ink })),
            })
            .text_color(words)
            .font_weight(FontWeight(look.weight(theme)))
            .child(match (id, self.chat.unread) {
                // In place of the icon, so nothing beside it moves.
                ("chat", 1..) => chat::count(self.chat.unread, theme).w(px(large)).px_0().into_any_element(),
                ("invite", _) if !self.queue.is_empty() => chat::count(self.queue.len(), theme).w(px(large)).px_0().into_any_element(),
                _ => icon(svg, large, picture).into_any_element(),
            })
            .map(|button| match id {
                // As wide as when they are open, so the bar holds still.
                "chat" | "invite" | "hand" | "draw" if !word.is_empty() => button.child(
                    div()
                        .relative()
                        .child(match id {
                            // It takes the place of share.
                            "draw" => div().invisible().child("share"),
                            _ => div().invisible().font_weight(FontWeight(600.)).child(word),
                        })
                        .child(div().absolute().top_0().left_0().child(word)),
                ),
                _ if word.is_empty() => button,
                _ => button.child(word),
            })
    }

    /// The word at the start of the header, past the window's buttons: about the connection, or
    /// how many people have no tile.
    fn aside_word(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let word = div().truncate().text_color(self.theme.quiet);
        match self.state {
            call::State::Connecting if self.joined.elapsed() >= SLOW_JOIN => {
                Some(word.child("connecting").into_any_element())
            }
            // Both, side by side: neither may hide the other.
            _ if self.failed.is_some() || !self.queue.is_empty() => {
                let who = (!self.queue.is_empty()).then(|| {
                    div()
                        .id("who waits")
                        .debug_selector(|| "who waits".into())
                        .min_w_0()
                        .truncate()
                        .cursor_pointer()
                        .text_color(self.theme.accent)
                        .hover(|who| who.opacity(0.88))
                        .children(self.queue_words())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.inviting = true;
                            cx.notify();
                        }))
                });
                let failed = self.failed.as_ref().map(|(what, _)| div().flex_1().min_w_0().truncate().text_color(self.theme.leave).child(what.clone()));
                Some(word.flex().gap(px(8.)).children(who).children(failed).into_any_element())
            }
            _ if self.promoted.is_some() => Some(word.text_color(self.theme.ink).child("you're a co-host now").into_any_element()),
            _ if self.weak => Some(word.child("your connection is weak").into_any_element()),
            _ if self.unshown && self.filming() => Some(word.child(self.show_me(cx)).into_any_element()),
            _ if self.tiles.len() > self.shown() => {
                let more = div()
                    .id("more")
                    .debug_selector(|| "more".into())
                    .cursor_pointer()
                    .hover(|more| more.text_color(self.theme.ink))
                    .tooltip(tools::tip("show the others", &self.theme))
                    .child(format!("+{} more", self.tiles.len() - self.shown()))
                    .on_click(cx.listener(|this, _, _, cx| this.take_turns(cx)));
                Some(word.child(more).into_any_element())
            }
            _ => None,
        }
    }

    /// What `draw` makes, `by` times as large.
    fn grown<T>(&mut self, by: f32, draw: impl FnOnce(&Self) -> T) -> T {
        let grown = self.theme.grown(by);
        let usual = std::mem::replace(&mut self.theme, grown);
        let drawn = draw(self);
        self.theme = usual;
        drawn
    }

    /// What to do next, on a screen that isn't a call. `main` is what most people come for.
    fn big_button(&self, id: &'static str, svg: Option<&[u8]>, word: &'static str, main: bool) -> Stateful<Div> {
        let theme = &self.theme;
        let ink = if main { theme.dark } else { theme.ink };
        div()
            .id(id)
            .debug_selector(|| id.into())
            .flex_none()
            .flex()
            .items_center()
            .gap(theme.px(6.))
            .px(theme.px(14.))
            .h(theme.px(HIGH_LARGE))
            .rounded(theme.px(CORNER))
            .border_1()
            .border_color(if main { theme.ink } else { Rgba { a: 0.4, ..theme.ink } })
            .text_color(ink)
            .cursor_pointer()
            .map(|button| match main {
                true => button.bg(theme.ink).font_weight(FontWeight(650.)).hover(|button| button.opacity(0.88)).active(|button| button.opacity(0.76)),
                false => button.hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })).active(|button| button.bg(Rgba { a: 0.16, ..theme.ink })),
            })
            .children(svg.map(|svg| icon(svg, theme.icon_large(), ink)))
            .child(word)
    }

    /// Who was there and whether a screen was shown, but nothing of what was on it.
    fn after(&self) -> Div {
        let theme = &self.theme;
        let blocks = self.company.iter().take(5).map(|(.., tint)| ended::person(theme.person(*tint), false, 18. * theme.size, Point::default()));
        let names: Vec<_> = self.company.iter().map(|(_, name, _)| name.clone()).collect();
        let name = |id: &String| match self.company.iter().find(|known| known.0 == *id) {
            Some((_, name, _)) => name.clone(),
            None => "you".into(),
        };
        let showed: Vec<_> = self.showed.iter().map(name).collect();
        let (with, shared) = ended::after(&names, &showed);
        div()
            .debug_selector(|| "after".into())
            .mt(theme.px(14.))
            .text_color(theme.quiet)
            .child(div().flex().items_center().gap(theme.px(8.)).children((!self.company.is_empty()).then(|| div().flex().flex_none().gap(theme.px(2.)).children(blocks))).child(with))
            .children(shared.map(|shared| div().mt(theme.px(4.)).child(shared)))
    }

    /// What fills the window once the call is over: what happened, and what to do now.
    fn ended(&self, reason: &call::Reason, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use call::Reason;
        let theme = &self.theme;
        let (title, detail, again) = match reason {
            Reason::HungUp => {
                let detail = match self.lasted {
                    Some(time) => format!("the call lasted {}.", ended::spoken(time)),
                    None => "before the call connected.".into(),
                };
                ("you left", detail, Some("rejoin"))
            }
            Reason::ConnectionLost => (
                "connection lost",
                "it dropped, and couldn't get back in.".into(),
                Some("try again"),
            ),
            Reason::Slept => (
                "your mac slept",
                "so you left the call. it may still be going.".into(),
                Some("rejoin"),
            ),
            Reason::Removed => (
                "you were removed",
                "whoever started the call took you out of it, or closed it.".into(),
                None,
            ),
            Reason::JoinFailed(why) => ("couldn't join", why.to_string(), Some("try again")),
            Reason::Failed => (
                "aerogel broke",
                "that's a bug, not you. the call is gone.".into(),
                Some("rejoin"),
            ),
        };
        let kept = self.kept_box(cx);
        let boxed = kept.is_some();
        let low = window.viewport_size().height < px(theme.text * 43.);
        let words = div()
            .id("what now")
            .max_w(theme.px(ended::WORDS))
            .max_h_full()
            .overflow_y_scroll()
            .text_size(px(theme.head()))
            .flex()
            .flex_col()
            .child(div().text_size(px(theme.title())).line_height(px(theme.title() * 1.2)).font_weight(FontWeight(theme.light)).child(title))
            .child(div().mt(theme.px(10.)).text_color(theme.quiet).child(detail))
            .children(self.lasted.filter(|_| !(boxed && low)).map(|_| self.after()))
            .children(kept)
            .child(
                div()
                    .mt(theme.px(if boxed { 18. } else { 26. }))
                    .flex()
                    .gap(theme.px(8.))
                    .children(again.map(|word| {
                        self.big_button("again", Some(icon::AGAIN), word, !boxed)
                            .on_click(cx.listener(|this, _, _, cx| this.rejoin(cx)))
                    }))
                    .child(
                        self.big_button("home", Some(icon::HOME), "home", again.is_none() && !boxed)
                            .on_click(cx.listener(|this, _, window, cx| this.go_home(window, cx))),
                    ),
            );
        // The words come up as the call goes.
        let still_here = self.leaving.iter().filter_map(|tile| tile.motion).map(|motion| motion.opacity());
        let shown = (1. - still_here.fold(0., f32::max)).powi(2);
        let words = words.opacity(shown);
        let picture = ended::picture(Some(reason), theme, ended::fit(window.viewport_size(), 0).picture).opacity(shown);
        let roomy = window.viewport_size().width >= px(720.);
        let top = if theme.bar_at == Edge::Top { px(theme.bar) } else { px(0.) };
        div()
            .flex_1()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .child(div().absolute().top(top).left_0().children(self.leaving.iter().filter_map(|tile| self.moving(tile))))
            // Level with the middle of the window, not of what the header leaves.
            .pb(px(theme.header))
            .gap(theme.px(72.))
            .child(words)
            .when(roomy, |over| over.child(picture))
    }
}

/// How a button of the bar looks.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    /// What it opens is open.
    Open,
    /// Something of ours that others should know about.
    Off,
    Talking,
    Leave,
}

impl Look {
    fn weight(self, theme: &Theme) -> f32 {
        match self {
            Self::Plain => theme.weight,
            Self::Open | Self::Off | Self::Leave => 600.,
            Self::Talking => theme.loud,
        }
    }
}

fn icon(data: &[u8], size: f32, color: Rgba) -> Svg {
    svg().data(data).size(px(size)).flex_none().text_color(color)
}

/// Set for a screenshot run: the window stays off screen, so nothing can cover it. AEROGEL_SHOW
/// shows it anyway, to see it meet other apps.
fn hidden() -> bool {
    let var = std::env::var_os;
    cfg!(feature = "shot") && var("AEROGEL_SHOT").is_some() && var("AEROGEL_SHOW").is_none()
}

/// Draws the window to AEROGEL_SHOT after AEROGEL_SHOT_AFTER seconds, then quits. Draws it
/// itself, because GPUI doesn't paint a window that isn't visible. AEROGEL_SHOT_BURST takes that
/// many more, one after another, to see motion.
#[cfg(feature = "shot")]
fn shot(window: &mut Window, cx: &mut App) {
    let Ok(path) = std::env::var("AEROGEL_SHOT") else {
        return;
    };
    let after: f32 = std::env::var("AEROGEL_SHOT_AFTER").map_or(8., |s| s.parse().unwrap());
    window
        .spawn(cx, async move |cx| {
            let start = Instant::now();
            let until = |seconds: f32| Duration::from_secs_f32(seconds).saturating_sub(start.elapsed());
            for at in std::env::var("AEROGEL_SHOT_CLICK").unwrap_or_default().leak().split_whitespace() {
                let (at, when) = at.split_once('@').unwrap_or((at, ""));
                let when = when.parse().unwrap_or(after / 2.);
                cx.background_executor().timer(until(when)).await;
                // "fold" is another app coming to the front, "unfold" ours.
                if at == "fold" || at == "unfold" {
                    cx.update(|window, cx| {
                        let stage = window.root::<Stage>().flatten().unwrap();
                        stage.update(cx, |stage, cx| {
                            stage.away = at == "fold";
                            stage.refold(cx);
                        });
                    })
                    .unwrap();
                    continue;
                }
                // "720x480" is how large the window gets.
                if let Some((w, h)) = at.split_once('x').filter(|_| !at.contains(':')) {
                    let size = size(px(w.parse().unwrap()), px(h.parse().unwrap()));
                    cx.update(|window, _| window.resize(size)).unwrap();
                    continue;
                }
                // "+space" holds a key down and "-space" lets it go.
                if let Some(key) = at.strip_prefix(['+', '-']) {
                    let keystroke = gpui::Keystroke::parse(key).unwrap();
                    let event = match at.starts_with('+') {
                        true => gpui::PlatformInput::KeyDown(KeyDownEvent {
                            keystroke,
                            is_held: false,
                            prefer_character_input: false,
                        }),
                        false => gpui::PlatformInput::KeyUp(KeyUpEvent { keystroke }),
                    };
                    cx.update(|window, cx| {
                        window.draw(cx).clear(cx);
                        window.dispatch_event(event, cx);
                    })
                    .unwrap();
                    continue;
                }
                if let Some(keys) = at.strip_prefix('=') {
                    let keys: Vec<_> = match keys.contains('-') {
                        true => vec![keys],
                        false => keys.split_terminator("").skip(1).collect(),
                    };
                    for key in keys {
                        let key = gpui::Keystroke::parse(key.trim_end_matches('-')).unwrap();
                        cx.update(|window, cx| {
                            window.draw(cx).clear(cx);
                            window.dispatch_keystroke(key, cx);
                        })
                        .unwrap();
                    }
                    continue;
                }
                // "^x,y,60" scrolls up there on a trackpad, by so many pixels.
                if let Some(at) = at.strip_prefix('^') {
                    let at: Vec<f32> = at.split(',').map(|part| part.parse().unwrap()).collect();
                    let position = point(px(at[0]), px(at[1]));
                    let scroll = gpui::ScrollEvent { position, delta: gpui::ScrollDelta::Pixels(point(px(0.), px(at[2]))), ..Default::default() };
                    cx.update(|window, cx| {
                        window.draw(cx).clear(cx);
                        window.dispatch_event(gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent { position, ..Default::default() }), cx);
                        window.dispatch_event(gpui::PlatformInput::Scroll(scroll), cx);
                    })
                    .unwrap();
                    continue;
                }
                // "!x,y" is a right click.
                if let Some(at) = at.strip_prefix('!') {
                    let (x, y) = at.split_once(',').unwrap();
                    let down = MouseDownEvent {
                        button: MouseButton::Right,
                        position: point(px(x.parse().unwrap()), px(y.parse().unwrap())),
                        click_count: 1,
                        ..Default::default()
                    };
                    cx.update(|window, cx| {
                        window.draw(cx).clear(cx);
                        window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                    })
                    .unwrap();
                    continue;
                }
                // "bar:x,y" clicks on the bar over other apps.
                if let Some(at) = at.strip_prefix("bar:") {
                    let strip = cx.update(|window, cx| window.root::<Stage>().flatten().unwrap().read(cx).strip);
                    strip
                        .unwrap()
                        .expect("no bar")
                        .update(cx, |_, window, cx| {
                            window.draw(cx).clear(cx);
                            click(at, window, cx);
                        })
                        .unwrap();
                    continue;
                }
                // "before:x,y" clicks on who waits at our link.
                if let Some(at) = at.strip_prefix("before:") {
                    let before = cx.update(|window, cx| window.root::<Stage>().flatten().unwrap().read(cx).before);
                    before
                        .unwrap()
                        .expect("nobody waits")
                        .update(cx, |_, window, cx| {
                            window.draw(cx).clear(cx);
                            click(at, window, cx);
                        })
                        .unwrap();
                    continue;
                }
                // "settings:x,y" clicks in the settings.
                if let Some(at) = at.strip_prefix("settings:") {
                    let settings = cx.update(|window, cx| window.root::<Stage>().flatten().unwrap().read(cx).settings).unwrap().expect("no settings");
                    // "settings:a,b>>c,d" picks something up in them.
                    if let Some((from, to)) = at.split_once('>') {
                        for step in 0..=DRAG {
                            cx.background_executor().timer(Duration::from_millis(12)).await;
                            settings
                                .update(cx, |_, window, cx| {
                                    window.draw(cx).clear(cx);
                                    drag(from, to, step, window, cx);
                                })
                                .unwrap();
                        }
                        continue;
                    }
                    // "settings:900x460" is how large they get.
                    if let Some((w, h)) = at.split_once('x') {
                        let size = size(px(w.parse().unwrap()), px(h.parse().unwrap()));
                        settings.update(cx, |_, window, _| window.resize(size)).unwrap();
                        continue;
                    }
                    settings
                        .update(cx, |_, window, cx| {
                            window.draw(cx).clear(cx);
                            click(at, window, cx);
                        })
                        .unwrap();
                    continue;
                }
                if let Some((from, to)) = at.split_once('>') {
                    for step in 0..=DRAG {
                        cx.background_executor().timer(Duration::from_millis(12)).await;
                        cx.update(|window, cx| {
                            window.draw(cx).clear(cx);
                            drag(from, to, step, window, cx);
                        })
                        .unwrap();
                    }
                    continue;
                }
                if let Some((menu, item)) = at.split_once('/') {
                    press(menu, &item.replace('_', " "));
                    continue;
                }
                cx.update(|window, cx| {
                    // Clicks land on what was last drawn.
                    window.draw(cx).clear(cx);
                    click(at, window, cx);
                })
                .unwrap();
            }
            // Nothing paints a window nobody sees, so the first picture would be of everything
            // setting out. Two seconds of painting come before it.
            cx.background_executor().timer(until(after - 2.)).await;
            while !until(after).is_zero() {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                })
                .unwrap();
            }
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                save(&path, window);
            })
            .unwrap();
            let small = cx.update(|window, cx| {
                let stage = window.root::<Stage>().flatten().unwrap().read(cx);
                [("-bubbles.png", stage.bubbles), ("-bar.png", stage.strip), ("-settings.png", stage.settings), ("-before.png", stage.before)]
            });
            for (name, small) in small.unwrap() {
                let Some(small) = small else { continue };
                small
                    .update(cx, |_, window, cx| {
                        window.refresh();
                        window.draw(cx).clear(cx);
                        eprintln!("small {:?}", bubbles::ns_window(window).frame());
                        save(&path.replace(".png", name), window);
                    })
                    .unwrap();
            }
            let cover = cx.update(|window, cx| {
                let stage = window.root::<Stage>().flatten().unwrap();
                stage.read(cx).drawing.cover
            });
            if let Ok(Some(cover)) = cover {
                cover
                    .update(cx, |_, window, cx| {
                        window.refresh();
                        window.draw(cx).clear(cx);
                        eprintln!("cover {:?}", bubbles::ns_window(window).frame());
                        save(&path.replace(".png", "-cover.png"), window);
                    })
                    .unwrap();
            }
            let burst = std::env::var("AEROGEL_SHOT_BURST").map_or(0, |s| s.parse().unwrap());
            // AEROGEL_SHOT_EVERY keeps one of that many painted.
            let every = std::env::var("AEROGEL_SHOT_EVERY").map_or(1, |s| s.parse().unwrap());
            for n in 1..=burst * every {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    if n % every != 0 {
                        return;
                    }
                    let n = n / every;
                    save(&path.replace(".png", &format!("-{n:03}.png")), window);
                })
                .unwrap();
            }
            cx.update(|_, cx| cx.quit()).unwrap();
        })
        .detach();
}

#[cfg(feature = "shot")]
fn save(path: &str, window: &Window) {
    let image = window.render_to_image().unwrap();
    let size = image.size();
    let mut rgba = image.into_bytes();
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    image::save_buffer(
        path,
        &rgba,
        size.width.0 as u32,
        size.height.0 as u32,
        image::ExtendedColorType::Rgba8,
    )
    .unwrap();
    eprintln!("shot {path}");
}

/// Steps in a drag, about 12 ms apart.
#[cfg(feature = "shot")]
const DRAG: usize = 10;

/// One step of dragging from "x,y" to "x,y": "a>b" lets go while moving, "a>>b" never.
#[cfg(feature = "shot")]
fn drag(from: &str, to: &str, step: usize, window: &mut Window, cx: &mut App) {
    use gpui::{MouseMoveEvent, MouseUpEvent, PlatformInput};
    let read = |at: &str| {
        let (x, y) = at.split_once(',').unwrap();
        point(px(x.parse().unwrap()), px(y.parse().unwrap()))
    };
    let held = to.starts_with('>');
    let (from, to) = (read(from), read(to.trim_start_matches('>')));
    let position = from + (to - from) * (step as f32 / DRAG as f32);
    let button = MouseButton::Left;
    if step == 0 {
        window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
        let down = MouseDownEvent { button, position, click_count: 1, ..Default::default() };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
    }
    let over = MouseMoveEvent { position, pressed_button: Some(button), ..Default::default() };
    window.dispatch_event(PlatformInput::MouseMove(over), cx);
    if step == DRAG && !held {
        let up = MouseUpEvent { button, position, click_count: 1, ..Default::default() };
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
    }
}

/// Clicks at "x,y". AEROGEL_SHOT_CLICK lists clicks as "x,y" or "x,y@seconds"; without a time
/// they come halfway to the shot. "Call/Copy_Link" picks a menu
/// item, "=maya" types and "=cmd-a" or "=enter-" presses a key instead.
#[cfg(feature = "shot")]
fn click(at: &str, window: &mut Window, cx: &mut App) {
    use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
    let (x, y) = at.split_once(',').unwrap();
    let position = point(px(x.parse().unwrap()), px(y.parse().unwrap()));
    let over = MouseMoveEvent { position, ..Default::default() };
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position,
        click_count: 1,
        ..Default::default()
    };
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position,
        click_count: 1,
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::MouseMove(over), cx);
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    window.dispatch_event(PlatformInput::MouseUp(up), cx);
}

/// Picks a menu item as macOS would, after logging the menu. Not inside an app update: AppKit
/// calls back into the app.
#[cfg(feature = "shot")]
fn press(menu: &str, item: &str) {
    use objc2_app_kit::NSApplication;
    let app = NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap());
    let bar = app.mainMenu().unwrap();
    let menu = bar.itemArray().iter().find(|m| m.title().to_string() == menu).unwrap();
    let menu = menu.submenu().unwrap();
    menu.update();
    for i in menu.itemArray().iter().filter(|i| !i.isSeparatorItem()) {
        let state = if i.isEnabled() { "on" } else { "off" };
        eprintln!("menu {} [{}] {state}", i.title(), i.keyEquivalent());
    }
    let index = menu.itemArray().iter().position(|i| i.title().to_string() == item);
    menu.performActionForItemAtIndex(index.expect("no such menu item") as isize);
}

/// Cover the tile, unless that would crop away more than half the frame (a portrait phone in a
/// landscape tile); then show all of it. Beside others the sides can lose more, for a face is in the
/// middle: a call of two may be with several people at one camera.
fn fit(frame: &CVPixelBuffer, tile: Size<Pixels>, beside: bool) -> ObjectFit {
    let source = CVPixelBufferGetWidth(frame) as f32 / CVPixelBufferGetHeight(frame) as f32;
    let cell = f32::from(tile.width / tile.height);
    if (if beside { layout::NARROW } else { 0.5 }..=2.).contains(&(cell / source)) {
        ObjectFit::Cover
    } else {
        ObjectFit::Contain
    }
}

/// Width over height.
fn shape(frame: &CVPixelBuffer) -> f32 {
    CVPixelBufferGetWidth(frame) as f32 / CVPixelBufferGetHeight(frame) as f32
}

/// Where all of a picture is in `room`.
fn inside(frame: &CVPixelBuffer, room: Size<Pixels>) -> Bounds<Pixels> {
    let (width, height) = (CVPixelBufferGetWidth(frame) as f32, CVPixelBufferGetHeight(frame) as f32);
    let scale = f32::from(room.width / width).min(f32::from(room.height / height));
    let picture = size(px(width * scale), px(height * scale));
    Bounds::new(point((room.width - picture.width) / 2., (room.height - picture.height) / 2.), picture)
}

/// Where calls of our own are: AEROGEL_HOST now, or else when this was built.
fn host() -> String {
    let built = option_env!("AEROGEL_HOST").unwrap_or("localhost:5173");
    std::env::var("AEROGEL_HOST").unwrap_or_else(|_| built.into())
}

fn main() {
    let launched = Instant::now();
    env_logger::init();
    let var = |name| std::env::var(name).ok();
    let kept = kept::Kept::load();
    let drawing = draw::Drawing::new(&kept);
    let mut join = call::Join {
        // Dev only: straight into a room, without a link, and unencrypted without a key.
        entry: var("AEROGEL_TOKEN").filter(|_| cfg!(any(debug_assertions, feature = "shot"))).map(|token| call::Entry {
            door: call::Door::Token {
                url: var("AEROGEL_URL").unwrap_or_else(|| "ws://localhost:7880".into()),
                token,
            },
            key: var("AEROGEL_KEY"),
        }),
        idle: false,
        mic: !kept.muted,
        camera: !kept.unseen,
        mic_device: kept.mic,
        speaker_device: kept.speaker,
        camera_device: kept.camera,
        original: kept.original,
    };
    join.idle = join.entry.is_none();
    let theme = Theme::load(&Theme::path(), &kept.style).unwrap_or_else(|e| {
        eprintln!("theme: {e}");
        kept.style.theme()
    });

    let (open, mut opened) = futures_channel::mpsc::unbounded();
    // A link given at launch, as macOS would hand it over.
    if let Some(link) = std::env::args().nth(1) {
        open.unbounded_send(vec![link]).ok();
    }
    let app = gpui_platform::application();
    app.on_open_urls(move |urls| {
        open.unbounded_send(urls).ok();
    });
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            cx.text_system().add_fonts(vec![theme::FONT.into(), theme::ITALIC.into()]).unwrap();
            // ponytail: read once at launch; observe the workspace if changing it mid-call matters.
            let still = cfg!(feature = "shot") && std::env::var_os("AEROGEL_REDUCE_MOTION").is_some();
            let asked = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
            cx.set_reduce_motion(still || asked);
            // Wide enough for every word in the bar.
            let bounds = Bounds::centered(None, size(px(theme.wordy()), px(theme.wordy() * 0.625)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: theme.appearance(),
                    window_min_size: Some(size(px(720.), px(480.))),
                    show: !hidden(),
                    focus: !hidden(),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Aerogel".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(12.), px(11.))),
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    #[cfg(feature = "shot")]
                    shot(window, cx);
                    let stage = cx.new(|cx| {
                        // GPUI stops painting while macOS reports the window covered; logged
                        // so a test that sees no new frames can tell why.
                        cx.observe_window_visibility(window, |_, visibility, _, _| {
                            eprintln!("window {visibility:?}")
                        })
                        .detach();
                        Stage::new(join, launched, theme, cx)
                    });
                    stage.update(cx, |stage, cx| {
                        stage.window = Some(window.window_handle());
                        stage.folds = !kept.stay;
                        stage.chimes = !kept.quiet;
                        stage.waits = !kept.unwarned;
                        stage.film = !kept.grid;
                        stage.noting = kept.noting;
                        stage.set_writing(kept.words, cx);
                        stage.style = kept.style;
                        stage.keys = kept.keys;
                        stage.bar = bar::read(kept.bar);
                        stage.bare = kept.bare;
                        stage.tape.keep = call::Keep { chat: !kept.film_no_chat, words: kept.film_words, drawings: !kept.film_no_drawings };
                        stage.cut = folder::cut_short();
                        stage.drawing = drawing;
                        if let Some(width) = kept.chat {
                            stage.chat.width = px(width);
                        }
                        if stage.state == call::State::Waiting {
                            stage.go_home(window, cx);
                        } else {
                            window.focus(&stage.focus.clone(), cx);
                        }
                        stage.follow_keys(window, cx);
                        cx.spawn_in(window, async move |stage, cx| {
                            while let Some(urls) = opened.next().await {
                                let visited = stage.update_in(cx, |stage, window, cx| {
                                    urls.iter().for_each(|url| stage.visit(url, window, cx));
                                });
                                if visited.is_err() {
                                    return;
                                }
                            }
                        })
                        .detach();
                    });
                    // The settings, or a small window of a call, would keep us running.
                    let main = window.window_handle().window_id();
                    cx.on_window_closed(move |cx, closed| {
                        if closed == main {
                            cx.quit();
                        }
                    })
                    .detach();
                    let closing = stage.clone();
                    window.on_window_should_close(cx, move |window, cx| {
                        closing.update(cx, |stage, cx| stage.may_close(window, cx))
                    });
                    menu::install(&stage, window.window_handle(), cx);
                    stage
                },
            )
            .detach_and_log_err(cx);
            if !hidden() {
                cx.activate(true);
            }
        });
}
