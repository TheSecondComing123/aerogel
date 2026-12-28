//! The window for what stays the same from call to call.
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Entity, FontWeight, IntoElement, Point, PromptButton, PromptLevel, Rgba, ScrollHandle, SharedString, Stateful,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, div, point, prelude::*, px, size,
};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSColor, NSColorPanel, NSColorSpace};

use crate::bar::{Slide, small_call};
use crate::ended::hex;
use crate::keys::{KEYS, Key};
use crate::theme::{CORNER, CORNER_LARGE, CORNER_SMALL, HIGH, HIGH_SMALL, OWN, PALETTES, Style, Theme};
use crate::tools::tip;
use crate::words::Able;
use crate::{Device, Stage, hidden, icon, keys, recent, theme};

/// Of the list of its parts.
const LIST: f32 = 184.;
/// Of what is in a part. More would only be further to look.
const WIDTH: f32 = 660.;
const SIZES: [(&str, Option<f32>); 3] = [("small", Some(12.)), ("normal", None), ("large", Some(15.))];

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Calls,
    Bar,
    Look,
    Keys,
}

const PARTS: [(Part, &str, &[u8]); 4] = [
    (Part::Calls, "calls", icon::PHONE),
    (Part::Bar, "bar", icon::BAR),
    (Part::Look, "look", icon::PALETTE),
    (Part::Keys, "keys", icon::KEYBOARD),
];

pub struct Settings {
    stage: Entity<Stage>,
    scroll: ScrollHandle,
    /// Whose top it is scrolled from.
    part: Part,
    shown: Option<Shown>,
}

/// Everything in the stage that the settings show.
#[derive(PartialEq)]
struct Shown {
    kept: crate::kept::Kept,
    part: Part,
    colors: [Rgba; 3],
    text: f32,
    able: Able,
    /// The key being changed, what is wrong with it and what was pressed.
    learning: Option<(&'static str, Option<String>, Option<gpui::Keystroke>)>,
    dyeing: Option<usize>,
    draw_keys: bool,
    pointed: Option<&'static str>,
    in_call: bool,
    recent: usize,
    /// Something in the bar is on its way.
    moving: bool,
}

impl Shown {
    fn of(stage: &Stage) -> Self {
        let theme = &stage.theme;
        Self {
            kept: stage.kept(),
            part: stage.part,
            colors: [theme.base, theme.ink, theme.accent],
            text: theme.text,
            able: stage.able,
            learning: stage.learning.as_ref().map(|key| (key.name, key.no.clone(), key.taken.as_ref().map(|(stroke, _)| stroke.clone()))),
            dyeing: stage.dyeing,
            draw_keys: stage.draw_keys,
            pointed: stage.pointed,
            in_call: stage.in_call(),
            recent: stage.recent.len(),
            moving: stage.carrying() || stage.shifting(),
        }
    }
}

/// Opens it, or brings it to the front.
pub fn open(stage: Entity<Stage>, cx: &mut App) {
    let open = stage.read(cx).settings;
    if open.is_some_and(|open| open.update(cx, |_, window, _| window.activate_window()).is_ok()) {
        return;
    }
    let bounds = Bounds::centered(None, size(px(940.), px(700.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: WindowBackgroundAppearance::Opaque,
        show: !hidden(),
        focus: !hidden(),
        window_min_size: Some(size(px(900.), px(460.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(14.))),
        }),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        stage.update(cx, |stage, cx| {
            stage.settings = Some(window.window_handle());
            stage.hark(false, cx);
        });
        cx.new(|cx| {
            // The stage changes with every picture in a call, and hardly ever anything here.
            cx.observe(&stage, |this: &mut Settings, stage, cx| {
                let shown = Shown::of(stage.read(cx));
                if shown.moving || this.shown.as_ref() != Some(&shown) {
                    this.shown = Some(shown);
                    cx.notify();
                }
            })
            .detach();
            let part = stage.read(cx).part;
            Settings { stage, scroll: ScrollHandle::new(), part, shown: None }
        })
    })
    .detach_and_log_err(cx);
}

impl Stage {
    /// Puts the theme together again. A broken file keeps the last good one.
    pub fn restyle(&mut self, cx: &mut Context<Self>) {
        match Theme::load(&Theme::path(), &self.style) {
            Ok(theme) => self.theme = theme,
            Err(e) => return eprintln!("theme: {e}"),
        }
        self.chat.typeset(&self.theme, cx);
        cx.notify();
    }

    pub fn pick_style(&mut self, change: impl FnOnce(&mut Style), cx: &mut Context<Self>) {
        change(&mut self.style);
        self.keep();
        self.restyle(cx);
    }

    /// Before a call it goes for that one too.
    fn start_muted(&mut self, muted: bool) {
        self.muted = muted;
        if self.home {
            self.mic = if muted { Device::Off } else { Device::On };
        } else if self.state == call::State::Waiting && (self.mic == Device::On) == muted {
            self.toggle_mic();
        }
    }

    fn start_unseen(&mut self, unseen: bool) {
        self.unseen = unseen;
        if self.home {
            self.camera = if unseen { Device::Off } else { Device::On };
        } else if self.state == call::State::Waiting && (self.camera == Device::On) == unseen {
            self.toggle_camera();
        }
    }

    pub fn check(
        &self,
        id: &'static str,
        on: bool,
        words: &'static str,
        set: fn(&mut Self, bool, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let mark = div()
            .flex_none()
            // As wide as an icon with this, so the words line up with those of other rows.
            .m(self.theme.px(1.))
            .size(px(theme.icon()))
            .flex()
            .items_center()
            .justify_center()
            .rounded(self.theme.px(CORNER_SMALL))
            .border_1()
            .border_color(if on { theme.accent } else { Rgba { a: 0.5, ..theme.ink } })
            .when(on, |mark| mark.bg(theme.accent).child(icon(icon::CHECK, theme.icon_small(), theme.dark)));
        self.choice(id).debug_selector(|| id.into()).ml(self.theme.px(-8.)).child(mark).child(div().debug_selector(|| format!("{id} says")).min_w_0().child(words)).on_click(cx.listener(
            move |this, _, window, cx| {
                set(this, !on, window, cx);
                this.keep();
                cx.notify();
            },
        ))
    }

    /// Shows what the mouse is on in the picture, until it leaves.
    fn point(&mut self, name: &'static str, on: bool, cx: &mut Context<Self>) {
        if on || self.pointed == Some(name) {
            self.pointed = on.then_some(name);
            cx.notify();
        }
    }

    /// The look with other colors.
    fn painted(&self, name: &str) -> Style {
        Style { colors: Some(name.into()), clear: false, ..self.style.clone() }
    }

    /// What a theme is painted with: its background, and its people along the bottom.
    fn palette(&self, name: &'static str, words: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let its = self.painted(name);
        let used = self.style.own() == its.own() && self.style.palette() == its.palette();
        let its = its.theme();
        let people = (0..4).map(|i| div().flex_1().h_full().bg(its.person(i)).when(i == 0, |first| first.rounded_bl(self.theme.px(CORNER - 1.))).when(i == 3, |last| last.rounded_br(self.theme.px(CORNER - 1.))));
        let paint = div()
            .h(self.theme.px(46.))
            .flex()
            .flex_col()
            .justify_end()
            .rounded(self.theme.px(CORNER))
            .bg(its.base)
            .border_1()
            .border_color(Rgba { a: 0.2, ..theme.ink })
            .child(div().h(self.theme.px(12.)).flex().children(people));
        div()
            .id(name)
            .debug_selector(|| name.into())
            .w(self.theme.px(105.))
            .flex_none()
            .cursor_pointer()
            .child(
                div()
                    .p(self.theme.px(2.))
                    .rounded(self.theme.px(CORNER + 4.))
                    .border_2()
                    .border_color(if used { theme.ink } else { Rgba { a: 0., ..theme.ink } })
                    .when(!used && self.pointed == Some(name), |ring| ring.border_color(Rgba { a: 0.3, ..theme.ink }))
                    .child(paint),
            )
            .child(div().pl(self.theme.px(4.)).pt(self.theme.px(1.)).map(|word| if used { word.font_weight(FontWeight(650.)) } else { word.text_color(theme.quiet) }).child(words))
            .on_hover(cx.listener(move |this, on, _, cx| this.point(name, *on, cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.pick_style(|style| style.colors = Some(name.into()), cx);
            }))
    }

    /// A call in the theme the mouse is on, or else ours.
    fn painted_call(&self) -> impl IntoElement + use<> {
        let its = self.pointed.map_or(self.theme.clone(), |name| self.painted(name).theme().grown(self.theme.size));
        let button = |svg: &'static [u8], word: &'static str, ink: Rgba| {
            div().flex().items_center().gap(self.theme.px(6.)).px(self.theme.px(9.)).py(self.theme.px(5.)).rounded(self.theme.px(CORNER)).text_color(ink).child(icon(svg, its.icon_large(), ink)).child(word)
        };
        let part = || div().flex_1().flex().gap(self.theme.px(2.));
        let bar = div()
            .flex()
            .items_center()
            .child(
                part()
                    .child(button(icon::MIC, "mute", its.ink))
                    .child(button(icon::CAMERA_OFF, "camera", its.leave).text_color(its.ink).bg(Rgba { a: 0.2, ..its.leave })),
            )
            .child(div().flex().gap(self.theme.px(2.)).child(button(icon::SHARE, "share", its.ink)).child(button(icon::HAND, "hand", its.ink)).child(button(icon::CHAT, "chat", its.ink)))
            .child(part().justify_end().child(button(icon::LEAVE, "leave", its.dark).bg(its.leave).font_weight(FontWeight(600.))));
        small_call(&its, &self.theme, bar)
    }

    fn themes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let picked = self.style.picked();
        let well = |i: usize, id: &'static str, words: &'static str| {
            let swatch = div().size(self.theme.px(18.)).rounded(self.theme.px(CORNER_SMALL)).bg(picked[i]).border_1().border_color(Rgba { a: 0.4, ..theme.ink });
            let used = self.dyeing == Some(i);
            self.act(id, words, true)
                .flex()
                .flex_row_reverse()
                .items_center()
                .gap(self.theme.px(8.))
                .pl(self.theme.px(7.))
                .when(used, |well| well.border_color(theme.ink))
                .child(swatch)
                .on_click(cx.listener(move |this, _, _, cx| this.dye(i, cx)))
        };
        let words = match (self.style.own(), self.style.theme().base, picked[0]) {
            (true, used, picked) if hex(used) != hex(picked) => match used.r + used.g + used.b < picked.r + picked.g + picked.b {
                true => "that background made a little darker, so words can be read.",
                false => "that background made a little lighter, so words can be read.",
            },
            _ => "pick two colors. the rest follow, so words can always be read.",
        };
        let wells = div().flex().gap(self.theme.px(8.)).child(well(0, "own background", "background")).child(well(1, "own color", "your color"));
        let own = div().flex().items_start().gap(self.theme.px(12.)).child(self.palette(OWN, "your own", cx)).child(
            div()
                .flex()
                .flex_col()
                .gap(self.theme.px(8.))
                .child(wells)
                .child(div().text_color(theme.quiet).child(words)),
        );
        div()
            .flex()
            .flex_col()
            .gap(self.theme.px(14.))
            .child(self.painted_call())
            // The rings are around what lines up with the rest.
            .child(
                div()
                    .mx(self.theme.px(-4.))
                    .flex()
                    .flex_col()
                    .gap(self.theme.px(10.))
                    .child(div().flex().flex_wrap().gap_x(self.theme.px(7.5)).gap_y(self.theme.px(10.)).children(PALETTES.map(|(name, _)| self.palette(name, name, cx))))
                    .child(own),
            )
    }

    /// Changes one of our own two colors in the panel macOS has for that.
    fn dye(&mut self, i: usize, cx: &mut Context<Self>) {
        let [base, accent] = self.style.picked().map(hex);
        let picked = [base.clone(), accent.clone()][i].clone();
        self.pick_style(|style| (style.colors, style.base, style.accent) = (Some(OWN.into()), Some(base), Some(accent)), cx);
        let running = self.dyeing.replace(i).is_some();
        let (Some(main), false) = (MainThreadMarker::new(), hidden()) else { return };
        let panel = NSColorPanel::sharedColorPanel(main);
        let color = Rgba::try_from(picked.as_str()).unwrap();
        panel.setShowsAlpha(false);
        panel.setColor(&NSColor::colorWithSRGBRed_green_blue_alpha(color.r.into(), color.g.into(), color.b.into(), 1.));
        panel.makeKeyAndOrderFront(None);
        if running {
            return;
        }
        // ponytail: asks it a few times a second, as being told takes an object of our own.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(60)).await;
                let on = this.update(cx, |this, cx| {
                    let open = this.settings.is_some_and(|window| cx.windows().contains(&window));
                    if !panel.isVisible() || !open || !this.style.own() {
                        this.dyeing = None;
                        cx.notify();
                        return false;
                    }
                    let color = panel.color().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace());
                    if let (Some(color), Some(i)) = (color, this.dyeing) {
                        let part = |part: f64| part.clamp(0., 1.) as f32;
                        let now = hex(Rgba { r: part(color.redComponent()), g: part(color.greenComponent()), b: part(color.blueComponent()), a: 1. });
                        if now != hex(this.style.picked()[i]) {
                            this.pick_style(|style| *(if i == 0 { &mut style.base } else { &mut style.accent }) = Some(now), cx);
                        }
                    }
                    true
                });
                if !on.unwrap_or(false) {
                    return panel.orderOut(None);
                }
            }
        })
        .detach();
    }

    /// One of a few next to each other.
    pub fn segment(&self, name: &'static str, used: bool) -> Stateful<gpui::Div> {
        let theme = &self.theme;
        div()
            .id(name)
            .debug_selector(|| name.into())
            .px(self.theme.px(9.))
            .h(self.theme.px(HIGH_SMALL))
            .flex()
            .items_center()
            .rounded(self.theme.px(CORNER))
            .cursor_pointer()
            .map(|size| match used {
                true => size.bg(theme.ink).text_color(theme.dark).font_weight(FontWeight(650.)),
                false => size.hover(|size| size.bg(Rgba { a: 0.08, ..theme.ink })).active(|size| size.bg(Rgba { a: 0.16, ..theme.ink })),
            })
            .child(name)
    }

    fn sizes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().flex().gap(self.theme.px(4.)).children(SIZES.map(|(name, text)| {
            self.segment(name, self.style.text == text).on_click(cx.listener(move |this, _, _, cx| this.pick_style(|style| style.text = text, cx)))
        }))
    }

    pub fn act(&self, id: &'static str, words: &'static str, usable: bool) -> Stateful<gpui::Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .px(theme.px(10.))
            .h(theme.px(HIGH))
            .flex()
            .items_center()
            .rounded(theme.px(CORNER))
            .border_1()
            .border_color(Rgba { a: 0.4, ..theme.ink })
            .map(|button| match usable {
                true => button.cursor_pointer().hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })).active(|button| button.bg(Rgba { a: 0.16, ..theme.ink })),
                false => button.opacity(0.45),
            })
            .child(words)
    }

    /// The one of them most people want.
    pub fn main_act(&self, id: &'static str, words: &'static str) -> Stateful<gpui::Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .px(theme.px(11.))
            .h(theme.px(HIGH))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.px(CORNER))
            .bg(theme.ink)
            .text_color(theme.dark)
            .font_weight(FontWeight(650.))
            .cursor_pointer()
            .hover(|button| button.opacity(0.88)).active(|button| button.opacity(0.76))
            .child(words)
    }

    /// What belongs together, under what it is about.
    fn group(&self, name: &'static str, rows: Vec<gpui::AnyElement>) -> gpui::Div {
        let theme = &self.theme;
        let line = Rgba { a: 0.12, ..theme.ink };
        let rows = rows.into_iter().enumerate().map(|(i, row)| div().when(i > 0, |row| row.border_t_1().border_color(line)).child(row));
        div()
            .flex()
            .flex_col()
            .gap(self.theme.px(8.))
            .child(div().text_size(px(theme.head())).font_weight(FontWeight(650.)).child(name))
            .child(div().rounded(self.theme.px(CORNER_LARGE)).overflow_hidden().bg(theme.tints[0]).children(rows))
    }

    /// What it is, more about it in quiet, and what changes it.
    fn entry(&self, words: impl IntoElement, more: &'static str, change: impl IntoElement) -> gpui::Div {
        div()
            .px(self.theme.px(14.))
            .py(self.theme.px(10.))
            .min_h(self.theme.px(44.))
            .flex()
            .items_center()
            .gap(self.theme.px(20.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(words)
                    .when(!more.is_empty(), |words| words.child(div().text_color(self.theme.quiet).child(more))),
            )
            .child(div().flex_none().child(change))
    }

    fn switch(
        &self,
        id: &'static str,
        on: bool,
        words: &'static str,
        more: &'static str,
        set: fn(&mut Self, bool, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = &self.theme;
        let knob = div().size(self.theme.px(14.)).rounded(self.theme.px(CORNER_SMALL)).bg(if on { theme.dark } else { theme.ink }).into_any_element();
        let track = div()
            .w(self.theme.px(36.))
            .h(self.theme.px(20.))
            .px(self.theme.px(3.))
            .flex()
            .items_center()
            .rounded(self.theme.px(CORNER))
            .bg(if on { theme.accent } else { Rgba { a: 0.2, ..theme.ink } })
            .when(on, |track| track.justify_end())
            .child(Slide { id: "knob".into(), child: knob, spot: None, held: None, moves: !self.still });
        self.entry(div().debug_selector(|| format!("{id} says")).child(words), more, track)
            .id(id)
            .debug_selector(|| id.into())
            .cursor_pointer()
            .hover(|row| row.bg(Rgba { a: 0.05, ..theme.ink }))
            .on_click(cx.listener(move |this, _, window, cx| {
                set(this, !on, window, cx);
                this.keep();
                cx.notify();
            }))
            .into_any_element()
    }

    /// Sending what we say as text, or why not.
    fn words_row(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        const WORDS: &str = "send what you say as text";
        match self.able {
            Able::No => self.entry(WORDS, "this mac can't. that takes macos 26 on apple silicon.", div()).into_any_element(),
            Able::Fetch | Able::Fetching | Able::Failed => {
                let fetching = self.able == Able::Fetching;
                let fetch = self.act("fetch words", if fetching { "fetching" } else { "get it from apple" }, !fetching).when(!fetching, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| {
                        this.hark(true, cx);
                        cx.notify();
                    }))
                });
                let more = match self.able {
                    Able::Failed => "that didn't work. check your internet and try again.",
                    _ => "one download, and it stays on this mac.",
                };
                self.entry(WORDS, more, fetch).into_any_element()
            }
            _ => self.switch("words", self.writing, WORDS, "so others can read along. it is made on this mac.", |this, on, _, cx| this.set_writing(on, cx), cx),
        }
    }

    fn part_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        div().flex_none().w(self.theme.px(LIST)).h_full().bg(theme.tints[0]).pt(self.theme.px(48.)).px(self.theme.px(10.)).flex().flex_col().gap(self.theme.px(2.)).children(PARTS.map(|(part, name, svg)| {
            let used = self.part == part;
            div()
                .id(name)
                .debug_selector(|| name.into())
                .px(self.theme.px(10.))
                .py(self.theme.px(7.))
                .flex()
                .items_center()
                .gap(self.theme.px(9.))
                .rounded(self.theme.px(CORNER))
                .cursor_pointer()
                .map(|row| match used {
                    true => row.bg(Rgba { a: 0.12, ..theme.ink }).font_weight(FontWeight(650.)),
                    false => row.hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink })),
                })
                .child(icon(svg, theme.icon_large(), theme.ink))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.part = part;
                    this.learning = None;
                    this.pointed = None;
                    cx.notify();
                }))
        }))
    }

    fn settings(&self, window: &Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.part {
            Part::Calls => self.calls_part(cx).into_any_element(),
            Part::Bar => self.bar_part(window, cx).into_any_element(),
            Part::Look => self.look_part(cx).into_any_element(),
            Part::Keys => self.keys_part(cx).into_any_element(),
        }
    }

    fn calls_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let joining = vec![
            self.switch("start muted", self.muted, "start muted", "", |this, on, _, _| this.start_muted(on), cx),
            self.switch("start unseen", self.unseen, "start with the camera off", "", |this, on, _, _| this.start_unseen(on), cx),
        ];
        let during = vec![
            self.switch("film", self.film, "follow whoever is talking", "when it's off, everyone is in a grid.", |this, on, _, cx| this.set_film(on, cx), cx),
            self.words_row(cx),
            self.switch("chime", self.chimes, "play a sound when someone joins", "", |this, on, _, _| this.chimes = on, cx),
        ];
        let away = vec![
            self.switch("fold", self.folds, "fold the call into bubbles", "small pictures of everyone, over your other apps.", |this, on, _, _| this.folds = on, cx),
        ];
        div()
            .flex()
            .flex_col()
            .gap(self.theme.px(26.))
            .child(self.group("when you join", joining))
            .child(self.group("during a call", during))
            .child(self.group("while you're in another app", away))
            .child(self.group("your link", self.links(cx)))
    }

    fn bar_part(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let places = div().flex().gap(self.theme.px(4.)).children([("bottom", false), ("top", true)].map(|(name, top)| {
            self.segment(name, self.style.top == top).on_click(cx.listener(move |this, _, _, cx| this.pick_style(|style| style.top = top, cx)))
        }));
        let looks = vec![
            self.switch("bare", self.bare, "only icons", "even when there's room for words. mute, camera and leave keep theirs.", |this, on, _, _| this.bare = on, cx),
            self.entry("where it is", "", places).into_any_element(),
        ];
        div()
            .flex()
            .flex_col()
            .gap(self.theme.px(14.))
            .child(div().text_color(self.theme.quiet).child("this is your bar in a call. drag things to where you want them, here or in the call itself."))
            .child(self.small_bar(window, cx))
            .child(self.group("how it looks", looks).mt(self.theme.px(12.)))
    }

    /// Beside the name of a part: everything in it as it was at first.
    fn usual(&self, cx: &mut Context<Self>) -> Option<Stateful<gpui::Div>> {
        match self.part {
            Part::Bar => {
                let moved = self.moved_bar();
                Some(self.act("usual bar", "back to the usual", moved).when(moved, |button| button.on_click(cx.listener(|this, _, _, cx| this.usual_bar(cx)))))
            }
            Part::Keys => {
                let any = !self.keys.is_empty();
                Some(self.act("usual keys", "back to the usual", any).when(any, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| {
                        this.keys.clear();
                        this.rekey(cx);
                    }))
                }))
            }
            _ => None,
        }
    }

    fn look_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let held = theme::held();
        let rest = vec![
            self.entry("text size", "", self.sizes(cx)).into_any_element(),
            self.switch("clear", self.style.clear, "let the desktop show through", "", |this, on, _, cx| this.pick_style(|style| style.clear = on, cx), cx),
        ];
        div()
            .flex()
            .flex_col()
            .gap(self.theme.px(22.))
            .when(!held.is_empty(), |look| {
                let words = format!("your theme.toml sets {}, so that stays whatever you pick here.", recent::names(&held));
                look.child(div().text_color(self.theme.quiet).child(words))
            })
            .child(self.themes(cx))
            .child(self.group("text and window", rest))
    }

    /// The key being changed, or else the one the mouse is on.
    fn eyed(&self) -> Option<&'static Key> {
        self.learning.as_ref().map(|learning| learning.name).or(self.pointed).map(Key::named)
    }

    /// Of those that show, the one and its color, the same in the picture and in the list.
    fn shown_keys(&self) -> impl Iterator<Item = (&'static Key, Rgba)> + use<'_> {
        KEYS.iter().filter(|key| key.draws == self.draw_keys).enumerate().map(|(i, key)| (key, self.theme.person(i % (self.theme.others.len() + 1))))
    }

    /// What a key does, and which it is.
    fn key_row(&self, key: &'static Key, color: Rgba, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let name = key.name;
        let id = format!("key {name}");
        let eyed = self.eyed().is_some_and(|eyed| eyed.name == name);
        let now = key.now(&self.keys).map(|stroke| keys::show(&stroke));
        let back = self.keys.contains_key(name).then(|| {
            let id = format!("back {name}");
            div()
                .id(SharedString::from(id.clone()))
                .debug_selector(move || id)
                .p(self.theme.px(4.))
                .rounded(self.theme.px(CORNER))
                .cursor_pointer()
                .hover(|back| back.bg(Rgba { a: 0.08, ..theme.ink }))
                .tooltip(tip(format!("back to {}", keys::show(&key.usual())), theme))
                .child(icon(icon::BACK, theme.text, theme.quiet))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.give_key(key, key.usual(), cx);
                }))
        });
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .h(self.theme.px(36.))
            .px(self.theme.px(8.))
            .flex()
            .items_center()
            .gap(self.theme.px(10.))
            .rounded(self.theme.px(CORNER))
            .cursor_pointer()
            .when(eyed, |row| row.bg(Rgba { a: 0.08, ..theme.ink }))
            .child(div().flex_none().p(self.theme.px(3.)).rounded(self.theme.px(CORNER)).bg(color).child(icon(key.picture(), theme.icon(), theme.dark)))
            .child(div().flex_1().min_w_0().child(name))
            .children(back)
            .child(div().text_color(theme.quiet).child(now.unwrap_or("none".into())))
            .on_hover(cx.listener(move |this, on, _, cx| this.point(name, *on, cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.learn(name, cx)))
    }

    /// One on the keyboard, `wide` times as wide as a letter. What it does is on it.
    fn cap(&self, letter: &'static str, wide: f32, lit: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = &self.theme;
        let (eyed, learning) = (self.eyed(), self.learning.is_some());
        let on: Vec<_> = self.shown_keys().filter(|(key, _)| key.now(&self.keys).is_some_and(|now| now.key == letter)).collect();
        let (used, last) = (!on.is_empty(), on.len().saturating_sub(1));
        let faded = eyed.is_some_and(|eyed| on.iter().all(|(key, _)| key.name != eyed.name));
        let uses = on.into_iter().enumerate().map(|(i, (key, color))| {
            let name = key.name;
            let faint = eyed.is_some_and(|eyed| eyed.name != name);
            div()
                .id(SharedString::from(format!("cap {name}")))
                .flex_1()
                .h_full()
                .flex()
                .justify_center()
                .items_end()
                .pb(self.theme.px(4.))
                .bg(color)
                .when(i == 0, |cap| cap.rounded_l(self.theme.px(CORNER)))
                .when(i == last, |cap| cap.rounded_r(self.theme.px(CORNER)))
                .when(faint, |cap| cap.opacity(0.3))
                .child(icon(key.picture(), 18. * theme.size, theme.dark))
                .on_hover(cx.listener(move |this, on, _, cx| this.point(name, *on, cx)))
                .when(!learning, |cap| cap.on_click(cx.listener(move |this, _, _, cx| this.learn(name, cx))))
        });
        let word = match letter.chars().count() {
            1 => letter.to_uppercase(),
            _ => letter.into(),
        };
        div()
            .id(SharedString::from(format!("letter {letter} {wide}")))
            .debug_selector(move || format!("letter {letter}"))
            .relative()
            .flex_grow(wide)
            .flex_basis(self.theme.px(wide * 38.))
            .min_w_0()
            .h(self.theme.px(42.))
            .rounded(self.theme.px(CORNER))
            .bg(Rgba { a: if lit { 0.3 } else { 0.07 }, ..theme.ink })
            .when(used || learning, |cap| cap.cursor_pointer())
            .when(learning && !used, |cap| cap.hover(|cap| cap.bg(Rgba { a: 0.2, ..theme.ink })))
            .child(div().absolute().inset_0().flex().gap(self.theme.px(1.)).children(uses))
            .child(
                div()
                    .absolute()
                    .top(self.theme.px(3.))
                    .left(self.theme.px(6.))
                    .text_size(self.theme.px(11.))
                    .text_color(if used && !faded { theme.dark } else if lit { theme.ink } else { theme.quiet })
                    .child(word),
            )
            .when(learning && letter.chars().count() == 1, |cap| cap.on_click(cx.listener(move |this, _, _, cx| this.press_on(letter, cx))))
            .into_any_element()
    }

    fn keyboard(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let held = self.eyed().and_then(|key| key.now(&self.keys)).map(|now| now.modifiers).unwrap_or_default();
        let ends = [(None, Some(("delete", 1.9))), (Some(("tab", 1.5)), None), (Some(("caps", 1.8)), Some(("return", 2.2))), (Some(("shift", 2.3)), Some(("shift", 2.7)))];
        let mut rows: Vec<Vec<_>> = keys::ROWS
            .into_iter()
            .zip(ends)
            .map(|(letters, (first, last))| {
                let letters = letters.char_indices().map(|(at, letter)| (&letters[at..at + letter.len_utf8()], 1.));
                let row: Vec<_> = first.into_iter().chain(letters).chain(last).collect();
                row.into_iter().map(|(letter, wide)| self.cap(letter, wide, letter == "shift" && held.shift, cx)).collect()
            })
            .collect();
        let bottom = [("⌃", 1.3, held.control), ("⌥", 1.3, held.alt), ("⌘", 1.6, held.platform), ("hold space to talk while muted", 6.6, false), ("⌘", 1.6, held.platform), ("⌥", 1.3, held.alt), ("⌃", 1.3, held.control)];
        rows.push(bottom.map(|(sign, wide, lit)| self.cap(sign, wide, lit, cx)).into());
        div().p(self.theme.px(9.)).flex().flex_col().gap(self.theme.px(4.)).rounded(self.theme.px(CORNER_LARGE)).bg(theme.tints[0]).children(rows.into_iter().map(|row| div().flex().gap(self.theme.px(4.)).children(row)))
    }

    /// Beside what the keyboard shows: what to do now.
    fn key_words(&self, cx: &mut Context<Self>) -> gpui::Div {
        let theme = &self.theme;
        let line = div().flex_1().min_w_0().flex().items_center().justify_end().gap(self.theme.px(6.));
        let Some(learning) = &self.learning else {
            return line.text_color(theme.quiet).child("click one to change it.");
        };
        match (&learning.taken, &learning.no) {
            (Some((stroke, rival)), _) => line
                .child(div().min_w_0().text_color(theme.leave).child(format!("{} is \u{201c}{}\u{201d} now.", keys::show(stroke), rival.name)))
                .child(self.act("take key", "take it", true).flex_none().px(self.theme.px(8.)).h(self.theme.px(HIGH_SMALL)).on_click(cx.listener(|this, _, _, cx| this.take_key(cx))))
                .child(self.act("leave key", "leave it", true).flex_none().px(self.theme.px(8.)).h(self.theme.px(HIGH_SMALL)).on_click(cx.listener(|this, _, _, cx| {
                    this.learning = None;
                    cx.notify();
                }))),
            (_, Some(why)) => line.text_color(theme.leave).child(why.clone()),
            _ => line.child(format!("press or click a new key for \u{201c}{}\u{201d}.", learning.name)).child(div().flex_none().text_color(theme.quiet).child("esc cancels, delete clears.")),
        }
    }

    fn keys_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let which = div().flex_none().flex().gap(self.theme.px(4.)).children([("in a call", false), ("while you draw", true)].map(|(name, draws)| {
            self.segment(name, self.draw_keys == draws).on_click(cx.listener(move |this, _, _, cx| {
                (this.draw_keys, this.learning, this.pointed) = (draws, None, None);
                cx.notify();
            }))
        }));
        let mut rows: Vec<_> = self.shown_keys().collect::<Vec<_>>().into_iter().map(|(key, color)| self.key_row(key, color, cx).into_any_element()).collect();
        let right = rows.split_off(rows.len().div_ceil(2));
        let column = |rows: Vec<gpui::AnyElement>| div().flex_1().min_w_0().flex().flex_col().children(rows);
        div()
            .flex()
            .flex_col()
            .gap(self.theme.px(12.))
            .child(div().min_h(self.theme.px(28.)).flex().items_center().gap(self.theme.px(16.)).child(which).child(self.key_words(cx)))
            .child(self.keyboard(cx))
            .child(div().mx(self.theme.px(-8.)).flex().gap(self.theme.px(16.)).child(column(rows)).child(column(right)))
            .when(self.draw_keys, |part| part.child(div().text_color(theme.quiet).child("these work by themselves while you draw. ⌘Z takes back a line, and esc puts the tools away.")))
    }

    fn links(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let renew = self.act("renew link", "get a new link", !self.in_call()).when(!self.in_call(), |button| {
            // It asks first, and in the window that shows the link.
            button.on_click(cx.listener(|this, _, _, cx| {
                let (stage, main) = (cx.entity(), this.window);
                cx.defer(move |cx| {
                    let renew = |window: &mut Window, cx: &mut App| {
                        window.activate_window();
                        stage.update(cx, |stage, cx| stage.renew(window, cx));
                    };
                    main.map(|main| main.update(cx, |_, window, cx| renew(window, cx)));
                });
            }))
        });
        let any = !self.recent.is_empty();
        let clear = self.act("clear recent", "clear recent calls", any).when(any, |button| {
            button.on_click(cx.listener(|_, _, window, cx| {
                let detail = Some("You'll need their links to get back in.");
                let buttons = [PromptButton::new("Clear"), PromptButton::cancel("Cancel")];
                let answer = window.prompt(PromptLevel::Info, "Clear recent calls?", detail, &buttons, cx);
                cx.spawn(async move |this, cx| {
                    if answer.await == Ok(0) {
                        this.update(cx, |this, cx| {
                            this.recent.clear();
                            recent::save(&this.recent);
                            cx.notify();
                        })
                        .ok();
                    }
                })
                .detach();
            }))
        });
        let waits = self.switch("waits", self.waits, "show who's at your link", "at the edge of the screen, before you're in a call.", |this, on, _, cx| {
            this.waits = on;
            this.before(cx);
        }, cx);
        let more = if self.in_call() { "you can't change it during a call." } else { "the old one stops working." };
        let link = self.entry("your link", more, renew);
        let calls = self.entry("recent calls", "the list on the home screen. only this mac keeps it.", clear);
        vec![waits, link.into_any_element(), calls.into_any_element()]
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // In a large window everything is larger, so the room is used and nothing is far to read.
        let room = window.viewport_size();
        let by = ((room.width.as_f32() - LIST) / (WIDTH + 96.)).min(room.height.as_f32() / 700.).clamp(1., 1.5);
        let (list, settings, usual, theme, part) = self.stage.update(cx, |stage, cx| {
            stage.grown(by, |stage| (stage.part_list(cx).into_any_element(), stage.settings(window, cx), stage.usual(cx), stage.theme.clone(), stage.part))
        });
        if part != self.part {
            self.part = part;
            self.scroll.set_offset(Point::default());
        }
        let (_, name, _) = PARTS.into_iter().find(|(its, ..)| *its == part).unwrap();
        let title = div().text_size(px(theme.text + 11. * theme.size)).font_weight(FontWeight(theme.light)).child(name);
        let title = div().flex().items_center().justify_between().child(title).children(usual);
        let page = div()
            .id("page")
            .debug_selector(|| "page".into())
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(theme.px(28.))
            .pt(theme.px(38.))
            .pb(theme.px(32.))
            .child(div().w_full().max_w(theme.px(WIDTH)).mx_auto().flex().flex_col().gap(theme.px(20.)).child(title).child(settings));
        div()
            .size_full()
            .flex()
            .bg(theme.base)
            .font_family(theme.font.clone())
            .font_weight(FontWeight(theme.weight))
            .text_size(px(theme.text))
            .text_color(theme.ink)
            .child(list)
            .child(page)
    }
}
