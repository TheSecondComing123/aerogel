use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use call::FrameStats;
use futures_util::StreamExt;
use gpui::{
    App, Bounds, FontWeight, Context, QuitMode, TitlebarOptions, Window, WindowBackgroundAppearance,
    WindowBounds, WindowOptions, div, point, ObjectFit, Pixels, Rgba, Size, Svg, prelude::*, px, size,
    surface, svg,
};
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::CFRetained;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
};

mod layout;
mod motion;
mod theme;

use motion::Motion;
use theme::{Edge, Theme};

/// Phosphor icons, colored by the theme.
mod icon {
    pub const MIC: &[u8] = include_bytes!("../icons/microphone-duotone.svg");
    pub const MIC_OFF: &[u8] = include_bytes!("../icons/microphone-slash-duotone.svg");
    /// Solid, to stay readable at tile size.
    pub const MIC_OFF_SMALL: &[u8] = include_bytes!("../icons/microphone-slash-fill.svg");
    pub const CAMERA: &[u8] = include_bytes!("../icons/video-camera-duotone.svg");
    pub const CAMERA_OFF: &[u8] = include_bytes!("../icons/video-camera-slash-duotone.svg");
    pub const LEAVE: &[u8] = include_bytes!("../icons/phone-disconnect-duotone.svg");
}

/// One tile per person in the room, camera or not.
struct Stage {
    call: Arc<call::Call>,
    mic: Device,
    camera: Device,
    state: call::State,
    /// The title last set, so render only touches the window when the state changed.
    title: String,
    tiles: Vec<Tile>,
    /// Our own tile.
    me: Tile,
    /// The tiles as last drawn.
    drawn: Vec<Tile>,
    /// People who left, still fading out.
    leaving: Vec<Tile>,
    /// The space last laid out in and the gap between tiles.
    room: (Size<Pixels>, Pixels),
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
#[derive(Clone, Copy, PartialEq)]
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
    /// The camera track subscribed, if any.
    track: Option<String>,
    frame: Option<CFRetained<CVPixelBuffer>>,
    /// None until first laid out.
    motion: Option<Motion>,
}

impl Stage {
    fn new(
        url: String,
        token: String,
        key: Option<String>,
        launched: Instant,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Self {
        let stats = Arc::new(FrameStats::default());

        let joined = Instant::now();
        let (call, mut events) = call::join(call::Join {
            url,
            token,
            key,
            mic: true,
            camera: true,
        });
        let call = Arc::new(call);
        // Leave so the far side sees us go at once instead of after a timeout.
        let leaving = call.clone();
        cx.on_app_quit(move |_, _| {
            leaving.leave();
            let leaving = leaving.clone();
            async move { leaving.ended().await }
        })
        .detach();

        let mut own_video = call.own_video();
        cx.spawn(async move |this, cx| {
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
        })
        .detach();

        let frame_stats = stats.clone();
        cx.spawn(async move |this, cx| {
            while let Some(event) = events.recv().await {
                let (participant, track, mut stream) = match event {
                    call::Event::VideoAdded {
                        participant,
                        track,
                        stream,
                    } => (participant, track, stream),
                    event => {
                        let alive = this.update(cx, |this, cx| {
                            this.apply(event);
                            cx.notify();
                        });
                        if alive.is_err() {
                            return;
                        }
                        continue;
                    }
                };
                let added = this.update(cx, |this, _| {
                    this.tile(&participant).track = Some(track.clone());
                });
                if added.is_err() {
                    return;
                }
                let frame_stats = frame_stats.clone();
                let this = this.clone();
                cx.spawn(async move |cx| {
                    while let Some(frame) = stream.next().await {
                        let Some(buffer) = call::pixel_buffer(&frame, &frame_stats) else {
                            continue;
                        };
                        if frame_stats.native.load(Relaxed) == 1 {
                            call::mark("first video frame", joined);
                            let format = CVPixelBufferGetPixelFormatType(&buffer).to_be_bytes();
                            eprintln!(
                                "first frame pixel format: {}",
                                String::from_utf8_lossy(&format)
                            );
                        }
                        let shown = this.update(cx, |this, cx| {
                            let tile = this.tiles.iter_mut().find(|t| t.id == participant)?;
                            if tile.track.as_ref()? != &track {
                                return None;
                            }
                            // A frame can trail the mute; the tile goes blank, not frozen.
                            if !tile.camera_off {
                                tile.frame = Some(buffer);
                                cx.notify();
                            }
                            Some(())
                        });
                        // Window closed, person gone or track replaced: stop reading it.
                        if !matches!(shown, Ok(Some(()))) {
                            return;
                        }
                    }
                })
                .detach();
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
                // A broken file keeps the last good theme.
                let theme = match Theme::load(&path) {
                    Ok(theme) => theme,
                    Err(e) => {
                        eprintln!("theme: {e}");
                        continue;
                    }
                };
                eprintln!("theme reloaded");
                let alive = this.update(cx, |this, cx| {
                    this.theme = theme;
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();

        let renders = Arc::new(AtomicU64::new(0));
        let paints = renders.clone();
        let executor = cx.background_executor().clone();
        cx.background_executor()
            .spawn(async move {
                loop {
                    executor.timer(Duration::from_secs(2)).await;
                    eprintln!(
                        "frames: native {} needs_copy {} renders {}",
                        stats.native.load(Relaxed),
                        stats.needs_copy.load(Relaxed),
                        paints.load(Relaxed)
                    );
                }
            })
            .detach();

        Self {
            call,
            mic: Device::On,
            camera: Device::On,
            state: call::State::Connecting,
            title: String::new(),
            tiles: Vec::new(),
            me: Tile {
                name: "you".into(),
                ..Default::default()
            },
            drawn: Vec::new(),
            leaving: Vec::new(),
            room: Default::default(),
            moved: None,
            launched,
            background: theme.appearance(),
            theme,
            painted: false,
            renders,
        }
    }
}

impl Stage {
    fn apply(&mut self, event: call::Event) {
        match event {
            call::Event::State(state) => {
                eprintln!("state {state:?}");
                if matches!(state, call::State::Ended(_)) {
                    self.tiles.clear();
                    self.drawn.clear();
                    self.leaving.clear();
                }
                self.state = state;
            }
            call::Event::ParticipantJoined { id, name } => {
                let tile = self.tile(&id);
                if !name.is_empty() {
                    tile.name = name;
                }
                eprintln!("tiles {}", self.tiles.len());
            }
            call::Event::ParticipantLeft { id } => {
                self.tiles.retain(|t| t.id != id);
                // Their tracks were removed just before this, so the current tile is already
                // blank and muted. They fade out as they last looked.
                if let Some(index) = self.drawn.iter().position(|t| t.id == id) {
                    let mut tile = self.drawn.remove(index);
                    if let Some(motion) = &mut tile.motion {
                        motion.leave();
                    }
                    self.leaving.push(tile);
                }
                eprintln!("tiles {}", self.tiles.len());
            }
            call::Event::Muted { id, mic, camera } => {
                let tile = self.tile(&id);
                tile.mic_off = mic;
                tile.camera_off = camera;
                if camera {
                    tile.frame = None;
                }
            }
            call::Event::VideoRemoved { participant, track } => {
                if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == participant)
                    && tile.track.as_ref() == Some(&track)
                {
                    tile.track = None;
                    tile.frame = None;
                }
            }
            call::Event::Voice { id, step } => {
                if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == id) {
                    tile.voice = step;
                }
            }
            call::Event::MicUnavailable => self.mic = Device::Unavailable,
            call::Event::CameraUnavailable => self.camera = Device::Unavailable,
            call::Event::VideoAdded { .. } => unreachable!("handled by the event loop"),
        }
    }

    /// Moves every tile toward its place in `stage`. Returns whether any are still moving.
    fn arrange(&mut self, stage: Size<Pixels>, reduce_motion: bool) -> bool {
        let room = (stage, px(self.theme.gap));
        // Tiles stay glued to the window while it is resized.
        let jump = reduce_motion || room != self.room;
        self.room = room;
        let slots = layout::people(self.tiles.len(), room.0, room.1);
        for (tile, slot) in self.tiles.iter_mut().chain([&mut self.me]).zip(slots) {
            tile.motion.get_or_insert_with(|| Motion::enter(slot)).go(slot);
        }
        // Time spent at rest doesn't count, or the first step would skip the whole move.
        let dt = self.moved.map_or(0., |at| at.elapsed().as_secs_f32());
        let mut moving = false;
        let tiles = self.tiles.iter_mut().chain(&mut self.leaving).chain([&mut self.me]);
        for motion in tiles.filter_map(|tile| tile.motion.as_mut()) {
            if jump {
                motion.jump();
            }
            motion.step(dt);
            moving |= !motion.settled();
        }
        self.leaving
            .retain(|tile| tile.motion.is_some_and(|motion| !motion.settled()));
        self.drawn = self.tiles.clone();
        self.moved = moving.then(Instant::now);
        moving
    }

    fn toggle_mic(&mut self) {
        self.mic = match self.mic {
            Device::On => Device::Off,
            Device::Off => Device::On,
            Device::Unavailable => return,
        };
        self.call.set_mic(self.mic == Device::On);
    }

    fn toggle_camera(&mut self) {
        self.camera = match self.camera {
            Device::On => Device::Off,
            Device::Off => Device::On,
            Device::Unavailable => return,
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

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.fetch_add(1, Relaxed);
        // ponytail: the state in the title until Phase 3 draws real call states.
        let title = format!("Aerogel: {:?}", self.state);
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
        if !self.painted {
            self.painted = true;
            call::mark("first render", self.launched);
        }
        if self.theme.appearance() != self.background {
            self.background = self.theme.appearance();
            window.set_background_appearance(self.background);
        }
        let viewport = window.viewport_size();
        let edges = px(self.theme.header + self.theme.bar);
        let room = size(viewport.width, viewport.height - edges);
        if self.arrange(room, cx.reduce_motion()) {
            window.request_animation_frame();
        }
        let theme = &self.theme;
        // Newcomers start underneath, uncovered as the others make room; leavers are closed over.
        let mut tiles: Vec<_> = self.leaving.iter().chain(&self.tiles)
            .filter_map(|tile| Some((tile, tile.motion?)))
            .collect();
        tiles.sort_by_key(|(_, motion)| motion.opacity() == 1.);
        // Over the others: with one of them we sit in their corner.
        if !matches!(self.state, call::State::Ended(_)) {
            tiles.extend(self.me.motion.map(|motion| (&self.me, motion)));
        }
        let stage = div().relative().flex_1().children(tiles.into_iter().map(
            |(tile, motion)| {
                let mine = std::ptr::eq(tile, &self.me);
                let mic_off = if mine { self.mic != Device::On } else { tile.mic_off };
                let bounds = motion.bounds();
                let cell = div()
                    .absolute()
                    .left(bounds.origin.x)
                    .top(bounds.origin.y)
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .overflow_hidden()
                    .bg(theme.tints[tile.tint % theme.tints.len()])
                    // The gap other tiles have between them, where we sit on top of one.
                    .when(mine && self.tiles.len() == 1, |cell| {
                        cell.border(px(theme.gap)).border_color(theme.base)
                    });
                let loudness = tile.voice as f32 / call::VOICE_STEPS as f32;
                let weight = theme.weight + (theme.loud - theme.weight) * loudness;
                let label = div()
                    .absolute()
                    .left(px(8.))
                    .bottom(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .px(px(7.))
                    .pt(px(2.))
                    .pb(px(3.))
                    .rounded(px(4.))
                    .bg(theme.label)
                    .text_size(px(theme.name))
                    .font_weight(FontWeight(weight))
                    .when(mic_off, |label| {
                        label.child(icon(icon::MIC_OFF_SMALL, theme.name + 2., theme.ink))
                    })
                    .child(tile.name.clone());
                let cell = match &tile.frame {
                    Some(frame) => cell.child(
                        surface(frame.clone())
                            .object_fit(fit(frame, bounds.size))
                            .mirrored(mine)
                            .size_full(),
                    ),
                    None => cell,
                };
                let cell = cell.child(label);
                match motion.opacity() {
                    1. => cell,
                    // GPUI draws video at full strength whatever the opacity, so it is covered.
                    opacity if tile.frame.is_some() => cell.child(
                        div().absolute().inset_0().bg(Rgba { a: 1. - opacity, ..theme.base }),
                    ),
                    opacity => cell.opacity(opacity),
                }
            },
        ));
        let header = div()
            .h(px(theme.header))
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme.quiet)
            .child("aerogel");
        // Coral only for our own mic and camera being off: that is the one worth a warning.
        let (mic_icon, mic_word, mic_color) = match self.mic {
            Device::On => (icon::MIC, "mute", theme.ink),
            Device::Off => (icon::MIC_OFF, "unmute", theme.leave),
            Device::Unavailable => (icon::MIC_OFF, "no mic", theme.leave),
        };
        let (camera_icon, camera_word, camera_color) = match self.camera {
            Device::On => (icon::CAMERA, "stop camera", theme.ink),
            Device::Off => (icon::CAMERA_OFF, "start camera", theme.leave),
            Device::Unavailable => (icon::CAMERA_OFF, "no camera", theme.leave),
        };
        let button = |id: &'static str, svg, word: &'static str, color, off: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(5.))
                .rounded(px(5.))
                .cursor_pointer()
                // The tint sets a device that is off apart from leave, which is coral too.
                .map(|button| match off {
                    true => button
                        .bg(Rgba { a: 0.16, ..theme.leave })
                        .hover(|button| button.bg(Rgba { a: 0.24, ..theme.leave })),
                    false => button.hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })),
                })
                .text_color(color)
                .child(icon(svg, theme.text + 5., color))
                .child(word)
        };
        let bar = div()
            .h(px(theme.bar))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(
                button("mic", mic_icon, mic_word, mic_color, self.mic != Device::On).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.toggle_mic();
                        cx.notify();
                    },
                )),
            )
            .child(
                button("camera", camera_icon, camera_word, camera_color, self.camera != Device::On).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.toggle_camera();
                        cx.notify();
                    },
                )),
            )
            .child(
                button("leave", icon::LEAVE, "leave", theme.leave, false)
                    .on_click(cx.listener(|this, _, _, _| this.call.leave())),
            );
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background())
            .font_family(theme.font.clone())
            .font_weight(FontWeight(theme.weight))
            .text_color(theme.ink)
            .text_size(px(theme.text))
            .child(header);
        match theme.bar_at {
            Edge::Top => root.child(bar).child(stage),
            Edge::Bottom => root.child(stage).child(bar),
        }
    }
}

fn icon(data: &[u8], size: f32, color: Rgba) -> Svg {
    svg().data(data).size(px(size)).flex_none().text_color(color)
}

/// Set for a screenshot run: the window stays off screen, so nothing can cover it.
fn hidden() -> bool {
    cfg!(feature = "shot") && std::env::var_os("AEROGEL_SHOT").is_some()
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
            for at in std::env::var("AEROGEL_SHOT_CLICK").unwrap_or_default().split_whitespace() {
                let (at, when) = at.split_once('@').unwrap_or((at, ""));
                let when = when.parse().unwrap_or(after / 2.);
                cx.background_executor().timer(until(when)).await;
                cx.update(|window, cx| {
                    // Clicks land on what was last drawn.
                    window.draw(cx).clear(cx);
                    click(at, window, cx);
                })
                .unwrap();
            }
            cx.background_executor().timer(until(after)).await;
            cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
                save(&path, window);
            })
            .unwrap();
            let burst = std::env::var("AEROGEL_SHOT_BURST").map_or(0, |s| s.parse().unwrap());
            for n in 1..=burst {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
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

/// Clicks at "x,y". AEROGEL_SHOT_CLICK lists clicks as "x,y" or "x,y@seconds"; without a time
/// they come halfway to the shot.
#[cfg(feature = "shot")]
fn click(at: &str, window: &mut Window, cx: &mut App) {
    use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
    let (x, y) = at.split_once(',').unwrap();
    let position = point(px(x.parse().unwrap()), px(y.parse().unwrap()));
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
    window.dispatch_event(PlatformInput::MouseDown(down), cx);
    window.dispatch_event(PlatformInput::MouseUp(up), cx);
}

/// Cover the tile, unless that would crop away more than half the frame (a portrait phone in a
/// landscape tile); then show all of it. Landscape video in any grid cell stays covered.
fn fit(frame: &CVPixelBuffer, tile: Size<Pixels>) -> ObjectFit {
    let source = CVPixelBufferGetWidth(frame) as f32 / CVPixelBufferGetHeight(frame) as f32;
    let cell = f32::from(tile.width / tile.height);
    if (source / cell).max(cell / source) <= 2. {
        ObjectFit::Cover
    } else {
        ObjectFit::Contain
    }
}

fn main() {
    let launched = Instant::now();
    env_logger::init();
    let url = std::env::var("AEROGEL_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let token = std::env::var("AEROGEL_TOKEN").expect("set AEROGEL_TOKEN");
    let key = std::env::var("AEROGEL_KEY").ok();
    let theme = Theme::load(&Theme::path()).unwrap_or_else(|e| {
        eprintln!("theme: {e}");
        Theme::default()
    });

    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            match std::fs::read(theme::FONT_FILE) {
                Ok(font) => cx.text_system().add_fonts(vec![font.into()]).unwrap(),
                Err(e) => eprintln!("font: {e}"),
            }
            // ponytail: read once at launch; observe the workspace if changing it mid-call matters.
            cx.set_reduce_motion(NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion());
            let bounds = Bounds::centered(None, size(px(960.), px(600.)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_background: theme.appearance(),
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
                    cx.new(|cx| {
                        // GPUI stops painting while macOS reports the window covered; logged
                        // so a test that sees no new frames can tell why.
                        cx.observe_window_visibility(window, |_, visibility, _, _| {
                            eprintln!("window {visibility:?}")
                        })
                        .detach();
                        Stage::new(url, token, key, launched, theme, cx)
                    })
                },
            )
            .detach_and_log_err(cx);
            if !hidden() {
                cx.activate(true);
            }
        });
}
