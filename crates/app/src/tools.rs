//! What to draw with, under a shared screen.
use call::Tool;
use gpui::{
    Anchor, AnyView, App, Context, Div, IntoElement, Keystroke, Modifiers, MouseButton, Pixels, Rgba, SharedString, Stateful, Window, anchored,
    deferred, div, prelude::*, px, rgb,
};

use crate::draw::COLORS;
use crate::keys::{KEYS, Key};
use crate::theme::{CORNER, Edge, HIGH_LARGE, Theme};
use crate::{Stage, icon, keys, stay};

/// How high the tools' row is, how large each is in it, and how wide a window has room for every color.
const ROW: f32 = 52.;
const LARGE: f32 = 44.;
const WIDE: f32 = 860.;

/// Besides the pen and the laser.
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
            .when(!self.drawing.inking, |button| button.tooltip(tip(words, theme)))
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
        if !laser {
            self.drawing.tool = tool;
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
        self.short("draw", icon::PEN, "draw", if self.drawing.open { crate::Look::Open } else { crate::Look::Plain }, window).on_click(cx.listener(|this, _, _, cx| this.toggle_tools(cx)))
    }

    /// How much room the tools take, once we draw. Not while the line that brought them is drawn: the
    /// screen it is on would move under it.
    pub fn tools_height(&mut self) -> Pixels {
        let drawing = &mut self.drawing;
        drawing.row = drawing.open && !self.shares.is_empty() && (drawing.row || drawing.pen.is_none());
        if drawing.row { self.theme.px(ROW) } else { px(0.) }
    }

    /// Beside the bar while we draw on `on`'s screen: all of it in sight, and the bar as it was.
    pub fn tools(&self, on: &str, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let drawing = &self.drawing;
        // Larger than what is in the bar: they are aimed at over and over.
        let size = theme.text + 13. * theme.size;
        let large = |button: Stateful<Div>, svg: &[u8]| button.size(theme.px(LARGE)).child(icon(svg, size, theme.ink));
        let pen = large(self.tool("pen", self.hint_of("pen"), drawing.tool == Tool::Pen && !drawing.laser), icon::PEN)
            .on_click(cx.listener(|this, _, _, cx| this.hold(Tool::Pen, false, cx)));
        let laser = large(self.tool("laser", self.hint_of("laser"), drawing.laser), icon::LASER)
            .on_click(cx.listener(|this, _, _, cx| this.hold(Tool::Pen, true, cx)));
        let others = OTHERS.map(|(tool, name, svg)| {
            large(self.tool(name, self.hint_of(name), drawing.tool == tool && !drawing.laser), svg)
                .on_click(cx.listener(move |this, _, _, cx| this.hold(tool, false, cx)))
        });
        // Without the room for them, the colors are behind the one we have.
        let inks = match window.viewport_size().width >= theme.px(WIDE) {
            true => self.inks(cx),
            false => {
                let open = drawing.inking.then(|| self.over(self.panel().on_mouse_down(MouseButton::Left, stay).child(self.inks(cx)), window, cx));
                let ink = self.tool("ink", "color and thickness", drawing.inking).size(theme.px(LARGE)).child(self.nib());
                div().relative().children(open).child(ink.on_click(cx.listener(|this, _, _, cx| {
                    this.drawing.inking = true;
                    cx.notify();
                })))
            }
        };
        // They hold their place with nothing to take back.
        let (undone, cleared) = (on.to_string(), on.to_string());
        let undo = large(self.tool("undo", "undo  ⌘Z", false), icon::UNDO)
            .when(!drawing.can_undo(), |button| button.opacity(0.35))
            .on_click(cx.listener(move |this, _, _, cx| this.undo(&undone, cx)));
        let clear = large(self.tool("clear", self.hint_of("clear my lines"), false), icon::CLEAR)
            .when(!drawing.has_ours(on), |button| button.opacity(0.35))
            .on_click(cx.listener(move |this, _, _, cx| this.clear_lines(Some(cleared.clone()), cx)));
        let done = self.main_act("done", "done").on_click(cx.listener(|this, _, _, cx| this.toggle_tools(cx)));
        let part = || div().flex().items_center().gap(px(2.));
        div()
            .debug_selector(|| "tools".into())
            .flex_none()
            .h(theme.px(ROW))
            .on_mouse_down(MouseButton::Left, stay)
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.px(18.))
            .child(part().child(pen).child(laser).children(others))
            .child(inks)
            .child(part().child(undo).child(clear))
            .child(done)
    }

    /// The color we have, as thick as it draws.
    fn nib(&self) -> Div {
        div().size(self.theme.px(6. + self.drawing.size() as f32 * 1.5)).rounded_full().bg(rgb(COLORS[self.color()]))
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
    fn inks(&self, cx: &mut Context<Self>) -> Div {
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
        let colors: Vec<_> = colors.map(|color| color.w(self.theme.px(32.))).collect();
        // Scrolling over the picture does the same. It stays open, for more than one step.
        let sizes = [("thinner", icon::MINUS, -1), ("thicker", icon::PLUS, 1)].map(|(id, svg, by)| {
            self.tool(id, id, false).child(icon(svg, self.theme.icon_tool(), self.theme.ink)).on_click(cx.listener(move |this, _, _, cx| {
                this.drawing.resize(by);
                this.keep();
                cx.notify();
            }))
        });
        let [thinner, thicker] = sizes;
        let dot = div().w(self.theme.px(24.)).flex().justify_center().child(self.nib());
        div()
            .flex()
            .items_center()
            .gap(self.theme.px(12.))
            .child(div().flex().children(colors))
            .child(div().flex().items_center().child(thinner).child(dot).child(thicker))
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
