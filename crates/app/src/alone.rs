//! What we see while nobody else is in the call, and the link to get them here.
use gpui::{Context, FontWeight, IntoElement, MouseButton, div, prelude::*, px};

use crate::{Stage, stay};

impl Stage {
    /// Nobody else is here. Not before we know who is.
    pub fn alone(&self) -> bool {
        self.state == call::State::Connected && self.looked && self.tiles.is_empty()
    }

    /// Says so over our own picture, low enough to leave our face alone.
    pub fn company(&self, opacity: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let title = if self.met { "everyone left" } else { "you're the only one here" };
        let (detail, open) = match self.shut {
            true => ("the call is locked, so nobody new can join.", false),
            false => ("anyone with the link can join, from a browser too.", self.invite.is_some()),
        };
        let words = div()
            .flex()
            .flex_col()
            .child(div().text_size(px(theme.text + 2.)).font_weight(FontWeight(500.)).child(title))
            .child(div().mt(px(2.)).child(detail));
        let copy = div()
            .id("invite")
            .debug_selector(|| "invite".into())
            .relative()
            .flex_none()
            .px(px(14.))
            .py(px(7.))
            .rounded(px(5.))
            .cursor_pointer()
            .bg(theme.accent)
            .text_color(theme.base)
            .font_weight(FontWeight(500.))
            .hover(|button| button.opacity(0.88))
            // As wide as its longest word, so it holds still when it changes.
            .child(div().invisible().child("copy link"))
            .child(
                div().absolute().inset_0().flex().items_center().justify_center().child(match self.copied {
                    Some(_) => "copied",
                    None => "copy link",
                }),
            )
            .on_click(cx.listener(|this, _, _, cx| this.copy_invite(cx)));
        div()
            .absolute()
            .left_0()
            .w(self.room.0.width)
            // Clear of our name.
            .bottom(px(44.))
            .flex()
            .justify_center()
            .opacity(opacity)
            .child(
                div()
                    .debug_selector(|| "alone".into())
                    .on_mouse_down(MouseButton::Left, stay)
                    .flex()
                    .items_center()
                    .gap(px(24.))
                    .pl(px(16.))
                    .pr(px(if open { 12. } else { 16. }))
                    .py(px(12.))
                    .rounded(px(5.))
                    .bg(theme.label)
                    .child(words)
                    .when(open, |panel| panel.child(copy)),
            )
    }
}
