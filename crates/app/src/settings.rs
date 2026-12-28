//! The window for what stays the same from call to call.
use std::time::Duration;

use gpui::{
    App, Bounds, Context, Entity, FontWeight, IntoElement, Pixels, Point, PromptButton, PromptLevel, Rgba, Stateful,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, div, point, prelude::*, px, size,
};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSColor, NSColorPanel, NSColorSpace};

use crate::ended::hex;
use crate::keys::{KEYS, Key};
use crate::theme::{OWN, PALETTES, Style, Theme};
use crate::tools::tip;
use crate::words::Able;
use crate::{Device, Stage, ended, hidden, icon, keys, recent, theme};

const WIDTH: Pixels = px(760.);
/// Of the list of its parts.
const LIST: Pixels = px(148.);
/// Of the names of what is in a part.
const NAMES: Pixels = px(104.);
const SIZES: [(&str, Option<f32>); 3] = [("small", Some(12.)), ("normal", None), ("large", Some(15.))];

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Calls,
    Look,
    Keys,
    Links,
}

const PARTS: [(Part, &str, &[u8]); 4] = [
    (Part::Calls, "calls", icon::PHONE),
    (Part::Look, "look", icon::PALETTE),
    (Part::Keys, "keys", icon::KEYBOARD),
    (Part::Links, "links", icon::LINK),
];

pub struct Settings(Entity<Stage>);

/// Opens it, or brings it to the front.
pub fn open(stage: Entity<Stage>, cx: &mut App) {
    let open = stage.read(cx).settings;
    if open.is_some_and(|open| open.update(cx, |_, window, _| window.activate_window()).is_ok()) {
        return;
    }
    // It takes the height of what is in it once that is known.
    let bounds = Bounds::centered(None, size(WIDTH, px(440.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: WindowBackgroundAppearance::Opaque,
        show: !hidden(),
        focus: !hidden(),
        is_resizable: false,
        is_minimizable: false,
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(12.), px(11.))),
        }),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        stage.update(cx, |stage, cx| {
            stage.settings = Some(window.window_handle());
            stage.hark(false, cx);
        });
        cx.new(|cx| {
            cx.observe(&stage, |_, _, cx| cx.notify()).detach();
            Settings(stage)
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

    fn pick_style(&mut self, change: impl FnOnce(&mut Style), cx: &mut Context<Self>) {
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
            .child(div().h(px(54.)).flex().gap(px(2.)).children(people))
            .child(bar);
        div()
            .id(name)
            .debug_selector(|| name.into())
            .w(px(140.))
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
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().flex().flex_wrap().gap(px(5.)).children(PALETTES.map(|(name, _)| self.palette(name, name, cx))))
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
        let theme = &self.theme;
        div().flex().items_center().gap(px(4.)).child(div().mr(px(6.)).text_color(theme.quiet).child("text size")).children(SIZES.map(|(name, text)| {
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

    /// Sending what we say as text, or why not.
    fn words_row(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let quiet = |words: &'static str| div().min_w_0().py(px(5.)).text_color(self.theme.quiet).child(words);
        match self.able {
            Able::No => quiet("this mac can't write down what you say. that takes macos 26 on apple silicon.").into_any_element(),
            Able::Fetch | Able::Fetching | Able::Failed => {
                let fetching = self.able == Able::Fetching;
                let fetch = self.act("fetch words", if fetching { "fetching" } else { "get it from apple" }, !fetching).when(!fetching, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| {
                        this.hark(true, cx);
                        cx.notify();
                    }))
                });
                div().py(px(3.)).flex().items_center().gap(px(8.)).child(fetch.flex_none()).child(match self.able {
                    Able::Failed => quiet("that didn't work. check your internet and try again.").text_color(self.theme.leave),
                    _ => quiet("to send what you say as text. one download, and it stays on this mac."),
                }).into_any_element()
            }
            _ => self
                .check("words", self.writing, "send what i say as text, made on this mac", |this, on, _, cx| this.set_writing(on, cx), cx)
                .into_any_element(),
        }
    }

    fn part_list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        div().flex_none().w(LIST).px(px(8.)).flex().flex_col().gap(px(2.)).children(PARTS.map(|(part, name, svg)| {
            let used = self.part == part;
            div()
                .id(name)
                .debug_selector(|| name.into())
                .px(px(10.))
                .py(px(6.))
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

    fn settings(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.part {
            Part::Calls => self.calls_part(cx).into_any_element(),
            Part::Look => self.look_part(cx).into_any_element(),
            Part::Keys => self.keys_part(cx).into_any_element(),
            Part::Links => self.links_part(cx).into_any_element(),
        }
    }

    fn calls_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let part = |name: &'static str| {
            div().flex().child(div().flex_none().w(NAMES).py(px(5.)).text_color(theme.quiet).child(name))
        };
        let side = || div().flex_1().min_w_0().flex().flex_col();
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(
                part("joining").child(
                    side()
                        .child(self.check("start muted", self.muted, "start muted", |this, on, _, _| this.start_muted(on), cx))
                        .child(self.check("start unseen", self.unseen, "start with the camera off", |this, on, _, _| this.start_unseen(on), cx)),
                ),
            )
            .child(
                part("during calls").child(
                    side()
                        .child(self.check("fold", self.folds, "fold into bubbles when i switch apps", |this, on, _, _| this.folds = on, cx))
                        .child(self.check("film", self.film, "show whoever is talking instead of a grid", |this, on, _, cx| this.set_film(on, cx), cx))
                        .child(self.words_row(cx))
                        .child(self.check("chime", self.chimes, "play a sound when someone joins", |this, on, _, _| this.chimes = on, cx)),
                ),
            )
    }

    fn look_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let held = theme::held();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .when(!held.is_empty(), |look| {
                let words = format!("your theme.toml sets {}, so that stays whatever you pick here.", recent::names(&held));
                look.child(div().text_color(self.theme.quiet).child(words))
            })
            .child(self.themes(cx))
            .child(div().pt(px(6.)).child(self.sizes(cx)))
            .child(self.check(
                "clear",
                self.style.clear,
                "let the desktop show through",
                |this, on, _, cx| this.pick_style(|style| style.clear = on, cx),
                cx,
            ))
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
        let mut column = |title: &'static str, draws: bool| {
            let rows: Vec<_> = KEYS.iter().filter(|key| key.draws == draws).map(|key| self.key_row(key, cx)).collect();
            div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(div().pb(px(2.)).text_color(theme.quiet).child(title)).children(rows)
        };
        let (call, draw) = (column("in a call", false), column("while you draw", true));
        let stays = [("talk while muted", "hold space"), ("undo a line", "⌘Z"), ("put the tools away", "esc")]
            .map(|(does, key)| div().h(px(22.)).flex().justify_between().text_color(theme.quiet).child(does).child(key));
        let call = call.child(div().pt(px(12.)).flex().flex_col().children(stays));
        let any = !self.keys.is_empty();
        let back = self.act("usual keys", "back to the usual keys", any).flex_none().when(any, |button| {
            button.on_click(cx.listener(|this, _, _, cx| {
                this.keys.clear();
                this.rekey(cx);
            }))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(div().flex().gap(px(32.)).child(call).child(draw))
            .child(div().flex().items_center().gap(px(12.)).child(back).child(
                div().min_w_0().text_color(theme.quiet).child("click a key to change it. the single letters only work while you draw, never while you type."),
            ))
    }

    fn links_part(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().gap(px(8.)).child(renew).child(clear))
            .child(self.check("waits", self.waits, "show who's at my link over other apps", |this, on, _, cx| {
                this.waits = on;
                this.before(cx);
            }, cx))
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (list, settings, theme) = self.0.update(cx, |stage, cx| (stage.part_list(cx).into_any_element(), stage.settings(cx), stage.theme.clone()));
        let header = div()
            .h(px(36.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme.quiet)
            .child("settings");
        div()
            .size_full()
            .bg(theme.base)
            .font_family(theme.font.clone())
            .font_weight(FontWeight(theme.weight))
            .text_size(px(theme.text))
            .text_color(theme.ink)
            .on_children_prepainted(|parts, window, _| {
                let (now, height) = (window.bounds(), parts[0].size.height.ceil());
                if now.size.height != height {
                    window.set_bounds(Bounds::new(now.origin, size(WIDTH, height)), None);
                }
            })
            .child(div().w_full().child(header).child(
                div().pt(px(6.)).pb(px(24.)).min_h(px(260.)).flex().child(list).child(div().flex_1().min_w_0().pl(px(12.)).pr(px(20.)).child(settings)),
            ))
    }
}
