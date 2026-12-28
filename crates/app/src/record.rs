//! Recording the call: asking everyone, being asked, and what says that it goes on. Who said yes
//! and when it runs is up to `call`.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use call::{At, Keep, Rec};
use gpui::{Anchor, Context, Div, FontWeight, IntoElement, Pixels, Point, Rgba, Stateful, Task, Window, anchored, deferred, div, prelude::*, px, rgb};

use crate::folder::Folder;
use crate::motion::Fade;
use crate::theme::{CORNER, Edge};
use crate::{FADE_IN, Look, Stage, ended, icon, recent, tools};

const RED: u32 = 0xff5a4c;
/// How high the question is.
const HIGH: f32 = 96.;
/// Someone who hasn't answered for this long may not have been asked.
const LONG: Duration = Duration::from_secs(15);
/// Whoever comes back says yes again by themselves, so it isn't worth a word until then.
const SOON: Duration = Duration::from_millis(1500);

pub struct Tape {
    pub rec: Option<Rec>,
    /// When it last went on, paused or began to ask.
    since: Instant,
    pub keep: Keep,
    /// What to keep is being picked.
    pub picking: bool,
    /// Who said yes is on show.
    pub open: bool,
    /// The one we said no to.
    no: Option<u64>,
    /// We ended it, so there is nothing to explain.
    stopped: bool,
    clock: Option<Task<()>>,
    /// How much of the question shows.
    pub slide: Fade,
    /// Where the one that is asked for or runs goes.
    pub folder: Option<Folder>,
    /// Those of the last call that are over.
    pub done: Vec<Folder>,
    /// How saving a copy of one went.
    pub exported: Option<&'static str>,
    /// Saves what is drawn on a screen, once nobody draws for a moment.
    pub pages: HashMap<Option<String>, Task<()>>,
    /// Local identity of a recording, even if two requests have the same timestamp.
    pub generation: u64,
}

impl Default for Tape {
    fn default() -> Self {
        Self {
            rec: None,
            since: Instant::now(),
            keep: Keep { chat: true, words: false, drawings: true },
            picking: false,
            open: false,
            no: None,
            stopped: false,
            clock: None,
            slide: Fade::still(0.),
            folder: None,
            done: Vec::new(),
            exported: None,
            pages: HashMap::new(),
            generation: 0,
        }
    }
}

impl Tape {
    /// The call is.
    pub fn over(&mut self) {
        *self = Self { keep: self.keep, done: std::mem::take(&mut self.done), generation: self.generation, ..Self::default() };
    }

    /// A fresh request gets its own identity. Pending pages cannot outlive an active period.
    fn drawing_changed(&mut self, old: Option<&Rec>) {
        let identity = |rec: Option<&Rec>| rec.map(|rec| (rec.by.clone(), rec.n));
        let period = |rec: Option<&Rec>| rec.map(|rec| (rec.at, rec.turn));
        if identity(old) != identity(self.rec.as_ref()) {
            self.generation += 1;
            self.pages.clear();
        } else if period(old) != period(self.rec.as_ref()) {
            self.pages.clear();
        }
    }

    fn drawing_period(&self, us: &str) -> Option<(u64, u64)> {
        let rec = self.rec.as_ref()?;
        (rec.by == us && rec.at == At::On && rec.keep.drawings).then_some((self.generation, rec.turn))
    }

    /// How much is recorded.
    pub fn time(&self) -> Duration {
        let ms = self.rec.as_ref().map_or(0, |rec| rec.ms);
        Duration::from_millis(ms) + self.running().unwrap_or_default()
    }

    /// How long it has gone on for without a pause.
    fn running(&self) -> Option<Duration> {
        self.rec.as_ref().filter(|rec| rec.at == At::On).map(|_| self.since.elapsed())
    }
}

/// On a clock: 0:07, 12:04 or 1:02:33.
pub fn clock(time: Duration) -> String {
    let (minutes, seconds) = (time.as_secs() / 60, time.as_secs() % 60);
    match minutes / 60 {
        0 => format!("{minutes}:{seconds:02}"),
        hours => format!("{hours}:{:02}:{seconds:02}", minutes % 60),
    }
}

/// Everything in `keep` besides the picture and the sound.
fn extras(keep: Keep) -> Vec<&'static str> {
    [(keep.chat, "the chat"), (keep.words, "the captions"), (keep.drawings, "what people draw")].into_iter().filter(|(kept, _)| *kept).map(|(_, words)| words).collect()
}

fn list(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [more @ .., last] => format!("{} and {last}", more.join(", ")),
    }
}

/// What the line over the bar is about.
#[derive(Clone, Copy, PartialEq)]
enum Question {
    /// Whether we may be recorded.
    Us,
    /// We wait for others to say so.
    Them,
}

impl Stage {
    /// Whether it is ours.
    pub fn ours(&self, rec: &Rec) -> bool {
        rec.by == self.drawing.us
    }

    /// What everyone sees changed.
    pub fn taped(&mut self, rec: Option<Rec>, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.tape.rec, rec);
        self.tape.drawing_changed(old.as_ref());
        let turn = |rec: &Option<Rec>| rec.as_ref().map(|rec| (rec.n, rec.at, rec.ms));
        if turn(&old) != turn(&self.tape.rec) {
            self.tape.since = Instant::now();
        }
        match (&old, &self.tape.rec) {
            (None, Some(_)) => {
                self.tape.stopped = false;
                self.tape.clock = Some(cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        if this.update(cx, |_, cx| cx.notify()).is_err() {
                            return;
                        }
                    }
                }));
                if self.question() == Some(Question::Us) {
                    self.greet();
                }
            }
            (Some(old), None) => {
                self.tape.clock = None;
                self.tape.open = false;
                // It never became one.
                self.tape.folder.take().inspect(Folder::settle);
                if self.ours(old) && !self.tape.stopped && self.failed.is_none() {
                    let why = match old.at {
                        At::Asking => "someone said no, so it isn't recorded",
                        _ => "someone took back their yes, so recording stopped",
                    };
                    self.fail(why, cx);
                }
            }
            _ => {}
        }
        self.stir(cx);
    }

    /// Those who haven't said yes, besides us.
    fn unasked(&self, rec: &Rec) -> Vec<String> {
        self.tiles.iter().filter(|tile| !tile.missing && !rec.yes.contains(&tile.id)).map(|tile| tile.name.clone()).collect()
    }

    fn question(&self) -> Option<Question> {
        let rec = self.tape.rec.as_ref().filter(|_| self.in_call())?;
        if self.ours(rec) {
            let due = rec.at == At::Asking || rec.at == At::Paused && self.tape.since.elapsed() >= SOON;
            return (due && !self.unasked(rec).is_empty()).then_some(Question::Them);
        }
        (!rec.yes.contains(&self.drawing.us) && self.tape.no != Some(rec.n)).then_some(Question::Us)
    }

    /// What the small windows say of the question. A click on them brings the app back to answer it.
    pub fn small_question(&self) -> Option<(String, &'static str)> {
        let rec = self.tape.rec.as_ref()?;
        Some(match self.question()? {
            Question::Us if rec.at == At::Asking => (format!("{} wants to record", self.maker(rec)), "click to say yes or no."),
            Question::Us => (format!("{} is recording", self.maker(rec)), "it's paused. click to say yes or no."),
            Question::Them => (format!("waiting for {}", recent::names(&self.unasked(rec))), "nothing is saved until they say yes."),
        })
    }

    /// Whether anything of it needs the bars.
    pub fn taping(&self) -> bool {
        self.tape.picking || self.tape.open || self.question().is_some()
    }

    /// Moves the question in or out. Returns how high it is now.
    pub fn question_height(&mut self, reduce_motion: bool, window: &Window) -> Pixels {
        let now = Instant::now();
        let to = if self.question().is_some() { 1. } else { 0. };
        match reduce_motion {
            true => self.tape.slide = Fade::still(to),
            false => self.tape.slide.go(to, FADE_IN * 2, now),
        }
        if !self.tape.slide.settled(now) {
            window.request_animation_frame();
        }
        px((HIGH * self.tape.slide.at(now)).round())
    }

    fn start_recording(&mut self, cx: &mut Context<Self>) {
        self.tape.picking = false;
        self.failed = None;
        let folder = Folder::new(self.at_space().map_or("call", |i| &self.spaces[i].name), self.tape.keep);
        self.call.record(self.tape.keep, folder.place());
        self.tape.folder = Some(folder);
        cx.notify();
    }

    /// Our recording is over, and its file closed.
    pub fn recorded(&mut self, ms: u64, trouble: Option<String>, cx: &mut Context<Self>) {
        if let Some(e) = &trouble {
            eprintln!("record: {e}");
            // Stays, as whoever looks away for a moment would think it still records.
            self.failed = Some(("your mac couldn't write any more of the recording, so it stopped".into(), Task::ready(())));
            self.stir(cx);
        }
        if let Some(mut folder) = self.tape.folder.take() {
            folder.finish(ms, trouble.is_some());
            self.tape.done.push(folder);
        }
    }

    /// Where things go that are kept with the picture, if we record right now: how far it is, and
    /// for how long it has gone on.
    pub fn taping_into(&mut self) -> Option<(&mut Folder, Duration, Duration)> {
        let rec = self.tape.rec.as_ref()?;
        let (at, running) = (self.tape.time(), self.tape.running()?);
        let folder = if self.ours(rec) { self.tape.folder.as_mut() } else { None };
        Some((folder?, at, running))
    }

    /// Recording identity and uninterrupted period, for drawing snapshots.
    pub fn drawing_period(&self) -> Option<(u64, u64)> {
        self.tape.folder.as_ref()?;
        self.tape.drawing_period(&self.drawing.us)
    }

    pub fn tape_words(&mut self, who: Option<&str>, phrase: &call::Phrase) {
        if let Some((folder, at, running)) = self.taping_into() {
            folder.phrase(who, phrase, at, running);
        }
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.tape.stopped = true;
        self.tape.open = false;
        self.call.stop_recording();
        cx.notify();
    }

    fn agree(&mut self, yes: bool, cx: &mut Context<Self>) {
        self.tape.no = self.tape.rec.as_ref().filter(|_| !yes).map(|rec| rec.n);
        self.tape.open = false;
        self.call.answer(yes);
        cx.notify();
    }

    /// Only for whoever started the call.
    pub fn record_button(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.hosting() {
            return None;
        }
        let (word, look) = match &self.tape.rec {
            Some(rec) if self.ours(rec) => (if rec.at == At::Asking { "stop asking" } else { "stop recording" }, Look::Off),
            _ if self.tape.picking => ("record", Look::Open),
            _ => ("record", Look::Plain),
        };
        let button = self.short("record", icon::RECORD, word, look, window);
        let usable = self.state == call::State::Connected && self.tape.rec.as_ref().is_none_or(|rec| self.ours(rec));
        let button = match usable {
            true => button.on_click(cx.listener(|this, _, _, cx| match this.tape.rec {
                Some(_) => this.stop_recording(cx),
                None => {
                    this.tape.picking = !this.tape.picking;
                    cx.notify();
                }
            })),
            false => button.opacity(0.45).cursor_default(),
        };
        Some(div().relative().child(button).children(self.tape.picking.then(|| self.record_panel(window, cx))))
    }

    fn record_panel(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let (spot, corner) = match theme.bar_at {
            Edge::Bottom => (div().top(px(-6.)), Anchor::BottomLeft),
            Edge::Top => (div().bottom(px(-6.)), Anchor::TopLeft),
        };
        let keep = self.tape.keep;
        let panel = self
            .panel()
            .w(px(300.))
            .p(px(14.))
            .child(div().text_size(px(theme.head())).font_weight(FontWeight(600.)).child("record this call"))
            .child(div().mt(px(2.)).text_color(theme.quiet).child("it starts once everyone says yes. the file stays on this mac."))
            .child(
                div()
                    .mt(px(12.))
                    .pt(px(10.))
                    .border_t_1()
                    .border_color(Rgba { a: 0.14, ..theme.ink })
                    .child(div().text_color(theme.quiet).child("also keep"))
                    .child(self.check("keep chat", keep.chat, "the chat", |this, on, _, _| this.tape.keep.chat = on, cx))
                    .child(self.check("keep words", keep.words, "the captions", |this, on, _, _| this.tape.keep.words = on, cx))
                    .when(keep.words, |panel| {
                        panel.child(div().ml(px(26.)).mb(px(4.)).text_color(theme.quiet).child("of those who have their mac write down what they say."))
                    })
                    .child(self.check("keep drawings", keep.drawings, "what people draw", |this, on, _, _| this.tape.keep.drawings = on, cx)),
            )
            .child(self.main_act("ask", "ask everyone").mt(px(10.)).text_center().on_click(cx.listener(|this, _, _, cx| this.start_recording(cx))));
        let panel = anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(panel);
        spot.absolute().left_0().child(deferred(self.backdrop(window, cx))).child(deferred(panel).priority(1))
    }

    /// The line over the bar, `height` of it. The people make room.
    pub fn question_line(&self, height: Pixels, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if height == px(0.) {
            return None;
        }
        let line = Rgba { a: 0.14, ..self.theme.ink };
        let inner = self.question().zip(self.tape.rec.as_ref()).map(|(question, rec)| self.asked_line(question, rec, window, cx));
        Some(div().flex_none().h(height).overflow_hidden().child(
            div().h(px(HIGH)).px(px(20.)).border_y_1().border_color(line).flex().items_center().gap(px(24.)).children(inner.into_iter().flatten()),
        ))
    }

    fn asked_line(&self, question: Question, rec: &Rec, window: &Window, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let theme = &self.theme;
        let waiting = recent::names(&self.unasked(rec));
        let by = self.maker(rec);
        let (title, about) = match question {
            Question::Us => {
                let all: Vec<_> = ["the picture", "the sound"].into_iter().chain(extras(rec.keep)).collect();
                let all = format!("{} would be saved on {by}'s mac.", list(&all));
                match rec.at {
                    At::Asking => (format!("{by} wants to record this call"), format!("{all} if you say no, the call goes on as it is.")),
                    _ => (format!("{by} is recording this call"), format!("it's paused until you say yes. {all} if you say no, only the recording ends.")),
                }
            }
            Question::Them if self.tape.since.elapsed() >= LONG => (
                format!("waiting for {waiting} to say yes"),
                "an old aerogel can't ask them. if theirs is one, you can't record while they're here.".into(),
            ),
            Question::Them if rec.at == At::Asking => (format!("waiting for {waiting} to say yes"), "then it starts. nothing is saved until then.".into()),
            Question::Them => (format!("waiting for {waiting} to say yes"), "recording is paused. nothing is saved until then.".into()),
        };
        let words = div()
            .flex_1()
            .min_w_0()
            .child(div().truncate().text_size(px(theme.lead())).font_weight(FontWeight(300.)).child(title))
            .child(div().mt(px(2.)).text_color(theme.quiet).child(about));
        let said = |id: &str| rec.yes.iter().any(|yes| yes == id);
        let people: Vec<_> = self.tiles.iter().filter(|tile| !tile.missing).map(|tile| (tile.tint, said(&tile.id))).chain([(0, said(&self.drawing.us))]).collect();
        let count = people.iter().filter(|(_, yes)| *yes).count();
        let blocks = people.iter().take(6).map(|(tint, yes)| ended::person(theme.person(*tint), false, 22., Point::default()).opacity(if *yes { 1. } else { 0.3 }));
        let tally = div()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(5.))
            .child(div().flex().gap(px(4.)).children(blocks))
            .child(div().text_color(theme.quiet).child(format!("{count} of {} said yes", people.len())));
        let buttons = div().flex_none().flex().gap(px(8.)).text_size(px(theme.head()));
        let buttons = match question {
            Question::Us => buttons
                .child(self.big_button("say yes", None, "yes, that's fine", true).on_click(cx.listener(|this, _, _, cx| this.agree(true, cx))))
                .child(self.big_button("say no", None, "no", false).on_click(cx.listener(|this, _, _, cx| this.agree(false, cx)))),
            Question::Them => {
                let word = if rec.at == At::Asking { "stop asking" } else { "stop recording" };
                buttons.child(self.big_button("stop asking", None, word, false).on_click(cx.listener(|this, _, _, cx| this.stop_recording(cx))))
            }
        };
        let roomy = window.viewport_size().width >= px(840.);
        [Some(words.into_any_element()), roomy.then(|| tally.into_any_element()), Some(buttons.into_any_element())].into_iter().flatten().collect()
    }

    /// Whose Mac it is on.
    fn maker(&self, rec: &Rec) -> String {
        self.tiles.iter().find(|tile| tile.id == rec.by).map_or("someone".into(), |tile| tile.name.clone())
    }

    /// The red dot of a recording that runs, or a hollow one.
    pub fn dot(&self, size: f32) -> Div {
        let on = self.tape.rec.as_ref().is_some_and(|rec| rec.at == At::On);
        let dot = div().flex_none().size(px(size)).rounded_full();
        if on { dot.bg(rgb(RED)) } else { dot.border_2().border_color(rgb(RED)) }
    }

    /// How far it is.
    pub fn dot_words(&self) -> Option<String> {
        Some(match self.tape.rec.as_ref()?.at {
            At::Asking => "asking".into(),
            At::On => clock(self.tape.time()),
            At::Paused => "paused".into(),
        })
    }

    /// Stands in the header for as long as there is a recording, and doesn't fade with it.
    pub fn record_dot(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        // Until we have said yes there is the question.
        let rec = self.tape.rec.as_ref().filter(|rec| self.in_call() && (rec.at != At::Asking || rec.yes.contains(&self.drawing.us)))?;
        let theme = &self.theme;
        let button: Stateful<Div> = div()
            .id("recording")
            .debug_selector(|| "recording".into())
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .py(px(3.))
            .rounded(px(CORNER))
            .cursor_pointer()
            .hover(|button| button.bg(Rgba { a: 0.08, ..theme.ink })).active(|button| button.bg(Rgba { a: 0.16, ..theme.ink }))
            .font_weight(FontWeight(600.))
            .child(self.dot(9.))
            // Holds still while the numbers change.
            .child(div().min_w(px(theme.text * 2.6)).children(self.dot_words()))
            .when(!self.tape.open, |button| button.tooltip(tools::tip("who said yes", theme)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tape.open = !this.tape.open;
                cx.notify();
            }));
        let panel = self.tape.open.then(|| {
            let panel = anchored().anchor(Anchor::TopLeft).snap_to_window_with_margin(px(8.)).child(self.said_panel(rec, cx));
            div().absolute().left_0().bottom(px(-6.)).child(deferred(self.backdrop(window, cx))).child(deferred(panel).priority(1))
        });
        Some(div().absolute().top_0().left(px(76.)).h(px(theme.header)).flex().items_center().child(div().relative().child(button).children(panel)))
    }

    fn said_panel(&self, rec: &Rec, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let ours = self.ours(rec);
        let (by, on) = match ours {
            true => ("you're".into(), "this mac".into()),
            false => (format!("{} is", self.maker(rec)), format!("{}'s mac", self.maker(rec))),
        };
        let title = match rec.at {
            At::Asking => format!("{by} asking to record"),
            At::On => format!("{by} recording"),
            At::Paused => "recording is paused".into(),
        };
        let waiting = self.unasked(rec);
        let extras = extras(rec.keep);
        let about = match rec.at {
            At::On if extras.is_empty() => format!("it's saved on {on}, and nowhere else."),
            At::On => format!("it's saved on {on}, with {}.", list(&extras)),
            _ if waiting.is_empty() => "nothing is saved right now.".into(),
            _ => format!("nothing is saved until {} said yes.", match &waiting[..] {
                [one] => format!("{one} has"),
                _ => "everyone has".into(),
            }),
        };
        let everyone = [("you".to_string(), 0, &self.drawing.us)].into_iter().chain(self.tiles.iter().filter(|tile| !tile.missing).map(|tile| (tile.name.clone(), tile.tint, &tile.id)));
        let rows = everyone.map(|(name, tint, id)| {
            let yes = rec.yes.contains(id);
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .py(px(3.))
                .child(ended::person(theme.person(tint), false, 20., Point::default()))
                .child(div().flex_1().min_w_0().truncate().child(name))
                .child(div().flex_none().text_color(theme.quiet).child(if yes { "said yes" } else { "not yet" }))
        });
        let act = match ours {
            true => self.act("stop recording", if rec.at == At::Asking { "stop asking" } else { "stop recording" }, true).on_click(cx.listener(|this, _, _, cx| this.stop_recording(cx))),
            false => self.act("take back", "take back my yes", true).on_click(cx.listener(|this, _, _, cx| this.agree(false, cx))),
        };
        let note = match ours {
            true => None,
            false if rec.at == At::Asking => Some("then it isn't recorded. the call goes on.".into()),
            false => Some(format!("recording stops for everyone. the call doesn't. {} keeps what's saved so far.", self.maker(rec))),
        };
        self.panel()
            .w(px(280.))
            .p(px(14.))
            .child(div().text_size(px(theme.head())).font_weight(FontWeight(600.)).child(title))
            .child(div().mt(px(2.)).text_color(theme.quiet).child(about))
            .child(
                div().id("said").mt(px(10.)).pt(px(7.)).max_h(px(190.)).overflow_y_scroll().border_t_1().border_color(Rgba { a: 0.14, ..theme.ink }).children(rows),
            )
            .child(act.mt(px(10.)).text_center())
            .children(note.map(|note: String| div().mt(px(8.)).text_color(theme.quiet).child(note)))
    }
}

#[test]
fn a_clock_reads_like_one() {
    for (seconds, want) in [(0, "0:00"), (7, "0:07"), (724, "12:04"), (3753, "1:02:33")] {
        assert_eq!(clock(Duration::from_secs(seconds)), want);
    }
}

#[test]
fn says_all_that_is_kept() {
    let keep = Keep { chat: true, words: true, drawings: true };
    assert_eq!(list(&extras(keep)), "the chat, the captions and what people draw");
    assert_eq!(list(&extras(Keep { words: false, drawings: false, ..keep })), "the chat");
    assert_eq!(list(&extras(Keep::default())), "");
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_periods_do_not_cross_recordings_or_pauses() {
        let mut tape = Tape::default();
        let rec = Rec {
            by: "us".into(), n: 1, keep: Keep { drawings: true, ..Default::default() },
            at: At::On, ms: 0, yes: vec!["us".into()], turn: 1,
        };
        let change = |tape: &mut Tape, next| {
            let old = std::mem::replace(&mut tape.rec, next);
            tape.drawing_changed(old.as_ref());
        };
        change(&mut tape, Some(rec.clone()));
        let first = tape.drawing_period("us").unwrap();
        assert_eq!(tape.drawing_period("guest"), None);
        change(&mut tape, Some(Rec { at: At::Paused, turn: 2, ..rec.clone() }));
        assert_eq!(tape.drawing_period("us"), None);
        change(&mut tape, Some(Rec { turn: 3, ..rec.clone() }));
        let resumed = tape.drawing_period("us").unwrap();
        assert_eq!(resumed.0, first.0, "same recording");
        assert_ne!(resumed, first, "old pending still cannot cross a pause");
        change(&mut tape, None);
        change(&mut tape, Some(rec));
        assert_ne!(tape.drawing_period("us").unwrap().0, first.0, "new recording, even with same timestamp");
    }
}
