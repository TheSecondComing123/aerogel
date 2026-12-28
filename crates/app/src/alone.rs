//! What we see while nobody else is in the call, and the link to get them here.
use gpui::{Context, Div, ElementId, FontWeight, IntoElement, MouseButton, Rgba, Stateful, div, prelude::*, px};

use crate::tools::tip;
use crate::theme::CORNER;
use crate::{Stage, icon, stay};

impl Stage {
    /// Nobody else is here, and we want to be told. Not before we know who is, nor under what
    /// a button of the bar opened, or when someone waits to come in.
    pub fn alone(&self) -> bool {
        self.state == call::State::Connected && self.looked && self.tiles.is_empty() && !self.alone_closed && !self.listing() && self.queue.is_empty()
    }

    /// Something a button of the bar opened is over the picture.
    fn listing(&self) -> bool {
        self.picker.is_some() || self.inviting || self.asking_share || self.tape.picking || self.tape.open || self.reacting || self.missing
    }

    /// Says so over our own picture, low enough to leave our face alone.
    pub fn company(&self, opacity: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let title = if self.met { "everyone left" } else { "you're the only one here" };
        let (detail, open) = match self.shut {
            true => ("the call is locked, so nobody new can join.", false),
            false => ("send someone the link. it opens in a browser too.", self.invite.is_some()),
        };
        let words = div()
            .flex()
            .flex_col()
            .child(div().text_size(px(theme.head())).font_weight(FontWeight(500.)).child(title))
            .child(div().mt(px(2.)).child(detail));
        let copy = div()
            .id("copy")
            .debug_selector(|| "copy".into())
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(CORNER))
            .cursor_pointer()
            .bg(theme.ink)
            .text_color(theme.dark)
            .font_weight(FontWeight(650.))
            .hover(|button| button.opacity(0.88)).active(|button| button.opacity(0.76))
            .child(self.copy_icon(theme.dark))
            .child(
                // As wide as with its longer word.
                div()
                    .relative()
                    .child(div().invisible().child("copy link"))
                    .child(div().absolute().top_0().left_0().child(if self.copied.is_some() { "copied" } else { "copy link" })),
            )
            .on_click(cx.listener(|this, _, _, cx| this.copy_invite(cx)));
        let close = self.close_button("close alone", "close").debug_selector(|| "close alone".into()).on_click(cx.listener(|this, _, _, cx| {
            this.alone_closed = true;
            cx.notify();
        }));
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
                    .pr(px(8.))
                    .py(px(12.))
                    .rounded(px(CORNER))
                    .bg(theme.label)
                    .child(words)
                    .child(div().flex().items_center().gap(px(4.)).when(open, |buttons| buttons.child(copy)).child(close)),
            )
    }

    pub fn close_button(&self, id: impl Into<ElementId>, word: &'static str) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .flex_none()
            .p(theme.px(8.))
            .rounded(theme.px(CORNER))
            .cursor_pointer()
            .hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })).active(|button| button.bg(Rgba { a: 0.16, ..theme.ink }))
            .tooltip(tip(word, theme))
            .child(icon(icon::CLOSE, theme.icon(), theme.ink))
    }
}
