// The lists that open beside the mic and camera buttons.
use call::Choice;
use gpui::{
    Anchor, Context, Div, ElementId, FontWeight, IntoElement, MouseButton, Rgba, Stateful, Window, anchored,
    deferred, div, point, prelude::*, px,
};

use crate::kept::Kept;
use crate::theme::{CORNER, CORNER_LARGE, Edge, HIGH_LARGE};
use crate::{Device, Stage, icon};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Its list has the speakers too.
    Mic,
    Speaker,
    Camera,
}

pub struct Picker {
    kind: Kind,
    /// None until the call answers.
    choices: Option<Vec<(Kind, Vec<Choice>)>>,
}

impl Picker {
    pub fn new(kind: Kind) -> Self {
        Self { kind, choices: None }
    }

    pub fn fill(&mut self, mics: Vec<Choice>, cameras: Vec<Choice>, speakers: Vec<Choice>) {
        self.choices = Some(match self.kind {
            Kind::Mic | Kind::Speaker => vec![(Kind::Mic, mics), (Kind::Speaker, speakers)],
            Kind::Camera => vec![(Kind::Camera, cameras)],
        });
    }
}

/// Its own name, where macOS picks it.
fn plain(name: &str) -> &str {
    name.strip_prefix("system default (").and_then(|name| name.strip_suffix(')')).unwrap_or(name)
}

impl Stage {
    fn pick(&mut self, kind: Kind, id: String, keep: String) {
        // One that couldn't be used gets a fresh start with the new device.
        let revive = |device| match device {
            Device::Unavailable => Device::On,
            device => device,
        };
        match kind {
            Kind::Mic => {
                self.call.use_mic(id);
                self.join.mic_device = Some(keep);
                self.rewrite();
            }
            Kind::Speaker => {
                self.call.use_speaker(id);
                self.join.speaker_device = Some(keep);
            }
            Kind::Camera => {
                self.call.use_camera(id);
                self.join.camera_device = Some(keep);
                self.camera = revive(self.camera);
                self.call.set_camera(self.camera == Device::On);
            }
        }
        self.picker = None;
        self.call.list_devices();
        self.keep();
    }

    pub fn keep(&self) {
        self.kept().save();
    }

    pub fn kept(&self) -> Kept {
        let join = self.join.clone();
        Kept {
            mic: join.mic_device,
            camera: join.camera_device,
            speaker: join.speaker_device,
            original: join.original,
            stay: !self.folds,
            quiet: !self.chimes,
            chat: Some(self.chat.width.into()),
            tool: Some(self.drawing.tool as usize),
            sizes: Some(self.drawing.sizes.to_vec()),
            thick: false,
            color: self.drawing.color,
            muted: self.muted,
            unseen: self.unseen,
            grid: !self.film,
            noting: self.noting,
            words: self.writing,
            film_no_chat: !self.tape.keep.chat,
            film_words: self.tape.keep.words,
            film_no_drawings: !self.tape.keep.drawings,
            unwarned: !self.waits,
            third: Some(self.drawing.third as usize),
            bar: crate::bar::names(&self.bar),
            bare: self.bare,
            style: self.style.clone(),
            keys: self.keys.clone(),
        }
    }

    pub fn used(&mut self, mics: &[Choice], speakers: &[Choice]) {
        let used = |choices: &[Choice]| choices.iter().find(|choice| choice.used).cloned();
        let id = |using: &Option<[Option<Choice>; 2]>| using.as_ref().and_then(|[mic, _]| Some(mic.as_ref()?.id.clone()));
        let using = Some([used(mics), used(speakers)]);
        if id(&using) != id(&self.using) {
            self.audible = false;
        }
        self.using = using;
    }

    /// Before a call: the one in use, and a list of the others.
    pub fn device(&self, kind: Kind, window: &Window, cx: &mut Context<Self>) -> Div {
        let (i, id, none) = match kind {
            Kind::Speaker => (1, "pick speaker", "no speakers found"),
            _ => (0, "pick mic", "no microphones found"),
        };
        let name = self.using.as_ref().map(|using| match &using[i] {
            Some(choice) => plain(&choice.name).to_string(),
            None => none.into(),
        });
        let open = self.picker.as_ref().filter(|picker| picker.kind == kind).and_then(|picker| picker.choices.as_ref());
        div()
            .relative()
            .child(
                self.select(id, name.unwrap_or_default()).on_click(cx.listener(move |this, _, _, cx| {
                    this.picker = Some(Picker::new(kind));
                    this.call.list_devices();
                    cx.notify();
                })),
            )
            .children(open.map(|sections| {
                let list = anchored().snap_to_window_with_margin(px(8.)).child(self.list(&sections[i..=i], window, cx));
                div()
                    .absolute()
                    .top_full()
                    .mt(self.theme.px(4.))
                    .left_0()
                    .child(deferred(self.backdrop(window, cx)))
                    .child(deferred(list).priority(1))
            }))
    }

    /// What is picked, and that there is more.
    pub fn select(&self, id: &'static str, words: String) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .px(theme.px(10.))
            .h(theme.px(HIGH_LARGE))
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.px(8.))
            .rounded(theme.px(CORNER))
            .border_1()
            .border_color(Rgba { a: 0.4, ..theme.ink })
            .cursor_pointer()
            .hover(|button| button.bg(Rgba { a: 0.06, ..theme.ink }))
            .child(div().min_w_0().truncate().min_h(px(theme.text * 1.6)).child(words))
            .child(icon(icon::DOWN, theme.icon_small(), theme.ink))
    }

    pub fn arrow(&self, id: &'static str) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .debug_selector(|| id.into())
            .px(theme.px(5.))
            .py(theme.px(8.))
            .rounded(theme.px(CORNER))
            .cursor_pointer()
            .hover(|arrow| arrow.bg(Rgba { a: 0.08, ..theme.ink })).active(|arrow| arrow.bg(Rgba { a: 0.16, ..theme.ink }))
            .child(icon(icon::CARET, theme.icon_small(), theme.ink))
    }

    /// The button with an arrow after it that opens the list.
    pub fn with_picker(
        &self,
        kind: Kind,
        button: Stateful<Div>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let id = match kind {
            Kind::Mic | Kind::Speaker => "pick mic",
            Kind::Camera => "pick camera",
        };
        let arrow = self.arrow(id).on_click(cx.listener(move |this, _, _, cx| {
                this.picker = Some(Picker::new(kind));
                this.call.list_devices();
                cx.notify();
            }));
        let open = self.picker.as_ref().filter(|picker| picker.kind == kind);
        let choices = open.and_then(|picker| picker.choices.as_ref());
        div()
            .relative()
            .flex()
            .items_center()
            .child(button.pr(theme.px(5.)))
            .child(arrow)
            .when(kind == Kind::Mic, |mic| mic.child(div().w(self.mic_slack(window))))
            .children(choices.map(|choices| {
                let backdrop = self.backdrop(window, cx);
                let (spot, corner) = match theme.bar_at {
                    Edge::Bottom => (div().top(px(-6.)), Anchor::BottomLeft),
                    Edge::Top => (div().bottom(px(-6.)), Anchor::TopLeft),
                };
                let list = anchored()
                    .anchor(corner)
                    .snap_to_window_with_margin(px(8.))
                    .child(self.list(choices, window, cx));
                spot.absolute()
                    .left_0()
                    .child(deferred(backdrop))
                    .child(deferred(list).priority(1))
            }))
    }

    /// Closes whatever a button opened. Whether anything was.
    pub fn put_away(&mut self, cx: &mut Context<Self>) -> bool {
        let picked = self.picker.take().is_some() | self.asked.take().is_some() | self.bar_asked.take().is_some();
        let open = [
            &mut self.inviting,
            &mut self.asking_share,
            &mut self.tape.picking,
            &mut self.tape.open,
            &mut self.reacting,
            &mut self.missing,
            &mut self.drawing.inking,
            &mut self.drawing.more,
        ];
        let open = open.into_iter().fold(picked, |any, open| any | std::mem::take(open));
        cx.notify();
        open
    }

    /// Under an open list, over the rest: a click anywhere else only closes it.
    pub fn backdrop(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let size = window.viewport_size();
        anchored().position(point(px(0.), px(0.))).child(
            div()
                .w(size.width)
                .h(size.height)
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| _ = this.put_away(cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| _ = this.put_away(cx))),
        )
    }

    /// What a right click on someone offers whoever started the call.
    pub fn removal(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let theme = &self.theme;
        let (id, spot) = self.asked.clone()?;
        let stop = self.shares.iter().find(|share| share.id == id).map(|share| div().px(px(12.)).child(self.stop_row(share, cx)));
        let tile = self.tiles.iter().find(|tile| tile.id == id)?;
        let (it, helps) = (id.clone(), tile.helps);
        let help = div()
            .id("cohost")
            .debug_selector(|| "cohost".into())
            .max_w(px(260.))
            .px(px(12.))
            .py(px(5.))
            .rounded(px(CORNER))
            .cursor_pointer()
            .hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink })).active(|row| row.bg(Rgba { a: 0.16, ..theme.ink }))
            .map(|row| match helps {
                true => row.child(div().truncate().child(format!("{} is a co-host", tile.name))).child(div().text_color(theme.quiet).child("take that back")),
                false => row
                    .child(div().truncate().child(format!("make {} a co-host", tile.name)))
                    .child(div().text_color(theme.quiet).child("they can let people in, too")),
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.failed = None;
                this.call.cohost(it.clone(), !helps);
                this.asked = None;
                cx.notify();
            }));
        let row = div()
            .id("remove")
            .max_w(px(260.))
            .px(px(12.))
            .py(px(5.))
            .rounded(px(CORNER))
            .cursor_pointer()
            .text_color(theme.leave)
            .hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink })).active(|row| row.bg(Rgba { a: 0.16, ..theme.ink }))
            .child(div().truncate().child(format!("remove {}", tile.name)))
            // Or they'd walk back in with the link they still have.
            .when(!self.shut, |row| row.child(div().text_color(theme.quiet).child("and lock the call")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.failed = None;
                this.call.remove(id.clone());
                this.asked = None;
                cx.notify();
            }));
        let menu = anchored().position(spot).snap_to_window_with_margin(px(8.)).child(self.panel().children(stop).child(help).child(row));
        Some(div().absolute().child(deferred(self.backdrop(window, cx))).child(deferred(menu).priority(1)))
    }

    pub fn panel(&self) -> Div {
        let theme = &self.theme;
        div()
            .occlude()
            .p(px(4.))
            .rounded(px(CORNER_LARGE))
            .border_1()
            .border_color(Rgba { a: 0.14, ..theme.ink })
            .bg(theme.base)
            .font_family(theme.font.clone())
            .font_weight(FontWeight(theme.weight))
            .text_size(px(theme.text))
            .text_color(theme.ink)
    }

    fn list(&self, sections: &[(Kind, Vec<Choice>)], window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let line = Rgba { a: 0.14, ..theme.ink };
        // Without a picture macOS has nothing to change.
        let effects = self.camera == Device::On
            && sections.iter().flat_map(|(_, choices)| choices).any(|choice| choice.used && choice.effects);
        self.panel()
            .id("device list")
            .max_w(px(420.).min(window.viewport_size().width - px(16.)))
            .max_h(window.viewport_size().height - px(96.))
            .overflow_y_scroll()
            .children(sections.iter().enumerate().map(|(i, (kind, choices))| {
                div()
                    .when(i > 0, |section| section.mt(px(4.)).pt(px(4.)).border_t_1().border_color(line))
                    .when(sections.len() > 1, |section| {
                        let name = if *kind == Kind::Mic { "microphone" } else { "speaker" };
                        section.child(div().px(px(8.)).pt(px(3.)).text_color(theme.quiet).child(name))
                    })
                    .child(self.section(*kind, choices, cx))
                    .when(*kind == Kind::Mic, |section| section.child(self.sound(cx)))
            }))
            .when(effects, |list| {
                let background = self
                    .choice("background")
                    .debug_selector(|| "background".into())
                    .child(icon(icon::BACKGROUND, theme.text, theme.ink))
                    .child("blur or change background")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.picker = None;
                        call::show_effects();
                        cx.notify();
                    }));
                list.child(div().mt(px(4.)).pt(px(4.)).border_t_1().border_color(line).child(background))
            })
    }

    /// How others hear this microphone.
    fn sound(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let ways = [
            ("voice", "clears up noise and echo. best for talking."),
            ("original sound", "nothing is changed, so a piano sounds like one. use headphones."),
        ];
        div()
            .mt(px(4.))
            .pt(px(4.))
            .border_t_1()
            .border_color(Rgba { a: 0.14, ..theme.ink })
            .child(div().px(px(8.)).pt(px(3.)).text_color(theme.quiet).child("how you sound"))
            .children(ways.into_iter().enumerate().map(|(i, (name, about))| {
                let original = i == 1;
                self.choice(name)
                    .debug_selector(|| name.into())
                    .items_start()
                    .child(div().size(px(theme.text)).mt(px(3.)).when(self.join.original == original, |mark| {
                        mark.child(icon(icon::CHECK, theme.text, theme.ink))
                    }))
                    .child(div().w(px(theme.text * 17.)).child(name).child(div().text_color(theme.quiet).child(about)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.join.original = original;
                        this.call.set_original(original);
                        this.picker = None;
                        this.keep();
                        cx.notify();
                    }))
            }))
    }

    pub fn choice(&self, id: impl Into<ElementId>) -> Stateful<Div> {
        let theme = &self.theme;
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(theme.px(8.))
            .pl(theme.px(8.))
            .pr(theme.px(14.))
            .py(theme.px(5.))
            .rounded(theme.px(CORNER))
            .cursor_pointer()
            .hover(|row| row.bg(Rgba { a: 0.08, ..theme.ink })).active(|row| row.bg(Rgba { a: 0.16, ..theme.ink }))
    }

    fn section(&self, kind: Kind, choices: &[Choice], cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let (name, none) = match kind {
            Kind::Mic => ("mic", "no microphones found"),
            Kind::Speaker => ("speaker", "no speakers found"),
            Kind::Camera => ("camera", "no cameras found"),
        };
        div()
            .when(choices.is_empty(), |list| {
                list.child(div().px(px(8.)).py(px(5.)).text_color(theme.quiet).child(none))
            })
            .children(choices.iter().enumerate().map(|(i, choice)| {
                let (id, keep) = (choice.id.clone(), choice.keep.clone());
                self.choice((name, i))
                    .debug_selector(|| format!("{name} {i}"))
                    .child(div().size(px(theme.text)).when(choice.used, |mark| {
                        mark.child(icon(icon::CHECK, theme.text, theme.ink))
                    }))
                    .child(div().min_w_0().truncate().child(choice.name.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pick(kind, id.clone(), keep.clone());
                        cx.notify();
                    }))
            }))
    }
}
