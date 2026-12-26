//! What we are asked before we show our screen, and the button for its sound.
use gpui::{Anchor, Context, FontWeight, IntoElement, Rgba, Stateful, Window, anchored, deferred, div, prelude::*, px};

use crate::theme::Edge;
use crate::{Look, Stage, icon};

impl Stage {
    /// Over the share button.
    pub fn share_panel(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let (spot, corner) = match theme.bar_at {
            Edge::Bottom => (div().top(px(-6.)), Anchor::BottomLeft),
            Edge::Top => (div().bottom(px(-6.)), Anchor::TopLeft),
        };
        let about = "for a video or some music. muting yourself won't mute it.";
        let panel = self
            .panel()
            .w(px(300.))
            .p(px(14.))
            .child(div().text_size(px(theme.text + 2.)).font_weight(FontWeight(600.)).child("show your screen"))
            .child(div().mt(px(2.)).text_color(theme.quiet).child("your mac asks which window or screen next."))
            .child(
                div()
                    .mt(px(12.))
                    .pt(px(6.))
                    .border_t_1()
                    .border_color(Rgba { a: 0.14, ..theme.ink })
                    .child(self.check("share loud", self.share_loud, "send its sound too", |this, on, _, _| this.share_loud = on, cx))
                    // Under the words, not the box.
                    .child(div().ml(px(theme.text + 13.)).text_color(theme.quiet).child(about)),
            )
            .child(self.main_act("choose", "choose what to show").mt(px(12.)).text_center().on_click(cx.listener(|this, _, _, cx| {
                this.asking_share = false;
                // It starts once they have picked something.
                this.call.share(true, this.share_loud);
                cx.notify();
            })));
        let panel = anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(panel);
        spot.absolute().left_0().child(deferred(self.backdrop(window, cx))).child(deferred(panel).priority(1))
    }

    /// Whether others hear what we show.
    pub fn sound_button(&self, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let (svg, look) = match self.share_heard {
            true => (icon::SPEAKER, Look::Plain),
            false => (icon::SPEAKER_OFF, Look::Plain),
        };
        self.button("sound", svg, "sound", look).on_click(cx.listener(|this, _, _, cx| {
            this.share_heard = !this.share_heard;
            this.failed = None;
            this.call.share_sound(this.share_heard);
            cx.notify();
        }))
    }
}
