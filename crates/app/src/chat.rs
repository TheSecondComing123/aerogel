//! What people write during a call. It is still here when we come back to the same one.
use std::{time::{Duration, Instant}};

use gpui::{App, Canvas, Context, Div, Entity, FontStyle, FontWeight, HighlightStyle, InteractiveText, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Rgba, ScrollHandle, SharedString, StyledText, UnderlineStyle, Window, canvas, div, prelude::*, px};

mod rich;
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
        let field = cx.new(|cx| Field::new(String::new(), call::LONGEST, cx));
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        Self {
            room: None,
            messages: Vec::new(),
            field,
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
        // Older clients flatten newlines; this one preserves list and paragraph boundaries.
        let text = text.replace('\r', "");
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
    rich::web_url(text).then_some(text)
}

#[derive(Clone, Copy)]
enum Format { Bold, Italic, Code, List, Link }
const FORMATS: [(Format, &[u8], &str); 5] = [
    (Format::Bold, include_bytes!("../icons/text-b-duotone.svg"), "bold (⌘B)"),
    (Format::Italic, include_bytes!("../icons/text-italic-duotone.svg"), "italic (⌘I)"),
    (Format::Code, include_bytes!("../icons/code-duotone.svg"), "code"),
    (Format::List, include_bytes!("../icons/list-bullets-duotone.svg"), "bullet"),
    (Format::Link, include_bytes!("../icons/link-simple-duotone.svg"), "link (⌘K)"),
];
impl Format {
    fn active(self, field: &Field) -> bool {
        match self {
            Self::Bold => field.decorated("**"), Self::Italic => field.decorated("*"),
            Self::Code => field.decorated("`"), Self::List => field.decorated("- "), Self::Link => false,
        }
    }
}
const SEND: &[u8] = include_bytes!("../icons/paper-plane-tilt-duotone.svg");

fn rich_text(i: usize, text: &str, theme: &Theme) -> impl IntoElement + use<> {
    let rich = rich::parse(text);
    let mut highlights = Vec::new();
    let mut code = Vec::new();
    let mut links = Vec::new();
    let mut urls = Vec::new();
    for (range, mark) in rich.marks {
        let style = match mark {
            rich::Mark::Bold => HighlightStyle { font_weight: Some(FontWeight(650.)), ..Default::default() },
            rich::Mark::Italic => HighlightStyle { font_style: Some(FontStyle::Italic), ..Default::default() },
            rich::Mark::Code => {
                code.push((range.clone(), "Menlo".into()));
                HighlightStyle { color: Some(theme.accent.into()), background_color: Some(theme.base.into()), ..Default::default() }
            }
            rich::Mark::Link(url) => {
                links.push(range.clone());
                urls.push(url);
                HighlightStyle { color: Some(theme.accent.into()), underline: Some(UnderlineStyle { color: Some(theme.accent.into()), thickness: px(1.), wavy: false }), ..Default::default() }
            }
        };
        highlights.push((range, style));
    }
    let styled = StyledText::new(rich.text).with_highlights(highlights).with_font_family_overrides(code);
    InteractiveText::new(("rich message", i), styled).on_click(links, move |index, _, cx| {
        if let Some(url) = urls.get(index) { cx.open_url(url); }
    })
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

    fn format_chat(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.field.update(cx, |field, cx| {
            window.focus(&field.focus.clone(), cx);
            match format {
                Format::Bold => field.decorate("**", "**", false, window, cx),
                Format::Italic => field.decorate("*", "*", false, window, cx),
                Format::Code => field.decorate("`", "`", false, window, cx),
                Format::List => field.bullet(window, cx),
                Format::Link => field.decorate("[", "](https://)", true, window, cx),
            }
        });
        cx.notify();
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
                .map(|line| {
                    match &message.math {
                        Some(math) => line.child(math.show(i, width - px(44.), &words, window)),
                        None if address.is_some() => line.child(message.text.clone()),
                        None => line.child(rich_text(i, &message.text, &words)),
                    }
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
        let send = self.state == call::State::Connected && !chat.field.read(cx).text().trim().is_empty();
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
                .key_context("Chat")
                .on_action(cx.listener(|this, _: &field::Submit, _, cx| this.say(cx)))
                .on_action(cx.listener(|this, _: &field::Bold, window, cx| this.format_chat(Format::Bold, window, cx)))
                .on_action(cx.listener(|this, _: &field::Italic, window, cx| this.format_chat(Format::Italic, window, cx)))
                .on_action(cx.listener(|this, _: &field::Link, window, cx| this.format_chat(Format::Link, window, cx)))
                .child(div().flex().items_center().gap(px(8.)).px(px(12.)).py(px(8.)).border_b_1().border_color(Rgba { a: 0.2, ..theme.ink })
                    .child(div().font_weight(FontWeight(650.)).child("chat"))
                    .child(div().flex_1().text_color(theme.quiet).child("everyone"))
                    .child(self.close_button("close chat", "close chat").on_click(cx.listener(|this, _, window, cx| this.toggle_chat(window, cx)))))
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
                        .flex().flex_col().gap(px(8.))
                        .child(div().relative().py(px(3.))
                            .when(empty, |line| line.child(div().absolute().text_color(theme.quiet).child("message everyone")))
                            .child(field(&chat.field, theme.accent, window, cx)))
                        .child(div().flex().items_center().flex_wrap().gap(px(3.))
                            .children(FORMATS.into_iter().map(|(format, svg, tip)| {
                                let active = format.active(chat.field.read(cx));
                                div().id(tip).size(px(26.)).flex_none().rounded(px(4.))
                                    .flex().items_center().justify_center().cursor_pointer()
                                    .bg(if active { theme.accent } else { Rgba { a: 0.1, ..theme.ink } })
                                    .hover(|button| if active { button.opacity(0.9) } else { button.bg(Rgba { a: 0.2, ..theme.ink }) })
                                    .tooltip(crate::tools::tip(tip, theme))
                                    .child(crate::icon(svg, 16., if active { theme.dark } else { theme.ink }))
                                    .on_click(cx.listener(move |this, _, window, cx| this.format_chat(format, window, cx)))
                            }))
                            .child(div().flex_1())
                            .child(div().id("send chat").debug_selector(|| "send chat".into()).flex_none().flex().items_center().gap(px(4.))
                                .px(px(6.)).h(px(26.)).rounded(px(4.))
                                .bg(if send { theme.accent } else { Rgba { a: 0.1, ..theme.ink } })
                                .text_color(if send { theme.dark } else { theme.quiet })
                                .tooltip(crate::tools::tip("send message (enter)", theme))
                                .child(crate::icon(SEND, 16., if send { theme.dark } else { theme.quiet }))
                                .when(width >= px(280.), |button| button.child("send"))
                                .when(send, |button| button.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.say(cx)))))),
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
