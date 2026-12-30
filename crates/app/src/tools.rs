//! What to draw with, under a shared screen.
use call::Tool;
use gpui::{
    Anchor, AnyView, App, Context, Div, IntoElement, Keystroke, Modifiers, MouseButton, Rgba, SharedString, Stateful, Window, anchored,
    deferred, div, prelude::*, px, relative, rgb,
};

use crate::draw::COLORS;
use crate::keys::{KEYS, Key};
use crate::theme::{CORNER, Edge, HIGH, HIGH_LARGE, Theme};
use crate::{Stage, icon, keys, stay};

/// Besides the pen and the laser, which are always in the bar.
const OTHERS: [(Tool, &str, &[u8]); 5] = [
    (Tool::Marker, "highlighter", icon::MARKER),
    (Tool::Arrow, "arrow", icon::ARROW),
    (Tool::Box, "box", icon::BOX),
    (Tool::Text, "text", icon::TEXT),
    (Tool::Eraser, "eraser", icon::ERASER),
];

/// Says what a button without a word does.
struct Tip(SharedString, Theme);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Self(words, theme) = self;
        div()
            .px(px(7.))
            .py(px(3.))
            .rounded(px(CORNER))
            .bg(theme.base)
            .border_1()
            .border_color(Rgba { a: 0.14, ..theme.ink })
            .font_family(theme.font.clone())
            .text_size(px(theme.small()))
            .text_color(theme.ink)
            .child(words.clone())
    }
}

pub fn tip(words: impl Into<SharedString>, theme: &Theme) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (words, theme) = (words.into(), theme.clone());
    move |_, cx| cx.new(|_| Tip(words.clone(), theme.clone())).into()
}

impl Stage {
    pub fn tool(&self, id: &'static str, words: impl Into<SharedString>, on: bool) -> Stateful<Div> {
        let (theme, words) = (&self.theme, words.into());
        div()
            .id(id)
            .debug_selector(|| id.into())
            .size(self.theme.px(HIGH_LARGE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(CORNER))
            .cursor_pointer()
            .when(on, |button| button.bg(Rgba { a: 0.12, ..theme.ink }))
            .hover(|button| button.bg(Rgba { a: if on { 0.16 } else { 0.08 }, ..theme.ink }))
            // It would lie over the open colors.
            .when(!self.drawing.inking && !self.drawing.more, |button| button.tooltip(tip(words, theme)))
    }

    /// Someone shares a screen we can draw on.
    pub fn can_draw(&self) -> bool {
        self.state == call::State::Connected && !self.shares.is_empty()
    }

    pub fn toggle_tools(&mut self, cx: &mut Context<Self>) {
        self.put_words(cx);
        match self.drawing.open {
            true => self.drawing.close(),
            false => self.drawing.open = true,
        }
        cx.notify();
    }

    /// Whether the tools were there to close.
    pub fn put_down(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.drawing.open;
        if open {
            self.toggle_tools(cx);
        }
        open
    }

    fn hold(&mut self, tool: Tool, laser: bool, cx: &mut Context<Self>) {
        self.put_words(cx);
        self.drawing.laser = laser;
        self.drawing.more = false;
        if !laser {
            self.drawing.tool = tool;
        }
        if tool != Tool::Pen {
            self.drawing.third = tool;
        }
        self.keep();
        cx.notify();
    }

    /// Does what a key does while we draw. Whether it was one.
    pub fn draw_key(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) -> bool {
        let Some(on) = self.shares.first().map(|share| share.id.clone()).filter(|_| self.drawing.open) else { return false };
        if stroke.key == "z" && stroke.modifiers == Modifiers::command() {
            self.undo(&on, cx);
            return true;
        }
        let pressed = |key: &&Key| key.draws && key.now(&self.keys).is_some_and(|now| now.key == stroke.key && now.modifiers == stroke.modifiers);
        let Some(key) = KEYS.iter().find(pressed) else { return false };
        match key.name {
            "pen" => self.hold(Tool::Pen, false, cx),
            "laser" => self.hold(Tool::Pen, true, cx),
            "next color" => {
                self.drawing.color = Some((self.color() + 1) % COLORS.len());
                self.inked(cx);
            }
            "thinner" | "thicker" => {
                self.drawing.resize(if key.name == "thicker" { 1 } else { -1 });
                self.inked(cx);
            }
            "clear my lines" => self.clear_lines(Some(on), cx),
            name => OTHERS.iter().filter(|(_, id, _)| *id == name).for_each(|(tool, ..)| self.hold(*tool, false, cx)),
        }
        true
    }

    /// What a key says in a hint, after `name`.
    fn hint_of(&self, name: &str) -> String {
        let words = if name == "laser" { "laser, fades by itself" } else { name };
        Key::named(name).now(&self.keys).map_or(words.into(), |stroke| format!("{words}  {}", keys::show(&stroke)))
    }

    pub fn draw_button(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        self.short("draw", icon::PEN, "draw", crate::Look::Plain, window).on_click(cx.listener(|this, _, _, cx| this.toggle_tools(cx)))
    }

    /// In the middle of the bar while we draw on `on`'s screen.
    pub fn tools(&self, on: &str, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let size = theme.icon_tool();
        let drawing = &self.drawing;
        let pen = self
            .tool("pen", self.hint_of("pen"), drawing.tool == Tool::Pen && !drawing.laser)
            .child(icon(icon::PEN, size, theme.ink))
            .on_click(cx.listener(|this, _, _, cx| this.hold(Tool::Pen, false, cx)));
        let laser = self
            .tool("laser", self.hint_of("laser"), drawing.laser)
            .child(icon(icon::LASER, size, theme.ink))
            .on_click(cx.listener(|this, _, _, cx| this.hold(Tool::Pen, true, cx)));
        let &(third, name, svg) = OTHERS.iter().find(|(tool, ..)| *tool == drawing.third).unwrap();
        let other = self
            .tool(name, self.hint_of(name), drawing.tool == third && !drawing.laser)
            .child(icon(svg, size, theme.ink))
            .on_click(cx.listener(move |this, _, _, cx| this.hold(third, false, cx)));
        let more = self.arrow("more tools").px(px(3.)).when(drawing.more, |arrow| arrow.bg(Rgba { a: 0.12, ..theme.ink })).on_click(cx.listener(|this, _, _, cx| {
            this.drawing.more = true;
            cx.notify();
        }));
        let list = drawing.more.then(|| {
            let rows = OTHERS.map(|(tool, name, svg)| {
                let key = Key::named(name).now(&self.keys).map(|stroke| keys::show(&stroke));
                let row = SharedString::from(format!("pick {name}"));
                div()
                    .id(row.clone())
                    .debug_selector(move || row.to_string())
                    .w(px(170.))
                    .px(px(8.))
                    .py(px(5.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(CORNER))
                    .cursor_pointer()
                    .when(tool == third, |row| row.bg(Rgba { a: 0.12, ..theme.ink }))
                    .hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink }))
                    .child(icon(svg, size, theme.ink))
                    .child(div().flex_1().child(name))
                    .children(key.map(|key| div().text_color(theme.quiet).child(key)))
                    .on_click(cx.listener(move |this, _, _, cx| this.hold(tool, false, cx)))
            });
            self.panel().flex().flex_col().gap(px(1.)).on_mouse_down(MouseButton::Left, stay).children(rows)
        });
        let dot = div().size(px(6. + drawing.size() as f32 * 1.5)).rounded_full().bg(rgb(COLORS[self.color()]));
        let ink = self.tool("ink", "color and thickness", drawing.inking).child(dot).on_click(cx.listener(|this, _, _, cx| {
            this.drawing.inking = true;
            cx.notify();
        }));
        let inks = drawing.inking.then(|| self.inks(cx));
        let done = self.main_act("done", "done").ml(px(8.)).h(theme.px(HIGH)).on_click(cx.listener(|this, _, _, cx| this.toggle_tools(cx)));
        // Beside the others, which hold still when it comes and goes.
        let back = (drawing.has_ours(on) || drawing.can_undo()).then(|| {
            let (undone, cleared) = (on.to_string(), on.to_string());
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(relative(1.))
                .pr(px(10.))
                .flex()
                .items_center()
                .gap(px(2.))
                .child(self.tool("undo", "undo  ⌘Z", false).child(icon(icon::UNDO, size, theme.ink)).on_click(cx.listener(move |this, _, _, cx| this.undo(&undone, cx))))
                .child(
                    self.tool("clear", self.hint_of("clear my lines"), false)
                        .child(icon(icon::CLEAR, size, theme.ink))
                        .on_click(cx.listener(move |this, _, _, cx| this.clear_lines(Some(cleared.clone()), cx))),
                )
        });
        div()
            .debug_selector(|| "tools".into())
            .relative()
            .flex()
            .items_center()
            .gap(px(4.))
            .children(back)
            .child(pen)
            .child(laser)
            .child(div().relative().flex().items_center().child(other).child(more).children(list.map(|list| self.over(list, window, cx))))
            .child(div().relative().child(ink).children(inks.map(|inks| self.over(inks, window, cx))))
            .child(done)
    }

    /// What a button in the bar opened, beside the bar.
    fn over(&self, panel: impl IntoElement, window: &Window, cx: &mut Context<Self>) -> Div {
        let (spot, corner) = match self.theme.bar_at {
            Edge::Bottom => (div().top(px(-10.)), Anchor::BottomLeft),
            Edge::Top => (div().bottom(px(-10.)), Anchor::TopLeft),
        };
        let list = anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(panel);
        spot.absolute().left(px(-4.)).child(deferred(self.backdrop(window, cx))).child(deferred(list).priority(1))
    }

    /// The colors, and thinner and thicker.
    fn inks(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const NAMES: [(&str, &str); COLORS.len()] = [
            ("color 1", "orange"),
            ("color 2", "blue"),
            ("color 3", "green"),
            ("color 4", "pink"),
            ("color 5", "yellow"),
            ("color 6", "teal"),
        ];
        let now = self.color();
        let colors = NAMES.into_iter().enumerate().map(|(i, (id, name))| {
            self.tool(id, name, i == now)
                .child(div().size(px(20.)).rounded_full().bg(rgb(COLORS[i])))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.drawing.color = Some(i);
                    this.inked(cx);
                }))
        });
        let colors: Vec<_> = colors.collect();
        // Scrolling over the picture does the same. It stays open, for more than one step.
        let sizes = [("thinner", icon::MINUS, -1), ("thicker", icon::PLUS, 1)].map(|(id, svg, by)| {
            self.tool(id, id, false).child(icon(svg, self.theme.icon_tool(), self.theme.ink)).on_click(cx.listener(move |this, _, _, cx| {
                this.drawing.resize(by);
                this.keep();
                cx.notify();
            }))
        });
        self.panel()
            .flex()
            .gap(px(8.))
            .on_mouse_down(MouseButton::Left, stay)
            .child(div().flex().gap(px(2.)).children(colors))
            .child(div().flex().gap(px(2.)).children(sizes))
    }

    fn inked(&mut self, cx: &mut Context<Self>) {
        self.drawing.inking = false;
        self.keep();
        cx.notify();
    }

    /// For whoever shares their screen, in the bar: they have no picture of it here.
    pub fn wiper(&self, short: bool, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let theme = &self.theme;
        self.drawing.marked().then(|| {
            div()
                .id("clear drawings")
                .debug_selector(|| "clear drawings".into())
                .px(px(8.))
                .py(px(3.))
                .rounded(px(CORNER))
                .cursor_pointer()
                .hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })).active(|button| button.bg(Rgba { a: 0.16, ..theme.ink }))
                // Beside the buttons it clears for, which hold still.
                .mr_auto()
                .map(|button| match short {
                    true => button.child("clear").tooltip(tip("clear drawings", theme)),
                    false => button.child("clear drawings"),
                })
                .on_click(cx.listener(|this, _, _, cx| this.clear_lines(None, cx)))
        })
    }
}
