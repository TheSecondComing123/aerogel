//! While another app is in front, the window makes way for a few small pictures in a corner.
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, DisplayId, Div, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Rgba, Size, Stateful,
    Task,
    Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, point, prelude::*, px, size,
};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSApplication, NSView, NSWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::{Device, Stage, hidden, icon};

/// More would be another window in the way.
const MOST: usize = 4;
const BUBBLE: Size<Pixels> = size(px(160.), px(90.));
/// The line under them, with our microphone.
const LINE: Pixels = px(24.);
/// From the edges of the screen, at first.
const INSET: Pixels = px(16.);

/// Passing another app on the way to a third shouldn't make anything flicker.
const SETTLED: Duration = Duration::from_millis(150);

/// Who gets a bubble. A newcomer takes the place of whoever spoke longest ago, and nobody else
/// moves. `people` are ids and when they last spoke.
fn who(mut now: Vec<String>, people: &[(String, Option<Instant>)]) -> Vec<String> {
    let spoke = |id: &String| people.iter().find(|(other, _)| other == id).and_then(|(_, at)| *at);
    now.retain(|id| people.iter().any(|(other, _)| other == id));
    let mut waiting: Vec<_> = people.iter().filter(|(id, _)| !now.contains(id)).collect();
    // Stable, so that those who never spoke stay in the order they came.
    waiting.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    for (id, at) in waiting {
        if now.len() < MOST {
            now.push(id.clone());
            continue;
        }
        let quietest = now.iter_mut().min_by_key(|id| spoke(id)).unwrap();
        if *at > spoke(quietest) {
            *quietest = id.clone();
        }
    }
    now
}

pub struct Bubbles {
    stage: Entity<Stage>,
}

impl Stage {
    /// Another app came to the front, or ours did.
    pub fn follow_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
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
        let fold = self.away && self.folds && calling && !self.tiles.is_empty();
        if fold == self.folded {
            return;
        }
        self.folded = fold;
        self.picker = None;
        self.inviting = false;
        self.reacting = false;
        self.asked = None;
        self.grab = None;
        self.watch();
        self.call.watch_shares(!fold);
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
        let people: Vec<_> = self.tiles.iter().map(|tile| (tile.id.clone(), tile.spoke)).collect();
        self.bubbled = who(std::mem::take(&mut self.bubbled), &people);
    }

    /// What the line under the bubbles says beside our microphone, if anything.
    fn line(&self) -> Option<String> {
        let more = self.tiles.len().saturating_sub(MOST);
        if self.state == call::State::Reconnecting {
            Some("reconnecting".into())
        } else if let hands @ [first, ..] = &self.hands()[..] {
            Some(if hands.len() > 1 { format!("{} hands up", hands.len()) } else { format!("hand up: {first}") })
        } else if let Some(share) = self.shares.first() {
            Some(format!("{} is sharing", share.name))
        } else {
            (more > 0).then(|| format!("+{more} more"))
        }
    }

    /// Our microphone, to turn it off or on without going back to the call.
    fn small_mic(&self, stage: &Entity<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let on = self.mic == Device::On;
        let (word, color) = match self.mic {
            Device::On => ("mute", theme.ink),
            Device::Off => ("you're muted", theme.leave),
            Device::Unavailable => ("no mic", theme.leave),
        };
        let stage = stage.clone();
        div()
            .id("small mic")
            .debug_selector(|| "small mic".into())
            .flex_none()
            .h_full()
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(5.))
            .text_color(color)
            .hover(|mic| mic.bg(Rgba { a: 0.08, ..theme.ink })).active(|mic| mic.bg(Rgba { a: 0.16, ..theme.ink }))
            .child(icon(if on { icon::MIC } else { icon::MIC_OFF_SMALL }, theme.text + if on { 3. } else { 0. }, color))
            // Beside something else it has to do with its picture.
            .when(self.line().is_none() || self.mic == Device::Off, |mic| mic.child(word))
            // Only the rest moves the bubbles, or leads back.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| {
                stage.update(cx, |stage, cx| {
                    stage.toggle_mic();
                    cx.notify();
                })
            })
    }

    fn stack(&self) -> Size<Pixels> {
        let gap = px(self.theme.gap);
        let n = self.bubbled().count().max(1) as f32;
        size(BUBBLE.width, BUBBLE.height * n + gap * (n - 1.) + LINE)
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
        show(window, !folded);
        window.display(cx).map(|display| (display.id(), display.visible_bounds()))
    });
    let Ok(Some((display, room))) = display else { return };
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
                            stage.folds = false;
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
        (stage.stack(), stage.bubbles_at, stage.theme.appearance())
    });
    // By the bottom right, so that they stay put however many there are.
    // The place remembered may be off the edge of another screen.
    let last = room.bottom_right() - point(INSET, INSET);
    let corner = corner.map_or(last, |at| at.min(&last).max(&(room.origin + point(size.width, size.height))));
    let bounds = Bounds::new(corner - point(size.width, size.height), size);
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
        show(window, true);
        let handle = Window::window_handle(window);
        stage.update(cx, |stage, _| stage.bubbles = Some(handle));
        cx.new(|cx| {
            cx.observe(&stage, |_, _, cx| cx.notify()).detach();
            cx.observe_window_bounds(window, |this: &mut Bubbles, window, cx| {
                // Remembers where they were dragged.
                let corner = window.bounds().bottom_right();
                this.stage.update(cx, |stage, _| stage.bubbles_at = Some(corner));
            })
            .detach();
            Bubbles { stage }
        })
    })
}

/// Fades a window in or out. Faded out it lets clicks through, but stays the app's window, so
/// that switching back to the app finds it.
fn show(window: &Window, on: bool) {
    let window = ns_window(window);
    window.setIgnoresMouseEvents(!on);
    let animator: Retained<NSWindow> = unsafe { msg_send![&window, animator] };
    animator.setAlphaValue(if on { 1. } else { 0. });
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
        let stack = stage.stack();
        let now = window.bounds();
        let corner = now.bottom_right();
        if now.size != stack {
            window.set_bounds(Bounds::new(corner - point(stack.width, stack.height), stack), None);
        }
        let step = BUBBLE.height + px(theme.gap);
        let tiles: Vec<_> = stage.bubbled().enumerate().map(|(i, tile)| {
            stage.draw(tile, Bounds::new(point(px(0.), step * i as f32), BUBBLE), false)
        }).collect();
        let unread = stage.chat.unread;
        let line = div()
            .absolute()
            .bottom_0()
            .h(LINE)
            .w_full()
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(5.))
            .text_color(theme.quiet)
            .child(stage.small_mic(&self.stage))
            .child(div().flex_1().min_w_0().truncate().children(stage.line()))
            .when(unread > 0, |line| {
                line.child(icon(icon::CHAT, theme.text + 3., theme.ink)).child(crate::chat::count(unread, theme))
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
            .child(line);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newcomers_take_the_place_of_the_quietest() {
        let start = Instant::now();
        let at = |second| Some(start + Duration::from_secs(second));
        let ids = |text: &str| text.split_terminator("").skip(1).map(String::from).collect::<Vec<_>>();
        let people = |spoke: &[(&str, Option<Instant>)]| {
            spoke.iter().map(|(id, at)| (id.to_string(), *at)).collect::<Vec<_>>()
        };
        let quiet = people(&[("a", None), ("b", None), ("c", None), ("d", None), ("e", None)]);
        assert_eq!(who(Vec::new(), &quiet), ids("abcd"));
        // e speaks, and b was quiet for longest.
        let talking = people(&[("a", at(3)), ("b", at(1)), ("c", at(2)), ("d", at(4)), ("e", at(5))]);
        assert_eq!(who(ids("abcd"), &talking), ids("aecd"));
        // Nothing changes until someone without a bubble speaks.
        assert_eq!(who(ids("aecd"), &talking), ids("aecd"));
        // c left.
        let fewer = people(&[("a", at(3)), ("b", at(1)), ("d", at(4)), ("e", at(5))]);
        assert_eq!(who(ids("aecd"), &fewer), ids("aedb"));
    }
}
