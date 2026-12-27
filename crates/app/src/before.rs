//! Before a call: while we are in another app and someone waits at our own link, small blocks
//! gather at the edge of the screen. The server only says how many are there, so they have no names.
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Bounds, Context, Entity, MouseButton, Pixels, Point, Window, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, div, ease_out_quint, point, prelude::*, px, size,
};
use objc2_app_kit::NSWindowSharingType;

use crate::bubbles::ns_window;
use crate::{Stage, ended, hidden};

/// More than this many are only in the words.
const MOST: usize = 5;
const HEIGHT: Pixels = px(48.);
/// From the edges of the screen.
const INSET: Pixels = px(16.);

pub struct Before(pub Entity<Stage>);

impl Stage {
    /// How many are at our link, where we wait for nobody.
    pub fn waiting(&self) -> usize {
        let idle = self.home && self.state == call::State::Waiting;
        self.crowd.filter(|_| idle).map_or(0, |crowd| if crowd.waits { crowd.waiting } else { crowd.here })
    }

    /// Asks again, also while another app is in front.
    pub fn look_for_company(&self) {
        if let Some(link) = self.invite.as_ref().filter(|_| self.waits && self.home) {
            self.call.look(link.site(), link.room.clone(), link.secret.clone());
        }
    }

    /// Opens it or closes it, if that is due.
    pub fn before(&mut self, cx: &mut Context<Self>) {
        let waiting = self.waiting();
        // Closed, it stays away until someone new comes to an empty call.
        if waiting == 0 {
            self.before_closed = false;
        }
        if !(waiting > 0 && self.waits && self.away) || self.before_closed {
            self.before_opening = None;
            if let Some(before) = self.before.take() {
                cx.defer(move |cx| drop(before.update(cx, |_, window, _| window.remove_window())));
            }
        } else if self.before.is_none() && self.before_opening.is_none() {
            // The window needs the stage, which is busy until this returns.
            self.before_opening = Some(cx.spawn(async move |stage, cx| {
                let Some(stage) = stage.upgrade() else { return };
                if let Err(e) = open(stage, cx).await {
                    eprintln!("before: {e}");
                }
            }));
        }
    }
}

async fn open(stage: Entity<Stage>, cx: &mut gpui::AsyncApp) -> gpui::Result<()> {
    let Some(main) = stage.read_with(cx, |stage, _| stage.window) else { return Ok(()) };
    // Our window may be on no screen by now.
    let display = main.update(cx, |_, window, cx| window.display(cx).or_else(|| cx.primary_display()).map(|on| (on.id(), on.visible_bounds())))?;
    let Some((display, room)) = display else { return Ok(()) };
    // It takes the width of what is in it once that is known, and keeps its right edge.
    let size = size(px(240.), HEIGHT);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(room.top_right() + point(-INSET - size.width, INSET), size))),
        window_background: WindowBackgroundAppearance::Opaque,
        display_id: Some(display),
        kind: WindowKind::PopUp,
        titlebar: None,
        focus: false,
        show: !hidden(),
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        // Not for whoever we show our screen to in some other app.
        ns_window(window).setSharingType(NSWindowSharingType::None);
        let handle = Window::window_handle(window);
        stage.update(cx, |stage, cx| {
            stage.before = Some(handle);
            stage.before_opening = None;
            // They may have left already.
            stage.before(cx);
        });
        cx.new(|cx| {
            cx.observe(&stage, |_, _, cx| cx.notify()).detach();
            Before(stage)
        })
    });
    opened.await.map(drop)
}

impl Render for Before {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let still = cx.reduce_motion();
        let (row, theme) = self.0.update(cx, |stage, cx| {
            let theme = &stage.theme;
            let waiting = stage.waiting();
            let blocks = (0..waiting.min(MOST)).map(|i| {
                // Ours is the first color.
                let block = ended::person(theme.person(i + 1), false, 22., Point::default());
                let gather = Animation::new(Duration::from_millis(if still { 0 } else { 500 })).with_easing(ease_out_quint());
                block.with_animation(("block", i), gather, |block, come| block.opacity(come).ml(px(24. * (1. - come))))
            });
            let words = match waiting {
                1 => "someone is at your link".into(),
                n => format!("{n} people are at your link"),
            };
            let close = stage
                .close_button("close before", "not now")
                .debug_selector(|| "close before".into())
                // Only the rest of it joins.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|stage, _, _, cx| {
                    stage.before_closed = true;
                    stage.before(cx);
                }));
            let row = div()
                .flex_none()
                .h_full()
                .pl(px(14.))
                .pr(px(6.))
                .flex()
                .items_center()
                .gap(px(12.))
                .whitespace_nowrap()
                .child(div().flex().items_end().gap(px(3.)).children(blocks))
                .child(div().debug_selector(|| "before".into()).child(words))
                .child(close);
            (row, theme.clone())
        });
        let stage = self.0.clone();
        div()
            .size_full()
            .flex()
            .bg(theme.base)
            .font_family(theme.font.clone())
            .text_size(px(theme.text))
            .text_color(theme.ink)
            .cursor_pointer()
            .on_children_prepainted(|rows, window, _| {
                let (now, width) = (window.bounds(), rows[0].size.width.ceil());
                if now.size.width != width {
                    window.set_bounds(Bounds::new(now.top_right() - point(width, px(0.)), size(width, HEIGHT)), None);
                }
            })
            // To the door of it, where the camera can be looked at first.
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                let stage = stage.clone();
                cx.activate(true);
                cx.defer(move |cx| {
                    let Some(main) = stage.read(cx).window else { return };
                    drop(main.update(cx, |_, window, cx| {
                        window.activate_window();
                        stage.update(cx, |stage, cx| {
                            stage.away = false;
                            if let Some(link) = stage.invite.clone() {
                                let fresh = link.secret.is_some();
                                stage.wait_at(link, fresh, window, cx);
                            } else {
                                stage.go_home(window, cx);
                            }
                            stage.before(cx);
                        });
                    }));
                });
            })
            .child(row)
    }
}
