//! The window for what stays the same from call to call.
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Entity, FontWeight, IntoElement, Pixels, Point, PromptButton, PromptLevel, Rgba, ScrollHandle, Stateful,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, div, point, prelude::*, px, size,
};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSColor, NSColorPanel, NSColorSpace};

use crate::bar::Slide;
use crate::ended::hex;
use crate::keys::{KEYS, Key};
use crate::theme::{OWN, PALETTES, Style, Theme};
use crate::tools::tip;
use crate::words::Able;
use crate::{Device, Stage, ended, hidden, icon, keys, recent, theme};

/// Of the list of its parts.
const LIST: Pixels = px(184.);
/// Of what is in a part. More would only be further to look.
const WIDTH: Pixels = px(660.);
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
            .m(px(1.))
            .size(px(theme.text + 3.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.))
            .border_1()
            .border_color(if on { theme.accent } else { Rgba { a: 0.5, ..theme.ink } })
            .when(on, |mark| mark.bg(theme.accent).child(icon(icon::CHECK, theme.text - 1., theme.dark)));
        self.choice(id).debug_selector(|| id.into()).ml(px(-8.)).child(mark).child(div().debug_selector(|| format!("{id} says")).min_w_0().child(words)).on_click(cx.listener(
            move |this, _, window, cx| {
                set(this, !on, window, cx);
                this.keep();
                cx.notify();
            },
        ))
    }

    /// A theme as a small call: three people, and the bar under them.
    fn palette(&self, name: &'static str, words: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let its = Style { colors: Some(name.into()), text: None, clear: false, ..self.style.clone() };
        let used = self.style.own() == its.own() && self.style.palette() == its.palette();
        let its = its.theme();
        let people = ["you", "ana", "ben"].into_iter().enumerate().map(|(i, who)| {
            let color = its.person(i);
            div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_end()
                .pb(px(2.))
                .gap(px(1.))
                .bg(its.tints[0])
                .child(ended::person(color, i == 1, if i == 1 { 20. } else { 26. }, Point::default()))
                .child(div().text_size(px(9.)).map(|word| match i {
                    2 => word.text_color(color).font_weight(FontWeight(800.)),
                    _ => word.text_color(its.ink),
                }).child(who))
        });
        let button = |svg: &'static [u8], ink: Rgba| div().px(px(4.)).py(px(1.5)).rounded(px(2.)).child(icon(svg, 10., ink));
        let bar = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(button(icon::MIC, its.ink))
            .child(button(icon::CAMERA_OFF, its.leave).bg(Rgba { a: 0.2, ..its.leave }))
            .child(div().flex_1())
            .child(button(icon::LEAVE, its.dark).px(px(7.)).bg(its.leave));
        let picture = div()
            .p(px(4.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .rounded(px(5.))
            .bg(its.base)
            .border_1()
            .border_color(Rgba { a: 0.25, ..theme.ink })
            .child(div().h(px(60.)).flex().gap(px(2.)).children(people))
            .child(bar);
        div()
            .id(name)
            .debug_selector(|| name.into())
            .w(px(161.))
            .p(px(3.))
            .rounded(px(8.))
            .border_2()
            .border_color(if used { theme.ink } else { Rgba { a: 0., ..theme.ink } })
            .cursor_pointer()
            .when(!used, |palette| palette.hover(|palette| palette.border_color(Rgba { a: 0.25, ..theme.ink })))
            .child(picture)
            .child(
                div()
                    .pt(px(3.))
                    .flex()
                    .justify_center()
                    .when(used, |word| word.font_weight(FontWeight(650.)))
                    .child(words),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.pick_style(|style| style.colors = Some(name.into()), cx);
            }))
    }

    fn themes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let picked = self.style.picked();
        let well = |i: usize, id: &'static str, words: &'static str| {
            let swatch = div().size(px(18.)).rounded(px(3.)).bg(picked[i]).border_1().border_color(Rgba { a: 0.4, ..theme.ink });
            let used = self.dyeing == Some(i);
            self.act(id, words, true)
                .flex()
                .flex_row_reverse()
                .items_center()
                .gap(px(8.))
                .pl(px(7.))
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
        let wells = div().flex().gap(px(8.)).child(well(0, "own background", "background")).child(well(1, "own color", "your color"));
        let own = div().flex().items_center().gap(px(12.)).child(self.palette(OWN, "your own", cx)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(wells)
                .child(div().text_color(theme.quiet).child(words)),
        );
        div()
            .ml(px(-5.))
            .mr(px(-5.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().flex().flex_wrap().gap(px(8.)).children(PALETTES.map(|(name, _)| self.palette(name, name, cx))))
            .child(own)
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
            .px(px(9.))
            .py(px(3.))
            .rounded(px(5.))
            .cursor_pointer()
            .map(|size| match used {
                true => size.bg(theme.ink).text_color(theme.dark).font_weight(FontWeight(650.)),
                false => size.hover(|size| size.bg(Rgba { a: 0.08, ..theme.ink })).active(|size| size.bg(Rgba { a: 0.16, ..theme.ink })),
            })
            .child(name)
    }

    fn sizes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().flex().gap(px(4.)).children(SIZES.map(|(name, text)| {
            self.segment(name, self.style.text == text).on_click(cx.listener(move |this, _, _, cx| this.pick_style(|style| style.text = text, cx)))
        }))
    }

    pub fn act(&self, id: &'static str, words: &'static str, usable: bool) -> Stateful<gpui::Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .px(theme.px(10.))
            .py(theme.px(5.))
            .rounded(theme.px(5.))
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
            .py(theme.px(6.))
            .rounded(theme.px(5.))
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
            .gap(px(8.))
            .child(div().text_size(px(theme.text + 2.)).font_weight(FontWeight(650.)).child(name))
            .child(div().rounded(px(6.)).overflow_hidden().bg(theme.tints[0]).children(rows))
    }

    /// What it is, more about it in quiet, and what changes it.
    fn entry(&self, words: impl IntoElement, more: &'static str, change: impl IntoElement) -> gpui::Div {
        div()
            .px(px(14.))
            .py(px(10.))
            .min_h(px(44.))
            .flex()
            .items_center()
            .gap(px(20.))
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
        let knob = div().size(px(14.)).rounded(px(3.)).bg(if on { theme.dark } else { theme.ink }).into_any_element();
        let track = div()
            .w(px(36.))
            .h(px(20.))
            .px(px(3.))
            .flex()
            .items_center()
            .rounded(px(5.))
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
        div().flex_none().w(LIST).h_full().bg(theme.tints[0]).pt(px(48.)).px(px(10.)).flex().flex_col().gap(px(2.)).children(PARTS.map(|(part, name, svg)| {
            let used = self.part == part;
            div()
                .id(name)
                .debug_selector(|| name.into())
                .px(px(10.))
                .py(px(7.))
                .flex()
                .items_center()
                .gap(px(9.))
                .rounded(px(5.))
                .cursor_pointer()
                .map(|row| match used {
                    true => row.bg(Rgba { a: 0.12, ..theme.ink }).font_weight(FontWeight(650.)),
                    false => row.hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink })),
                })
                .child(icon(svg, theme.text + 5., theme.ink))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.part = part;
                    this.learning = None;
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
            .gap(px(26.))
            .child(self.group("when you join", joining))
            .child(self.group("during a call", during))
            .child(self.group("while you're in another app", away))
            .child(self.group("your link", self.links(cx)))
    }

    fn bar_part(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let places = div().flex().gap(px(4.)).children([("bottom", false), ("top", true)].map(|(name, top)| {
            self.segment(name, self.style.top == top).on_click(cx.listener(move |this, _, _, cx| this.pick_style(|style| style.top = top, cx)))
        }));
        let looks = vec![
            self.switch("bare", self.bare, "only icons", "no words beside them, also when the window has room. mute, camera and leave keep theirs.", |this, on, _, _| this.bare = on, cx),
            self.entry("where it is", "", places).into_any_element(),
        ];
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().text_color(self.theme.quiet).child("this is your bar in a call. drag things to where you want them, here or in the call itself."))
            .child(self.small_bar(window, cx))
            .child(self.group("how it looks", looks).mt(px(12.)))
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
            .gap(px(22.))
            .when(!held.is_empty(), |look| {
                let words = format!("your theme.toml sets {}, so that stays whatever you pick here.", recent::names(&held));
                look.child(div().text_color(self.theme.quiet).child(words))
            })
            .child(self.themes(cx))
            .child(self.group("text and window", rest))
    }

    fn key_row(&self, key: &'static Key, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let learning = self.learning.as_ref().filter(|learning| learning.name == key.name);
        let taken = learning.and_then(|learning| learning.taken.as_ref());
        let now = key.now(&self.keys);
        let (words, ink, edge) = match (learning, taken, &now) {
            (_, Some((stroke, _)), _) => (keys::show(stroke), theme.leave, theme.leave),
            (Some(_), ..) => ("press a key".into(), theme.accent, theme.accent),
            (_, _, Some(now)) => (keys::show(now), theme.ink, Rgba { a: 0.4, ..theme.ink }),
            _ => ("none".into(), theme.quiet, Rgba { a: 0.4, ..theme.ink }),
        };
        let name = key.name;
        let id = format!("key {name}");
        let face = div()
            .id(gpui::SharedString::from(id.clone()))
            .debug_selector(move || id)
            .min_w(px(28.))
            .px(px(8.))
            .py(px(2.))
            .flex()
            .justify_center()
            .rounded(px(4.))
            .border_1()
            .border_color(edge)
            .text_color(ink)
            .cursor_pointer()
            .hover(|face| face.bg(Rgba { a: 0.08, ..theme.ink }))
            .child(words)
            .on_click(cx.listener(move |this, _, _, cx| this.learn(name, cx)));
        let changed = self.keys.contains_key(name) && learning.is_none();
        let back = changed.then(|| {
            let id = format!("back {name}");
            div()
                .id(gpui::SharedString::from(id.clone()))
                .debug_selector(move || id)
                .p(px(4.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|back| back.bg(Rgba { a: 0.08, ..theme.ink }))
                .tooltip(tip(format!("back to {}", keys::show(&key.usual())), theme))
                .child(icon(icon::BACK, theme.text, theme.quiet))
                .on_click(cx.listener(move |this, _, _, cx| this.give_key(key, key.usual(), cx)))
        });
        let below = learning.map(|learning| match &learning.taken {
            Some((_, rival)) => div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap(px(6.))
                .child(div().text_color(theme.leave).child(format!("\u{201c}{}\u{201d} has that one.", rival.name)))
                .child(self.act("take key", "take it", true).px(px(8.)).py(px(2.)).on_click(cx.listener(|this, _, _, cx| this.take_key(cx))))
                .child(self.act("leave key", "leave it", true).px(px(8.)).py(px(2.)).on_click(cx.listener(|this, _, _, cx| {
                    this.learning = None;
                    cx.notify();
                }))),
            None => div().text_right().map(|below| match &learning.no {
                Some(why) => below.text_color(theme.leave).child(why.clone()),
                None => below.text_color(theme.quiet).child("esc to cancel, delete for no key"),
            }),
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().h(px(26.)).flex().items_center().gap(px(6.)).child(div().flex_1().min_w_0().child(name)).children(back).child(face))
            .children(below)
    }

    fn keys_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let stays = [("talk while muted", "hold space"), ("undo a line", "⌘Z"), ("put the tools away", "esc")];
        let mut column = |title: &'static str, draws: bool| {
            let rows: Vec<_> = KEYS.iter().filter(|key| key.draws == draws).map(|key| self.key_row(key, cx)).collect();
            div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(div().pb(px(4.)).text_size(px(theme.text + 2.)).font_weight(FontWeight(650.)).child(title)).child(
                div().flex().flex_col().gap(px(4.)).p(px(12.)).rounded(px(6.)).bg(theme.tints[0]).children(rows).when(!draws, |rows| {
                    rows.child(div().pt(px(12.)).flex().flex_col().children(stays.map(|(does, key)| {
                        div().h(px(22.)).flex().justify_between().text_color(theme.quiet).child(does).child(key)
                    })))
                }),
            )
        };
        let (call, draw) = (column("in a call", false), column("while you draw", true));
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().text_color(theme.quiet).child("click a key to change it. the single letters only work while you draw."))
            .child(div().flex().items_start().gap(px(20.)).child(call).child(draw))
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
        let (list, settings, usual, theme, part) = self.stage.update(cx, |stage, cx| {
            (stage.part_list(cx).into_any_element(), stage.settings(window, cx), stage.usual(cx), stage.theme.clone(), stage.part)
        });
        if part != self.part {
            self.part = part;
            self.scroll.set_offset(Point::default());
        }
        let (_, name, _) = PARTS.into_iter().find(|(its, ..)| *its == part).unwrap();
        let title = div().text_size(px(theme.text + 11.)).font_weight(FontWeight(theme.light)).child(name);
        let title = div().flex().items_center().justify_between().child(title).children(usual);
        let page = div()
            .id("page")
            .debug_selector(|| "page".into())
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(28.))
            .pt(px(38.))
            .pb(px(32.))
            .child(div().w_full().max_w(WIDTH).mx_auto().flex().flex_col().gap(px(20.)).child(title).child(settings));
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
