//! While we share and another app is in front, a small bar over everything: what is there to do
//! about the sharing, without coming back here for it.
use gpui::{
    Bounds, Context, Entity, FontWeight, MouseButton, Pixels, Window, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, div, point, prelude::*, px, size,
};
use objc2_app_kit::NSWindowSharingType;

use crate::bubbles::{loose, ns_window};
use crate::theme::Edge;
use crate::{Stage, hidden};

const HEIGHT: Pixels = px(44.);
/// From the edge of the screen, at first.
const INSET: Pixels = px(16.);
const SHARING: &str = "you're sharing";
const PAUSED: &str = "paused";

pub struct Strip(pub Entity<Stage>);

impl Stage {
    /// Opens it or closes it, if that is due.
    pub fn strip(&mut self, cx: &mut Context<Self>) {
        let calling = matches!(self.state, call::State::Connected | call::State::Reconnecting);
        if !(self.away && self.sharing && calling) || self.strip_closed {
            self.strip_opening = None;
            if let Some(strip) = self.strip.take() {
                cx.defer(move |cx| drop(strip.update(cx, |_, window, _| window.remove_window())));
            }
        } else if self.strip.is_none() && self.strip_opening.is_none() {
            // The window needs the stage, which is busy until this returns.
            self.strip_opening = Some(cx.spawn(async move |stage, cx| {
                let Some(stage) = stage.upgrade() else { return };
                if let Err(e) = open(stage, cx).await {
                    eprintln!("strip: {e}");
                }
            }));
        }
    }
}

async fn open(stage: Entity<Stage>, cx: &mut gpui::AsyncApp) -> gpui::Result<()> {
    let (main, at, edge) = stage.read_with(cx, |stage, _| (stage.window, stage.strip_at, stage.theme.bar_at));
    let Some(main) = main else { return Ok(()) };
    let display = main.update(cx, |_, window, cx| window.display(cx).map(|on| (on.id(), on.visible_bounds())))?;
    let Some((display, room)) = display else { return Ok(()) };
    // It takes the width of what is in it once that is known.
    let size = size(px(420.), HEIGHT);
    // On the side where the bar of the window is.
    let y = match edge {
        Edge::Top => room.top() + INSET + HEIGHT / 2.,
        Edge::Bottom => room.bottom() - INSET - HEIGHT / 2.,
    };
    // The place remembered may be off the edge of another screen.
    let half = point(size.width / 2., size.height / 2.);
    let at = at.map_or(point(room.center().x, y), |at| at.max(&(room.origin + half)).min(&(room.bottom_right() - half)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered_at(at, size))),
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
        // Others came to see the screen, not this. Newer versions of macOS may show it all the same.
        ns_window(window).setSharingType(NSWindowSharingType::None);
        let handle = Window::window_handle(window);
        stage.update(cx, |stage, cx| {
            stage.strip = Some(handle);
            stage.strip_opening = None;
            // The sharing may be over already.
            stage.strip(cx);
        });
        cx.new(|cx| {
            cx.observe(&stage, |_, _, cx| cx.notify()).detach();
            cx.observe_window_bounds(window, |this: &mut Strip, window, cx| {
                let at = window.bounds().center();
                this.0.update(cx, |stage, _| stage.strip_at = Some(at));
            })
            .detach();
            Strip(stage)
        })
    });
    opened.await.map(drop)
}

impl Render for Strip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (buttons, theme, hands, paused) = self.0.update(cx, |stage, cx| {
            let buttons = div()
                .flex()
                .items_center()
                .gap(px(2.))
                // Only the rest of it moves it.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(stage.wiper(false, cx))
                .child(stage.mic_button(cx))
                .child(div().w(stage.mic_slack(window)))
                .child(stage.camera_button(cx))
                .child(stage.pause_button(cx))
                .child(stage.sound_button(cx))
                .child(stage.change_button(cx))
                .child(stage.share_button(None, cx))
                .child(stage.close_button("close bar", "close").debug_selector(|| "close bar".into()).on_click(cx.listener(|stage, _, _, cx| {
                    stage.strip_closed = true;
                    stage.strip(cx);
                })));
            (buttons, stage.theme.clone(), stage.hands().len(), stage.paused)
        });
        // As wide whatever it says, so the bar holds still.
        let wide = div().invisible().h_0().font_weight(FontWeight(600.)).child(SHARING);
        let word = div().font_weight(FontWeight(if hands > 0 { 600. } else { theme.weight })).child(wide);
        let row = div()
            .flex_none()
            .h_full()
            .pl(px(14.))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(12.))
            .whitespace_nowrap()
            .child(match hands {
                0 if paused => word.child(PAUSED),
                0 => word.text_color(theme.quiet).child(SHARING),
                1 => word.child("a hand is up"),
                _ => word.child(format!("{hands} hands up")),
            })
            .child(buttons);
        let root = div()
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
                    window.set_bounds(Bounds::centered_at(now.center(), size(width, HEIGHT)), None);
                }
            })
            .child(row);
        loose(root, &self.0)
    }
}
