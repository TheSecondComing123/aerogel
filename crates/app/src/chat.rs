//! What people write during a call. It is still here when we come back to the same one.
use std::time::{Duration, Instant};

use gpui::{App, Canvas, Context, Div, Entity, FontWeight, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Rgba, ScrollHandle, SharedString, Window, canvas, div, prelude::*, px};

use crate::field::{self, Field, field};
use crate::math::{self, Typeset};
use crate::motion::Fade;
use crate::{Look, Stage, Theme, icon};

const WIDTH: Pixels = px(280.);
const NARROWEST: Pixels = px(200.);
/// What the people keep, however wide the chat is made.
const PEOPLE: Pixels = px(360.);
const SLIDE: Duration = Duration::from_millis(220);
/// More than anyone scrolls back, and a limit on what someone can fill our memory with.
const KEPT: usize = 500;

struct Message {
    /// Who wrote it. None for our own.
    from: Option<String>,
    name: SharedString,
    /// Whose color it has, as `Theme::person` counts.
    tint: usize,
    text: SharedString,
    math: Option<Typeset>,
    /// It didn't get out.
    lost: bool,
}

pub struct Chat {
    /// The room it is from.
    room: Option<String>,
    messages: Vec<Message>,
    field: Entity<Field>,
    open: bool,
    /// As wide as they made it. A small window shows less.
    pub width: Pixels,
    /// While its edge is held: from there to the mouse.
    pulled: Option<Pixels>,
    /// How far the column is in, 0 to 1.
    slide: Fade,
    /// It opened or closed since the stage was last arranged.
    turned: bool,
    /// How many came while it was closed.
    pub unread: usize,
    scroll: ScrollHandle,
}

impl Chat {
    pub fn new(cx: &mut Context<Stage>) -> Self {
        Self {
            room: None,
            messages: Vec::new(),
            field: cx.new(|cx| Field::new(String::new(), call::LONGEST, cx)),
            open: false,
            width: WIDTH,
            pulled: None,
            slide: Fade::still(0.),
            turned: false,
            unread: 0,
            scroll: ScrollHandle::new(),
        }
    }

    /// We are about to enter `room`.
    pub fn enter(&mut self, room: &str, cx: &mut Context<Stage>) {
        if self.room.as_deref() == Some(room) {
            return;
        }
        self.room = Some(room.into());
        self.messages.drain(..).filter_map(|message| message.math).for_each(|math| math.drop(cx));
        // Meant for the people in that call.
        self.field.update(cx, |field, _| field.take());
        self.unread = 0;
    }

    /// Out of the way, once the call is over.
    pub fn shut(&mut self) {
        (self.open, self.pulled, self.slide) = (false, None, Fade::still(0.));
    }

    /// `from` is their id, name and tint.
    pub fn add(&mut self, from: Option<(String, SharedString, usize)>, text: String, lost: bool, theme: &Theme, cx: &mut App) {
        let ours = from.is_none();
        // One line, as in the browser.
        let text = text.replace('\n', " ");
        // Whoever reads back stays where they are.
        let below = self.scroll.max_offset().y + self.scroll.offset().y;
        let (from, name, tint) = from.map_or((None, "you".into(), 0), |(id, name, tint)| (Some(id), name, tint));
        if self.messages.len() == KEPT {
            if let Some(math) = self.messages.remove(0).math {
                math.drop(cx);
            }
        }
        let math = address(&text).is_none().then(|| math::typeset(&text, &theme.chat(), cx)).flatten();
        self.messages.push(Message { from, name, tint, text: text.into(), math, lost });
        self.unread += usize::from(!self.open);
        if ours || below < px(8.) {
            self.scroll.scroll_to_bottom();
        }
    }

    /// Draws every formula again, in the colors and size of `theme`.
    pub fn typeset(&mut self, theme: &Theme, cx: &mut App) {
        for message in &mut self.messages {
            if let Some(old) = message.math.take() {
                old.drop(cx);
                message.math = math::typeset(&message.text, &theme.chat(), cx);
            }
        }
    }

    /// What the stage leaves free for it, in a window this wide.
    pub fn takes(&self, window: Pixels) -> Pixels {
        if self.open { fit(self.width, window) } else { px(0.) }
    }

    /// Space is a letter of theirs. In front of a message it would be dropped anyway.
    pub fn writing(&self, window: &Window, cx: &App) -> bool {
        let field = self.field.read(cx);
        field.focus.is_focused(window) && !field.text().is_empty()
    }

    #[cfg(test)]
    pub fn typed(&self, cx: &App) -> String {
        self.field.read(cx).text().to_string()
    }

    /// All the way in at once.
    #[cfg(test)]
    pub fn still(&mut self, cx: &mut Context<Stage>) {
        self.slide = Fade::still(1.);
        cx.notify();
    }

    pub fn turned(&mut self) -> bool {
        std::mem::take(&mut self.turned)
    }

    pub fn settled(&self, now: Instant) -> bool {
        self.slide.settled(now)
    }
}

/// How many messages wait to be read.
pub fn count(unread: usize, theme: &Theme) -> Div {
    div()
        .flex_none()
        .min_w(px(18.))
        .px(px(5.))
        .rounded(px(4.))
        .bg(theme.ink)
        .text_color(theme.dark)
        .text_size(px(theme.text - 1.))
        .font_weight(FontWeight(600.))
        .text_center()
        .child(if unread > 9 { "9+".into() } else { unread.to_string() })
}

fn fit(width: Pixels, window: Pixels) -> Pixels {
    width.min(window - PEOPLE).max(NARROWEST)
}

/// The address, if a message is one and nothing else.
fn address(text: &str) -> Option<&str> {
    let text = text.trim();
    let web = text.starts_with("https://") || text.starts_with("http://");
    (web && !text.contains(char::is_whitespace)).then_some(text)
}

impl Stage {
    pub fn chat_button(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = if self.chat.open { Look::Open } else { Look::Plain };
        self.short("chat", icon::CHAT, "chat", look, window)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_chat(window, cx)))
    }

    fn toggle_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chat = &mut self.chat;
        chat.open = !chat.open;
        chat.turned = true;
        let to = if chat.open { 1. } else { 0. };
        match cx.reduce_motion() {
            true => chat.slide = Fade::still(to),
            false => chat.slide.go(to, SLIDE, Instant::now()),
        }
        if chat.open {
            chat.unread = 0;
            chat.scroll.scroll_to_bottom();
            window.focus(&chat.field.read(cx).focus.clone(), cx);
        } else {
            window.focus(&self.focus.clone(), cx);
        }
        cx.notify();
    }

    /// Lets the chat's edge follow the mouse, which can leave it and even the window.
    fn follow_edge(&self, cx: &mut Context<Self>) -> Canvas<()> {
        let stage = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let this = stage.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    let right = window.viewport_size().width;
                    let moved = |this: &mut Self, cx: &mut Context<Self>| {
                        let Some(offset) = this.chat.pulled else { return };
                        // Let go where we couldn't see it.
                        if event.pressed_button != Some(MouseButton::Left) {
                            return this.let_go(cx);
                        }
                        this.chat.width = fit(right - event.position.x + offset, right);
                        cx.notify();
                    };
                    if phase.capture() {
                        this.update(cx, moved).ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        stage.update(cx, |this, cx| this.let_go(cx)).ok();
                    }
                });
            },
        )
        .absolute()
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        if self.chat.pulled.take().is_some() {
            self.keep();
            cx.notify();
        }
    }

    fn say(&mut self, cx: &mut Context<Self>) {
        // Rather than lose it: it waits in the field until we are back.
        if self.state != call::State::Connected {
            return;
        }
        let text = self.chat.field.update(cx, |field, cx| {
            cx.notify();
            field.take()
        });
        if !text.trim().is_empty() {
            self.call.say(text.trim().into());
        }
    }

    /// The column at the right of the stage. None while it is closed.
    pub fn column(&self, now: Instant, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (theme, chat) = (&self.theme, &self.chat);
        let slide = chat.slide.at(now);
        if slide == 0. {
            return None;
        }
        let width = fit(chat.width, window.viewport_size().width);
        let words = theme.chat();
        let mut last = None;
        let messages = chat.messages.iter().enumerate().map(|(i, message)| {
            // Said once for all they write in a row.
            let again = last.replace(&message.from) == Some(&message.from);
            let name = message.name.clone();
            let address = address(&message.text).map(String::from);
            let ours = message.from.is_none();
            // Theirs on the left under their name, ours on the right.
            let bubble = div()
                .id(i)
                .max_w_full()
                .px(px(10.))
                .py(px(5.))
                .rounded(px(6.))
                .bg(match ours {
                    true => Rgba { a: 0.24, ..theme.accent },
                    false => Rgba { a: 0.08, ..theme.ink },
                })
                .text_size(px(words.text))
                .when(message.lost, |text| text.text_color(theme.leave))
                .map(|line| match &message.math {
                    Some(math) => line.child(math.show(i, width - px(44.), &words, window)),
                    None => line.child(message.text.clone()),
                })
                .when_some(address, |text, address| {
                    text.text_color(theme.accent).cursor_pointer().on_click(move |_, _, cx| cx.open_url(&address))
                });
            div()
                .px(px(12.))
                .pt(px(if again { 3. } else { 14. }))
                .flex()
                .flex_col()
                .map(|line| if ours { line.items_end() } else { line.items_start() })
                .when(!again && !ours, |line| {
                    line.child(div().max_w_full().mb(px(4.)).truncate().text_color(theme.person(message.tint)).font_weight(FontWeight(600.)).child(name))
                })
                .child(bubble)
                .when(message.lost, |line| line.child(div().text_color(theme.leave).child("didn't send")))
        });
        let empty = chat.field.read(cx).text().is_empty();
        Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(width)
                .right(-width * (1. - slide))
                .flex()
                .flex_col()
                .occlude()
                .on_mouse_down(MouseButton::Left, crate::stay)
                .bg(theme.base)
                .on_action(cx.listener(|this, _: &field::Submit, _, cx| this.say(cx)))
                .child(
                    div()
                        .id("messages")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&chat.scroll)
                        .when(chat.messages.is_empty(), |list| {
                            list.child(div().px(px(12.)).pt(px(14.)).text_color(theme.quiet).child("what you write here goes to everyone in the call."))
                        })
                        .children(messages),
                )
                .child(
                    div()
                        .relative()
                        .m(px(8.))
                        .px(px(9.))
                        .py(px(5.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(Rgba { a: 0.4, ..theme.ink })
                        .text_size(px(words.text))
                        .when(empty, |line| {
                            line.child(div().absolute().text_color(theme.quiet).child("message everyone"))
                        })
                        .child(field(&chat.field, theme.accent, window, cx)),
                )
                .child(
                    div()
                        .id("edge")
                        .debug_selector(|| "edge".into())
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(6.))
                        .cursor_col_resize()
                        .hover(|edge| edge.bg(Rgba { a: 0.12, ..theme.ink }))
                        .when(chat.pulled.is_some(), |edge| edge.bg(Rgba { a: 0.12, ..theme.ink }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, window, _| {
                                let edge = window.viewport_size().width - width;
                                this.chat.pulled = Some(event.position.x - edge);
                            }),
                        ),
                )
                .child(self.follow_edge(cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_room_for_people() {
        assert_eq!(fit(px(300.), px(960.)), px(300.));
        assert_eq!(fit(px(900.), px(960.)), px(600.));
        assert_eq!(fit(px(300.), px(600.)), px(240.));
        assert_eq!(fit(px(10.), px(960.)), NARROWEST);
    }

    #[test]
    fn only_a_whole_address_is_a_link() {
        assert_eq!(address(" https://example.com/a?b "), Some("https://example.com/a?b"));
        assert_eq!(address("see https://example.com"), None);
        assert_eq!(address("https://example.com and"), None);
        assert_eq!(address("file:///etc/passwd"), None);
        assert_eq!(address("aerogel://example.com/r/x"), None);
    }
}
