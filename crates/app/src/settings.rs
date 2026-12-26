//! The window for what stays the same from call to call.
use gpui::{
    App, Bounds, Context, Entity, FontWeight, IntoElement, Pixels, PromptButton, PromptLevel, Rgba, Stateful,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, div, point, prelude::*, px, size,
};

use crate::theme::{PALETTES, Style, Theme};
use crate::words::Able;
use crate::{Device, Stage, hidden, icon, recent};

const WIDTH: Pixels = px(520.);
/// Of the names of its parts.
const NAMES: Pixels = px(104.);
const SIZES: [(&str, Option<f32>); 3] = [("small", Some(12.)), ("normal", None), ("large", Some(15.))];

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

    /// The colors as they are in a call: someone, and their name.
    fn palette(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let (name, _) = PALETTES[i];
        let used = self.style.palette() == i;
        let its = Style { colors: Some(name.into()), ..Default::default() }.theme();
        let picture = div()
            .h(px(52.))
            .p(px(5.))
            .rounded(px(5.))
            .bg(its.base)
            .border_1()
            .border_color(Rgba { a: 0.25, ..theme.ink })
            .child(
                div().size_full().p(px(4.)).flex().items_end().justify_between().rounded(px(2.)).bg(its.tints[0]).children(
                    [(px(26.), its.accent), (px(12.), its.leave)]
                        .map(|(width, color)| div().w(width).h(px(8.)).rounded(px(2.)).bg(color)),
                ),
            );
        div()
            .id(name)
            .debug_selector(|| name.into())
            .flex_1()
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
                    .child(name),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.pick_style(|style| style.colors = Some(name.into()), cx);
            }))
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

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let part = |name: &'static str| {
            div().flex().child(div().flex_none().w(NAMES).py(px(5.)).text_color(theme.quiet).child(name))
        };
        let side = || div().flex_1().min_w_0().flex().flex_col();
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
            .px(px(24.))
            .pt(px(10.))
            .pb(px(24.))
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
                part("look").child(
                    side()
                        .gap(px(8.))
                        .child(div().ml(px(-5.)).flex().gap(px(4.)).children((0..PALETTES.len()).map(|i| self.palette(i, cx))))
                        .child(self.sizes(cx))
                        .child(self.check(
                            "clear",
                            self.style.clear,
                            "let the desktop show through",
                            |this, on, _, cx| this.pick_style(|style| style.clear = on, cx),
                            cx,
                        ))
                        .when(Theme::path().exists(), |side| {
                            side.child(div().text_color(theme.quiet).child("your theme.toml has the last word."))
                        }),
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
            .child(
                part("links").child(
                    side()
                        .gap(px(6.))
                        .child(div().flex().gap(px(8.)).child(renew).child(clear))
                        .child(self.check("waits", self.waits, "show who's at my link over other apps", |this, on, _, cx| {
                            this.waits = on;
                            this.before(cx);
                        }, cx)),
                ),
            )
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (settings, theme) = self.0.update(cx, |stage, cx| (stage.settings(cx), stage.theme.clone()));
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
            .child(div().w_full().child(header).child(settings))
    }
}
