//! While another app is in front, the window makes way for a few small pictures in a corner.
use std::time::Duration;

use gpui::{
    App, Bounds, Context, DisplayId, Div, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Rgba, SharedString, Size, Stateful,
    Task,
    Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, point, prelude::*, px, size,
};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSAnimationContext, NSApplication, NSView, NSWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{bubble_policy::{self, Mode, Person}, Device, Stage, hidden, icon};
use crate::theme::CORNER;

/// The line under them, with the two privacy controls.
const LINE: Pixels = px(36.);
/// The question whether the call may be recorded, under that.
const ASKED: Pixels = px(50.);

/// Passing another app on the way to a third shouldn't make anything flicker.
const SETTLED: Duration = Duration::from_millis(150);

pub struct Bubbles {
    pub(super) stage: Entity<Stage>,
}

impl Stage {
    /// Another app came to the front, or ours did.
    pub fn follow_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        // Whoever comes back waits for nothing.
        if self.folded && window.is_window_active() {
            self.away = false;
            self.refold(cx);
        }
        self.looking = Some(cx.spawn_in(window, async move |stage, cx| {
            cx.background_executor().timer(SETTLED).await;
            stage
                .update_in(cx, |stage, window, cx| {
                    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
                    // A question of ours would be left hanging without its window.
                    let asking = ns_window(window).attachedSheet().is_some();
                    stage.away = !app.isActive() && !app.isHidden() && !asking;
                    stage.refold(cx);
                })
                .ok();
        }));
    }

    /// Folds the window into bubbles or back, if that is due.
    pub fn refold(&mut self, cx: &mut Context<Self>) {
        self.strip(cx);
        self.before(cx);
        let calling = matches!(self.state, call::State::Connected | call::State::Reconnecting);
        let fold = self.away && self.folds && !self.unfoldable && calling && !self.tiles.is_empty();
        if fold == self.folded {
            return;
        }
        self.folded = fold;
        // Until a newly opened popup tells us it is visible, its tracks can stay off.
        self.bubbles_covered = fold;
        self.pressed = None;
        self.picker = None;
        self.inviting = false;
        self.asking_share = false;
        self.tape.picking = false;
        self.tape.open = false;
        self.reacting = false;
        self.asked = None;
        self.grab = None;
        self.watch();
        self.call.watch_shares(!fold && !self.covered);
        cx.notify();
        let stage = cx.entity();
        // Drawing the new window needs the stage, which is busy until this returns.
        cx.defer(move |cx| settle(stage, cx));
    }

    /// People with a bubble, in order.
    fn bubbled(&self) -> impl Iterator<Item = &crate::Tile> {
        self.bubbled.iter().filter_map(|id| self.tiles.iter().find(|tile| tile.id == *id))
    }

    pub fn choose_bubbles(&mut self) {
        self.bubble_pin.take_if(|id| !self.tiles.iter().any(|tile| tile.id == *id));
        let people: Vec<_> = self.tiles.iter().map(|tile| Person {
            id: &tile.id, spoke: tile.spoke, hand: tile.hand,
            pinned: self.bubble_pin.as_ref() == Some(&tile.id),
        }).collect();
        self.bubbled = bubble_policy::who(std::mem::take(&mut self.bubbled), &people, self.bubble_mode);
    }

    /// What the line under the bubbles says beside our microphone, if anything.
    fn line(&self) -> Option<String> {
        if let Some(words) = self.dot_words() {
            return Some(words);
        }
        let more = self.tiles.len().saturating_sub(self.bubble_mode.count());
        if self.state == call::State::Reconnecting {
            Some("reconnecting".into())
        } else if let Some(waiting) = self.queue_words() {
            Some(waiting)
        } else if let hands @ [first, ..] = &self.hands()[..] {
            Some(if hands.len() > 1 { format!("{} hands up", hands.len()) } else { format!("hand up: {first}") })
        } else if let Some(share) = self.shares.first() {
            Some(format!("{} is sharing", share.name))
        } else {
            (more > 0).then(|| format!("+{more} more"))
        }
    }

    /// Quiet, direct controls: changing a device must not activate the main window.
    fn small_control(&self, stage: &Entity<Self>, id: &'static str, svg: &[u8], word: &'static str, on: bool) -> Stateful<Div> {
        let theme = &self.theme;
        let color = if on { theme.ink } else { theme.leave };
        let stage = stage.clone();
        div()
            .id(id)
            .debug_selector(|| id.into())
            .flex_none()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(CORNER))
            .hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink }))
            .active(|button| button.bg(Rgba { a: 0.16, ..theme.ink }))
            .child(icon(svg, theme.icon(), color))
            .tooltip(crate::tools::tip(word, theme))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                stage.update(cx, |stage, _| stage.pressed = None);
                cx.stop_propagation();
            })
    }

    fn small_mic(&self, stage: &Entity<Self>) -> Stateful<Div> {
        let on = self.mic == Device::On;
        let word = match self.mic {
            Device::On => "mute",
            Device::Off => "unmute",
            Device::Unavailable => "no mic",
        };
        let stage = stage.clone();
        self.small_control(&stage, "small mic", if on { icon::MIC } else { icon::MIC_OFF }, word, on)
            .on_click(move |_, _, cx| {
                stage.update(cx, |stage, cx| {
                    stage.toggle_mic();
                    cx.notify();
                });
            })
    }

    fn small_camera(&self, stage: &Entity<Self>) -> Stateful<Div> {
        let on = self.camera == Device::On;
        let word = match self.camera {
            Device::On => "stop camera",
            Device::Off => "start camera",
            Device::Unavailable => "no camera",
        };
        let stage = stage.clone();
        self.small_control(&stage, "small camera", if on { icon::CAMERA } else { icon::CAMERA_OFF }, word, on)
            .on_click(move |_, _, cx| {
                stage.update(cx, |stage, cx| {
                    stage.toggle_camera();
                    cx.notify();
                });
            })
    }

    fn bubble_modes(&self, stage: &Entity<Self>) -> Div {
        let theme = &self.theme;
        [
            (Mode::Compact, "bubbles compact", "1", "one speaker"),
            (Mode::Comfortable, "bubbles comfortable", "2", "two larger pictures"),
            (Mode::Expanded, "bubbles expanded", "4", "four pictures"),
        ].into_iter().fold(div().flex().items_center().gap(px(2.)), |row, (mode, id, label, tip)| {
            let current = self.bubble_mode == mode;
            let down = stage.clone();
            let stage = stage.clone();
            row.child(div()
                .id(id).debug_selector(|| id.into())
                .size(px(24.)).line_height(px(24.))
                .flex_none().flex().items_center().justify_center()
                .rounded(px(CORNER))
                .text_color(if current { theme.dark } else { theme.quiet })
                .when(current, |button| button.bg(theme.ink))
                .when(!current, |button| button.hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })))
                .child(label).tooltip(crate::tools::tip(tip, theme))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    down.update(cx, |stage, _| stage.pressed = None);
                    cx.stop_propagation();
                })
                .on_click(move |_, _, cx| stage.update(cx, |stage, cx| {
                    stage.bubble_mode = mode;
                    stage.watch();
                    cx.notify();
                })))
        })
    }

    fn bubble_pin(&self, tile: &crate::Tile, stage: &Entity<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let pinned = self.bubble_pin.as_ref() == Some(&tile.id);
        let down = stage.clone();
        let stage = stage.clone();
        let id = tile.id.clone();
        let name = SharedString::from(format!("pin bubble {id}"));
        div().id(name.clone()).debug_selector(|| name.to_string())
            .absolute().top(px(5.)).right(px(5.))
            .size(px(28.)).flex().items_center().justify_center()
            .rounded(px(CORNER)).bg(if pinned { theme.ink } else { theme.label })
            .hover(|pin| pin.opacity(0.85))
            .child(icon(icon::PIN, theme.icon_large(), if pinned { theme.dark } else { theme.ink }))
            .tooltip(crate::tools::tip(if pinned { "unpin person" } else { "keep this person in bubbles" }, theme))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                down.update(cx, |stage, _| stage.pressed = None);
                cx.stop_propagation();
            })
            .on_click(move |_, _, cx| stage.update(cx, |stage, cx| {
                stage.bubble_pin = (stage.bubble_pin.as_ref() != Some(&id)).then(|| id.clone());
                stage.watch();
                cx.notify();
            }))
    }

    fn stack(&self, room: Option<Bounds<Pixels>>) -> (Size<Pixels>, Size<Pixels>) {
        let gap = px(self.theme.gap);
        let count = self.bubbled().count().max(1);
        let room = room.map(|room| (room.size.width.into(), room.size.height.into()));
        let under = if self.small_question().is_some() { LINE + ASKED } else { LINE };
        let width = px(bubble_policy::tile_width(self.bubble_mode, count, gap.into(), under.into(), room));
        let bubble = size(width, width * (9. / 16.));
        let n = count as f32;
        (bubble, size(width, bubble.height * n + gap * (n - 1.) + under))
    }
}

/// Makes the windows match `Stage::folded`.
fn settle(stage: Entity<Stage>, cx: &mut App) {
    let (folded, main) = stage.read_with(cx, |stage, _| (stage.folded, stage.window));
    let Some(main) = main else { return };
    let old = stage.update(cx, |stage, _| {
        if !folded {
            // Not open yet, it never will be.
            stage.opening = None;
        }
        stage.bubbles.take_if(|_| !folded)
    });
    if let Some(bubbles) = old {
        bubbles.update(cx, |_, window, _| window.remove_window()).ok();
    }
    let display = main.update(cx, |_, window, cx| {
        let display = window.display(cx).or_else(|| cx.primary_display())
            .map(|display| (display.id(), display.visible_bounds()));
        show(window, !folded || display.is_none(), if folded { 0.15 } else { 0. });
        display
    });
    let Ok(Some((display, room))) = display else {
        if folded {
            // No display for the popup: leave the main window available rather than hiding both.
            stage.update(cx, |stage, cx| {
                stage.unfoldable = true;
                stage.refold(cx);
            });
        }
        return;
    };
    let waiting = stage.read_with(cx, |stage, _| stage.bubbles.is_none() && stage.opening.is_none());
    if folded && waiting {
        let opened = open(&stage, display, room, cx);
        let opening = stage.update(cx, |_, cx| {
            cx.spawn(async move |stage, cx| {
                if let Err(e) = opened.await {
                    eprintln!("bubbles: {e}");
                    // Better the window than nothing.
                    stage
                        .update(cx, |stage, cx| {
                            stage.unfoldable = true;
                            stage.refold(cx);
                        })
                        .ok();
                }
            })
        });
        stage.update(cx, |stage, _| stage.opening = Some(opening));
    }
}

fn open(
    stage: &Entity<Stage>,
    display: DisplayId,
    room: Bounds<Pixels>,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<Bubbles>>> {
    let (size, corner, background) = stage.read_with(cx, |stage, _| {
        (stage.stack(Some(room)).1, stage.bubbles_at, stage.theme.appearance())
    });
    // By the bottom right, so that they stay put however many there are.
    // The place remembered may be off the edge of another screen.
    let inset = px(bubble_policy::INSET);
    let last = room.bottom_right() - point(inset, inset);
    let bounds = keep_in(room, size, corner.unwrap_or(last));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: background,
        display_id: Some(display),
        kind: WindowKind::PopUp,
        titlebar: None,
        focus: false,
        show: !hidden(),
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let stage = stage.clone();
    cx.open_window(options, move |window, cx| {
        let native = ns_window(window);
        native.setAlphaValue(0.);
        let handle = Window::window_handle(window);
        let current = stage.update(cx, |stage, _| {
            if !stage.folded || stage.bubbles.is_some() {
                return false;
            }
            stage.bubbles = Some(handle);
            true
        });
        if current {
            follow_visibility(&stage, window);
            show(window, true, 0.15);
            stage.update(cx, |stage, _| {
                stage.bubbles_covered = !window.is_visible();
                stage.watch();
            });
        } else {
            // App switched again while the asynchronous popup was opening.
            cx.defer(move |cx| drop(handle.update(cx, |_, window, _| window.remove_window())));
        }
        cx.new(|cx| {
            cx.observe(&stage, |_, _, cx| cx.notify()).detach();
            cx.observe_window_bounds(window, move |this: &mut Bubbles, window, cx| {
                // Remembers where they were dragged.
                let corner = window.bounds().bottom_right();
                this.stage.update(cx, |stage, _| {
                    if stage.bubbles == Some(handle) {
                        stage.bubbles_at = Some(corner);
                    }
                });
            })
            .detach();
            Bubbles { stage }
        })
    })
}

/// Subscribe to the popup's actual visibility, not the main window's.
pub(super) fn follow_visibility(stage: &Entity<Stage>, window: &Window) {
    let handle = window.window_handle();
    let watching = stage.downgrade();
    window.observe_window_visibility(move |visibility, _, cx| {
        watching.update(cx, |stage, _| {
            // An outgoing popup can still notify us as it closes.
            if stage.folded && stage.bubbles == Some(handle) {
                stage.bubbles_covered = !visibility.is_visible();
                stage.watch();
            }
        }).ok();
    }).detach();
}

/// Clamp the stack to the display's usable area when it gets taller.
fn keep_in(room: Bounds<Pixels>, size: Size<Pixels>, corner: Point<Pixels>) -> Bounds<Pixels> {
    let axis = |start: Pixels, end: Pixels, length: Pixels, at: Pixels| px(bubble_policy::keep_axis(
        start.into(), end.into(), length.into(), at.into(),
    ));
    let at = point(
        axis(room.left(), room.right(), size.width, corner.x),
        axis(room.top(), room.bottom(), size.height, corner.y),
    );
    Bounds::new(at - point(size.width, size.height), size)
}

/// Fades a window in or out over `seconds`. Faded out it lets clicks through, but stays the app's
/// window, so that switching back to the app finds it.
fn show(window: &Window, on: bool, seconds: f64) {
    let window = ns_window(window);
    window.setIgnoresMouseEvents(!on);
    NSAnimationContext::beginGrouping();
    NSAnimationContext::currentContext().setDuration(seconds);
    let animator: Retained<NSWindow> = unsafe { msg_send![&window, animator] };
    animator.setAlphaValue(if on { 1. } else { 0. });
    NSAnimationContext::endGrouping();
}

pub fn ns_window(window: &Window) -> Retained<NSWindow> {
    let handle = HasWindowHandle::window_handle(window).unwrap().as_raw();
    let RawWindowHandle::AppKit(handle) = handle else { unreachable!("this is a Mac app") };
    // SAFETY: the view lives as long as its window, which `window` borrows.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window().expect("GPUI's view is always in a window")
}

impl Render for Bubbles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stage = self.stage.read(cx);
        let theme = &stage.theme;
        let room = window.display(cx).or_else(|| cx.primary_display()).map(|display| display.visible_bounds());
        let (bubble, stack) = stage.stack(room);
        let now = window.bounds();
        let corner = now.bottom_right();
        if now.size != stack {
            let bounds = room.map(|room| keep_in(room, stack, corner))
                .unwrap_or_else(|| Bounds::new(corner - point(stack.width, stack.height), stack));
            window.set_bounds(bounds, None);
        }
        let step = bubble.height + px(theme.gap);
        let tiles: Vec<_> = stage.bubbled().enumerate().map(|(i, tile)| {
            stage.draw(tile, Bounds::new(point(px(0.), step * i as f32), bubble), false)
                .child(stage.bubble_pin(tile, &self.stage))
        }).collect();
        let unread = stage.chat.unread;
        let asked = stage.small_question();
        let line = div()
            .absolute()
            .bottom(if asked.is_some() { ASKED } else { px(0.) })
            .h(LINE)
            .w_full()
            .pr(px(8.))
            .flex()
            .items_center()
            .pl(px(2.))
            .gap(px(2.))
            .text_color(theme.quiet)
            .child(stage.small_mic(&self.stage))
            .child(stage.small_camera(&self.stage))
            .child(stage.bubble_modes(&self.stage))
            .children(stage.dot_words().map(|_| stage.dot(8.).mx(px(4.))))
            .child(div().id("bubble status").flex_1().min_w_0().truncate()
                .child(stage.line().unwrap_or_else(|| "open call".into()))
                .tooltip(crate::tools::tip("return to call", theme)))
            .when(unread > 0, |line| {
                line.child(icon(icon::CHAT, theme.icon(), theme.ink)).child(crate::chat::count(unread, theme))
            });
        let root = div()
            .size_full()
            .relative()
            .bg(theme.base)
            .font_family(theme.font.clone())
            .text_size(px(theme.text))
            .text_color(theme.ink)
            .cursor_pointer()
            .children(tiles)
            .child(line)
            .children(asked.map(|(title, about)| {
                div()
                    .debug_selector(|| "small question".into())
                    .absolute()
                    .bottom_0()
                    .w_full()
                    .h(ASKED)
                    .px(px(10.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .border_t_1()
                    .border_color(Rgba { a: 0.14, ..theme.ink })
                    .child(div().truncate().font_weight(gpui::FontWeight(600.)).child(title))
                    .child(div().truncate().text_color(theme.quiet).child(about))
            }));
        loose(root, &self.stage)
    }
}

/// What fills a small window of ours: dragging it moves the window, and a click brings the app back.
pub fn loose(root: Div, stage: &Entity<Stage>) -> Div {
    let (down, moved, up) = (stage.clone(), stage.clone(), stage.clone());
    root.on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
        down.update(cx, |stage, _| stage.pressed = Some(event.position));
    })
    .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
        let far = moved.read(cx).pressed.is_some_and(|from| (event.position - from).magnitude() > 4.);
        if far && event.pressed_button == Some(MouseButton::Left) {
            moved.update(cx, |stage, _| stage.pressed = None);
            // Returns once it is let go.
            window.start_window_move();
        }
    })
    .on_mouse_up(MouseButton::Left, move |_, _, cx| {
        let (pressed, main) = up.update(cx, |stage, _| (stage.pressed.take(), stage.window));
        if pressed.is_some() {
            cx.activate(true);
            cx.defer(move |cx| {
                main.map(|main| main.update(cx, |_, window, _| window.activate_window()));
            });
        }
    })
}
