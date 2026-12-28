//! What to draw with, under a shared screen.
use std::time::Instant;

use call::Tool;
use gpui::{
    Anchor, AnyView, App, Context, Div, IntoElement, MouseButton, Pixels, Rgba, SharedString, Stateful, Window, anchored,
    deferred, div, prelude::*, px, rgb,
};

use crate::draw::COLORS;
use crate::theme::Theme;
use crate::{Stage, icon, stay};

const TOOLS: [(Tool, &str, &[u8]); 4] = [
    (Tool::Pen, "pen", icon::PEN),
    (Tool::Marker, "highlighter", icon::MARKER),
    (Tool::Arrow, "arrow", icon::ARROW),
    (Tool::Box, "box", icon::BOX),
];

/// Says what a button without a word does.
struct Tip(SharedString, Theme);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Self(words, theme) = self;
        div()
            .px(px(7.))
            .py(px(3.))
            .rounded(px(4.))
            .bg(theme.base)
            .border_1()
            .border_color(Rgba { a: 0.14, ..theme.ink })
            .font_family(theme.font.clone())
            .text_size(px(theme.text - 1.))
            .text_color(theme.ink)
            .child(words.clone())
    }
}

pub fn tip(words: impl Into<SharedString>, theme: &Theme) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let (words, theme) = (words.into(), theme.clone());
    move |_, cx| cx.new(|_| Tip(words.clone(), theme.clone())).into()
}

impl Stage {
    pub fn tool(&self, id: &'static str, words: &'static str, on: bool) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .when(on, |button| button.bg(Rgba { a: 0.12, ..theme.ink }))
            .hover(|button| button.bg(Rgba { a: if on { 0.16 } else { 0.08 }, ..theme.ink }))
            // It would lie over the open colors.
            .when(!self.drawing.inking, |button| button.tooltip(tip(words, theme)))
    }

    /// For the screen `on` shares, `top` down its tile: under the picture.
    pub fn tools(&self, on: &str, top: Pixels, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let size = theme.text + 3.;
        let tools = TOOLS.map(|(tool, id, svg)| {
            self.tool(id, id, self.drawing.tool == tool)
                .child(icon(svg, size, theme.ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.drawing.tool = tool;
                    this.keep();
                    cx.notify();
                }))
        });
        let dot = div()
            .size(px(if self.drawing.thick { 14. } else { 8. }))
            .rounded_full()
            .bg(rgb(COLORS[self.color()]));
        let ink = self
            .tool("ink", "color and thickness", self.drawing.inking)
            .child(dot)
            .on_click(cx.listener(|this, _, _, cx| {
                this.drawing.inking = true;
                cx.notify();
            }));
        let inks = self.drawing.inking.then(|| {
            let list = anchored().anchor(Anchor::BottomLeft).snap_to_window_with_margin(px(8.)).child(self.inks(cx));
            div()
                .absolute()
                .top(px(-10.))
                .left(px(-4.))
                .child(deferred(self.backdrop(window, cx)))
                .child(deferred(list).priority(1))
        });
        let keep = self.drawing.keep;
        let pin = self
            .tool("keep", if keep { "let lines fade" } else { "keep lines" }, keep)
            .child(icon(icon::PIN, size, theme.ink))
            .on_click(cx.listener(|this, _, _, cx| {
                this.drawing.keep = !this.drawing.keep;
                cx.notify();
            }));
        let any = self.drawing.has_ours(on);
        let when_any = |button: Stateful<Div>| if any { button } else { button.opacity(0.45).cursor_default() };
        let (undone, cleared) = (on.to_string(), on.to_string());
        let undo = when_any(self.tool("undo", "undo", false))
            .child(icon(icon::UNDO, size, theme.ink))
            .on_click(cx.listener(move |this, _, _, cx| this.undo(&undone, cx)));
        let clear = when_any(self.tool("clear", "clear my lines", false))
            .child(icon(icon::CLEAR, size, theme.ink))
            .on_click(cx.listener(move |this, _, _, cx| this.clear_lines(Some(cleared.clone()), cx)));
        let now = Instant::now();
        let group = || div().flex().items_center().gap(px(2.));
        let panel = self
            .panel()
            .debug_selector(|| "tools".into())
            .flex()
            .items_center()
            .gap(px(8.))
            .on_mouse_down(MouseButton::Left, stay)
            .child(group().children(tools))
            .child(div().relative().child(ink).children(inks))
            .child(group().child(pin).child(undo).child(clear));
        div()
            .absolute()
            .top(top)
            .w_full()
            .flex()
            .justify_center()
            .opacity(self.bars.at(now) * self.drawing.tools.at(now))
            .child(panel)
    }

    /// The colors and the two thicknesses.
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
                .child(div().size(px(16.)).rounded_full().bg(rgb(COLORS[i])))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.drawing.color = Some(i);
                    this.inked(cx);
                }))
        });
        let colors: Vec<_> = colors.collect();
        let sizes = [("thin", false, 6.), ("thick", true, 12.)].map(|(id, thick, size)| {
            self.tool(id, id, self.drawing.thick == thick)
                .child(div().size(px(size)).rounded_full().bg(self.theme.ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.drawing.thick = thick;
                    this.inked(cx);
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
                .rounded(px(5.))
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
