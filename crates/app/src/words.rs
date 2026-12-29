//! What people say, as text. Each Mac writes down only its own microphone (words.swift) and sends
//! the phrases, so words can't land in the wrong mouth. They are shown with whoever said them, and
//! the last two minutes can be read again. None of it is in a file, unless everyone said yes to a
//! recording with the captions.
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use call::Phrase;
use futures_channel::mpsc::UnboundedSender;
use futures_util::StreamExt;
use gpui::{Anchor, Bounds, Context, Div, FontWeight, IntoElement, Rgba, Window, anchored, deferred, div, prelude::*, px};

use crate::theme::{CORNER, Edge};
use crate::{Device, Look, Stage, TALKING, Tile, icon, layout};

/// How long what was said can be read again.
const PAST: Duration = Duration::from_secs(120);
/// And how many phrases. Nobody says more in that time.
const MOST: usize = 200;
/// Words come and go in this.
const FADE: f32 = 0.25;
/// A phrase stays this long, and longer if it is long: people read about three words a second.
const STAY: f32 = 1.5;
const A_WORD: f32 = 0.33;
/// Someone talking this long without a full stop is cut here, so it doesn't all come at the end.
const LONGEST: Duration = Duration::from_secs(6);
/// Later than this after it was said, a phrase is no longer shown with the picture.
const LATE: f64 = 4.5;
/// Talking this long is worth a line where no words came.
const SPOKE: Duration = Duration::from_millis(1200);
/// And this long after, their words would have come.
const WAIT: Duration = Duration::from_secs(3);

/// Whether this Mac can write down what we say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Able {
    /// Not asked yet.
    #[default]
    Unknown,
    No,
    Yes,
    /// Once macOS has fetched the language.
    Fetch,
    Fetching,
    /// It couldn't be fetched just now.
    Failed,
}

/// What comes from words.swift, on a thread of its own.
pub enum Heard {
    Able(i32),
    Bit { text: String, done: bool, late: f64 },
}

static HEARD: Mutex<Option<UnboundedSender<Heard>>> = Mutex::new(None);
static SPEECH: Mutex<Option<call::Speech>> = Mutex::new(None);
/// We are being heard in the call, where the sound of the others is taken out of ours.
static US: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn words_check(fetch: bool, done: extern "C" fn(i32));
    fn words_start(file: *const c_char, mic: *const c_char, talking: extern "C" fn(*const i16, usize) -> bool, heard: extern "C" fn(*const c_char, bool, f64));
    fn words_stop();
}

fn pass(heard: Heard) {
    if let Some(to) = &*HEARD.lock().unwrap() {
        to.unbounded_send(heard).ok();
    }
}

extern "C" fn able(able: i32) {
    pass(Heard::Able(able));
}

extern "C" fn bit(text: *const c_char, done: bool, late: f64) {
    let text = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
    pass(Heard::Bit { text, done, late });
}

/// Whether our own voice is in the call right now.
pub fn us(heard: bool) {
    US.store(heard, Relaxed);
}

/// A keyboard or a door is not written down, and neither is what comes out of the speakers: this
/// microphone picks it up, and it is for whoever said it to send.
extern "C" fn talking(samples: *const i16, count: usize) -> bool {
    let samples = unsafe { std::slice::from_raw_parts(samples, count) };
    SPEECH.lock().unwrap().get_or_insert_default().hear(samples) && US.load(Relaxed)
}

/// Cuts what the Mac hears into phrases to send. It hears a sentence grow word by word, and then
/// once more when it is settled.
#[derive(Default)]
pub struct Cutter {
    /// How many words of the sentence that is still growing were sent already.
    sent: usize,
    since: Option<Instant>,
}

impl Cutter {
    pub fn hear(&mut self, text: &str, done: bool, late: f64, now: Instant) -> Option<Phrase> {
        let words: Vec<_> = text.split_whitespace().collect();
        let since = *self.since.get_or_insert(now);
        let upto = match done {
            true => words.len(),
            // The last one may still change.
            false if now.duration_since(since) >= LONGEST => words.len().saturating_sub(1),
            false => return None,
        };
        let from = self.sent;
        self.sent = if done { from.saturating_sub(upto) } else { upto.max(from) };
        self.since = (!done).then_some(now);
        let words = words.get(from..upto).filter(|words| !words.is_empty())?;
        Some(Phrase {
            text: words.join(" ").replace('\u{1}', ""),
            unsure: words.iter().enumerate().filter(|(_, word)| word.starts_with('\u{1}')).map(|(i, _)| i).collect(),
            late: late > LATE,
        })
    }
}

/// Something that was said. Without a phrase they talked, and their words don't reach us.
pub struct Past {
    id: String,
    name: String,
    tint: usize,
    phrase: Option<Phrase>,
    at: Instant,
}

/// A phrase on show with whoever said it.
pub struct Line {
    pub id: String,
    pub phrase: Phrase,
    pub at: Instant,
}

#[derive(Default)]
pub struct Words {
    shown: Vec<Line>,
    past: VecDeque<Past>,
    /// Who talks: since when, and when last.
    runs: Vec<(String, Instant, Instant)>,
}

/// How many words are in it. Chinese and Japanese put no spaces between them, and take about two signs for one.
fn count(text: &str) -> f32 {
    let signs = text.chars().filter(|sign| matches!(sign, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')).count();
    (text.split_whitespace().count() as f32).max(signs as f32 / 2.)
}

/// About how long it took to say, and how long ago that may have been.
pub fn spoken(phrase: &Phrase) -> (Duration, Duration) {
    let ago = if phrase.late { 20. } else { LATE as f32 };
    (Duration::from_secs_f32(A_WORD * count(&phrase.text)), Duration::from_secs_f32(ago))
}

fn long(phrase: &Phrase) -> Duration {
    Duration::from_secs_f32(1. + (A_WORD * count(&phrase.text)).max(STAY))
}

impl Words {
    /// `show` puts it with their picture too. Two phrases at most each: a third starts over.
    pub fn add(&mut self, who: &Tile, phrase: Phrase, show: bool, now: Instant) {
        if show {
            if self.shown.iter().filter(|line| line.id == who.id).count() >= 2 {
                self.shown.retain(|line| line.id != who.id);
            }
            self.shown.push(Line { id: who.id.clone(), phrase: phrase.clone(), at: now });
        }
        self.remember(who, Some(phrase), now);
    }

    fn remember(&mut self, who: &Tile, phrase: Option<Phrase>, at: Instant) {
        // Who talked without words is only known a while after.
        let i = self.past.partition_point(|past| past.at <= at);
        self.past.insert(i, Past { id: who.id.clone(), name: who.name.clone(), tint: who.tint, phrase, at });
        while self.past.len() > MOST || self.past.front().is_some_and(|past| at.saturating_duration_since(past.at) > PAST) {
            self.past.pop_front();
        }
    }

    /// When the words of this person go.
    fn end(&self, id: &str) -> Option<Instant> {
        self.shown.iter().rfind(|line| line.id == id).map(|line| line.at + long(&line.phrase))
    }

    /// Takes away what has been read, and notes who talked without words reaching us. True if
    /// there is something else to see now.
    pub fn tick(&mut self, now: Instant, tiles: &[Tile]) -> bool {
        for tile in tiles.iter().filter(|tile| !tile.mic_off && tile.voice >= TALKING) {
            match self.runs.iter_mut().find(|(id, ..)| *id == tile.id) {
                Some(run) => run.2 = now,
                None => self.runs.push((tile.id.clone(), now, now)),
            }
        }
        for (id, from, to) in self.runs.extract_if(.., |run| now.duration_since(run.2) >= WAIT).collect::<Vec<_>>() {
            let told = self.past.iter().any(|past| past.id == id && past.phrase.is_some() && past.at >= from);
            let again = self.past.back().is_some_and(|past| past.id == id && past.phrase.is_none());
            if let Some(tile) = tiles.iter().find(|tile| tile.id == id).filter(|_| to.duration_since(from) >= SPOKE && !told && !again) {
                self.remember(tile, None, to);
            }
        }
        let before = self.shown.len();
        let ends: Vec<_> = self.shown.iter().map(|line| self.end(&line.id)).collect();
        let mut ends = ends.into_iter();
        self.shown.retain(|_| ends.next().flatten().is_some_and(|end| now < end + Duration::from_secs_f32(FADE)));
        self.shown.len() != before
    }

    /// The phrases of the last two people who said something, oldest first, and how strong each
    /// person's are as a whole.
    fn pages(&self, now: Instant) -> Vec<(&str, f32, Vec<&Line>)> {
        let mut ids: Vec<&str> = Vec::new();
        for line in &self.shown {
            if !ids.contains(&line.id.as_str()) {
                ids.push(&line.id);
            }
        }
        let pages = ids.into_iter().rev().take(2).rev().map(|id| {
            let left = self.end(id).map_or(0., |end| end.saturating_duration_since(now).as_secs_f32());
            (id, (left / FADE).min(1.), self.shown.iter().filter(|line| line.id == id).collect())
        });
        pages.collect()
    }

    /// Something is on its way in or out.
    fn fading(&self, now: Instant) -> bool {
        let fade = Duration::from_secs_f32(FADE);
        self.shown.iter().any(|line| now < line.at + fade || self.end(&line.id).is_some_and(|end| now + fade > end))
    }

    #[cfg(test)]
    pub fn told(&self) -> Vec<String> {
        let said = |past: &Past| format!("{}: {}", past.name, past.phrase.as_ref().map_or("", |phrase| &phrase.text));
        self.past.iter().map(said).collect()
    }

    pub fn any(&self) -> bool {
        !self.past.is_empty()
    }
}

impl Stage {
    /// Finds out whether this Mac can, and takes what it hears from then on.
    pub fn hark(&mut self, fetch: bool, cx: &mut Context<Self>) {
        if self.ear.is_none() {
            let (to, mut from) = futures_channel::mpsc::unbounded();
            *HEARD.lock().unwrap() = Some(to);
            self.ear = Some(cx.spawn(async move |this, cx| {
                while let Some(heard) = from.next().await {
                    if this.update(cx, |this, cx| this.heard(heard, Instant::now(), cx)).is_err() {
                        return;
                    }
                }
            }));
        }
        if fetch {
            self.able = Able::Fetching;
        }
        // A test has only its own thread, and the answer comes on another.
        if !cfg!(test) {
            unsafe { words_check(fetch, able) };
        }
    }

    pub fn set_writing(&mut self, on: bool, cx: &mut Context<Self>) {
        self.writing = on;
        if on && self.able == Able::Unknown {
            self.hark(false, cx);
        }
        self.scribe();
    }

    /// The microphone is another one now.
    pub fn rewrite(&mut self) {
        if std::mem::take(&mut self.scribing) {
            unsafe { words_stop() };
        }
        self.scribe();
    }

    /// Starts writing down what we say, or stops, if that is due. Muted, nothing is heard at all.
    pub fn scribe(&mut self) {
        // In a test build a file can stand in for the microphone, which those never open.
        let file = std::env::var("AEROGEL_WORDS_FILE").ok().filter(|_| cfg!(feature = "shot"));
        let real = std::env::var_os("AEROGEL_NO_AUDIO").is_none() || file.is_some();
        let due = self.writing && self.able == Able::Yes && self.mic == Device::On && self.state == call::State::Connected && real;
        if due == self.scribing {
            return;
        }
        self.scribing = due;
        if due {
            // Not when it stops: the end of what we said still comes.
            self.cutter = Cutter::default();
        }
        *SPEECH.lock().unwrap() = None;
        let text = |text: Option<String>| text.map(|text| CString::new(text).unwrap());
        let (file, mic) = (text(file), text(self.join.mic_device.clone()));
        let pointer = |text: &Option<CString>| text.as_ref().map_or(std::ptr::null(), |text| text.as_ptr());
        match due {
            true => unsafe { words_start(pointer(&file), pointer(&mic), talking, bit) },
            false => unsafe { words_stop() },
        }
    }

    pub fn heard(&mut self, heard: Heard, now: Instant, cx: &mut Context<Self>) {
        match heard {
            Heard::Able(able) => {
                self.able = match able {
                    0 => Able::No,
                    1 => Able::Yes,
                    _ if self.able == Able::Fetching => Able::Failed,
                    _ => Able::Fetch,
                };
                self.scribe();
            }
            Heard::Bit { text, done, late } => {
                let Some(phrase) = self.cutter.hear(&text, done, late, now) else { return };
                if self.writing && self.state == call::State::Connected {
                    self.call.tell(phrase.clone());
                    self.tape_words(None, &phrase);
                    let me = self.me.clone();
                    self.words.add(&me, phrase, false, now);
                }
            }
        }
        cx.notify();
    }

    /// Someone's Mac wrote down what they said.
    pub fn told(&mut self, id: &str, phrase: Phrase, now: Instant) {
        let Some(who) = self.tiles.iter().find(|tile| tile.id == id) else { return };
        // A word or two said under someone else is not for the picture.
        let short = phrase.text.split_whitespace().count() <= 2;
        let under = short && self.tiles.iter().any(|tile| tile.id != id && !tile.mic_off && tile.voice >= TALKING);
        let who = who.clone();
        self.tape_words(Some(&who.name), &phrase);
        self.words.add(&who, phrase.clone(), !phrase.late && !under, now);
    }

    /// Its words, to wrap where they are put. Those the Mac was unsure of are faded.
    fn phrase(&self, phrase: &Phrase, strength: f32, ink: Rgba) -> Vec<Div> {
        let words = phrase.text.split_whitespace().enumerate().map(|(i, word)| {
            let faded = if phrase.unsure.contains(&i) { 0.5 } else { 1. };
            div().text_color(Rgba { a: strength * faded, ..ink }).child(word.to_string())
        });
        words.collect()
    }

    fn wrap(&self) -> Div {
        div().flex().flex_wrap().gap_x(px(self.theme.text * 0.3))
    }

    /// The words on show, each with whoever said them: over the foot of their picture and in its
    /// color, so they read as part of it. Never loose, where they would read as someone else's.
    pub fn captions(&self, now: Instant, window: &mut Window) -> Vec<Div> {
        if self.words.fading(now) {
            window.request_animation_frame();
        }
        let theme = &self.theme;
        let pages = self.words.pages(now);
        let share = self.shares.first().and_then(|share| Some((share.motion?.bounds(), self.picture(share)?)));
        let mut plates = Vec::new();
        // Words over a low picture would be on a face. They go over the foot of the largest one,
        // with a name, unless whoever is in that one is being read.
        let area = |tile: &&Tile| tile.motion.map_or(0., |motion| f32::from(motion.bounds().size.width) * f32::from(motion.bounds().size.height));
        let largest = self.tiles.iter().max_by(|a, b| area(a).total_cmp(&area(b)));
        let filmed = self.filming() && !self.folded;
        // In a film whoever is large is read first, and the others wait.
        let read = match filmed {
            true => self.tiles.iter().any(|tile| !tile.small && pages.iter().any(|(id, ..)| *id == tile.id)),
            false => largest.is_some_and(|tile| pages.iter().any(|(id, ..)| *id == tile.id)),
        };
        let mut guest = false;
        for (i, (id, strength, lines)) in pages.iter().enumerate().rev() {
            let Some(mut tile) = self.tiles.iter().find(|tile| tile.id == *id) else { continue };
            let Some(mut at) = tile.motion.map(|motion| motion.bounds()) else { continue };
            let said = tile;
            if share.is_none() && self.footed() && (at.size.height < layout::LOW || filmed && read && tile.small) {
                let Some(large) = largest.filter(|large| !read && !guest && area(large) > area(&tile)) else { continue };
                (tile, at, guest) = (large, large.motion.unwrap().bounds(), true);
            }
            let whose = format!("words {id}");
            let plate = div().debug_selector(move || whose).absolute().flex().flex_col();
            plates.push(match share {
                // Under the picture, which is never covered. Only the newest fits.
                Some((frame, picture)) if i + 1 == pages.len() => {
                    let name = div().font_weight(FontWeight(650.)).text_color(Rgba { a: *strength, ..theme.person(tile.tint) }).child(tile.name.clone());
                    plate
                        .left(frame.left() + px(8.))
                        .top(frame.top() + picture.bottom() + px(4.))
                        .w(frame.size.width - px(16.))
                        .h(layout::UNDER - px(8.))
                        .overflow_hidden()
                        .text_size(px(theme.text))
                        .line_height(px(theme.text * 1.35))
                        .child(self.wrap().child(name).children(lines.iter().flat_map(|line| self.phrase(&line.phrase, *strength, theme.ink))))
                }
                Some(_) => continue,
                // Their name is at the bottom, and so is what they say.
                None if !self.footed() => {
                    let size = theme.text + 3.;
                    let seen = self.seen(tile, at.size);
                    let at = Bounds::new(at.origin + seen.origin, seen.size);
                    plate
                        .left(at.left() + px(8.))
                        .bottom(self.room.0.height - at.bottom() + px(8. + theme.name * 1.3 + 5. + 6.))
                        .max_w((at.size.width - px(16.)).min(px(440.)))
                        .px(px(8.))
                        .py(px(5.))
                        .rounded(px(CORNER))
                        .bg(Rgba { a: theme.label.a * strength, ..theme.label })
                        .text_size(px(size))
                        .line_height(px(size * 1.35))
                        .children(lines.iter().map(|line| {
                            let come = (now.duration_since(line.at).as_secs_f32() / FADE).min(1.);
                            self.wrap().children(self.phrase(&line.phrase, strength * come, theme.ink))
                        }))
                }
                None => {
                    let block = tile.camera_off && tile.frame.is_none() && tile.lock.is_none();
                    let foot = if block { px(0.) } else { layout::foot(at.size) };
                    let talks = !tile.mic_off && tile.voice >= TALKING || tile.hand.is_some();
                    let (ground, ink) = match talks && !block {
                        true => (theme.person(tile.tint), theme.dark),
                        false => (Rgba { a: 1., ..theme.label }, theme.ink),
                    };
                    let size = theme.text + 3.;
                    let name = (said.id != tile.id).then(|| div().font_weight(FontWeight(650.)).text_color(if talks && !block { ink } else { theme.person(said.tint) }).child(said.name.clone()));
                    let mut name = name.into_iter();
                    let text = lines.iter().map(|line| {
                        let come = (now.duration_since(line.at).as_secs_f32() / FADE).min(1.);
                        self.wrap().children(name.next()).children(self.phrase(&line.phrase, come, ink))
                    });
                    // They end before our own picture in the corner.
                    let mine = self.me.motion.map(|motion| motion.bounds()).filter(|mine| filmed && mine.intersects(&at));
                    plate
                        .left(at.left())
                        .bottom(self.room.0.height - at.bottom() + foot)
                        .w(at.size.width)
                        .when_some(mine, |plate, mine| plate.pr(at.right() - mine.left() + px(10.)))
                        .px(px(10.))
                        .pt(px(5.))
                        .pb(px(2.))
                        .opacity(*strength)
                        .bg(ground)
                        .text_size(px(size))
                        .line_height(px(size * 1.35))
                        .children(text)
                }
            });
        }
        plates
    }

    /// Opens what was said in the last two minutes. There before anything was, so the bar holds still.
    pub fn missed_button(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.tiles.is_empty() {
            return None;
        }
        let look = if self.missing { Look::Open } else { Look::Plain };
        let button = self.short("missed", icon::AGAIN, "missed that", look, window);
        let button = match self.words.any() || self.scribing {
            true => button.on_click(cx.listener(|this, _, _, cx| {
                this.missing = true;
                this.missed.scroll_to_bottom();
                cx.notify();
            })),
            false => button.opacity(0.45).cursor_default(),
        };
        let panel = self.missing.then(|| {
            let (spot, corner) = match self.theme.bar_at {
                Edge::Bottom => (div().top(px(-6.)), Anchor::BottomLeft),
                Edge::Top => (div().bottom(px(-6.)), Anchor::TopLeft),
            };
            let panel = anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(self.missed());
            spot.absolute().left_0().child(deferred(self.backdrop(window, cx))).child(deferred(panel).priority(1))
        });
        Some(div().relative().child(button).children(panel))
    }

    fn missed(&self) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let rows = self.words.past.iter().map(|past| {
            let name = div().flex_none().font_weight(FontWeight(650.)).text_color(theme.person(past.tint)).child(past.name.clone());
            let row = self.wrap().child(name);
            match &past.phrase {
                Some(phrase) => row.children(self.phrase(phrase, 1., theme.ink)),
                // Their words don't reach us, and the hole should show.
                None => row.child(div().text_color(theme.quiet).child("spoke")),
            }
        });
        self.panel()
            .w(px(340.))
            .p_0()
            .child(
                div()
                    .id("missed that")
                    .debug_selector(|| "missed that".into())
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .track_scroll(&self.missed)
                    .px(px(14.))
                    .py(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .text_size(px(theme.head()))
                    .when(!self.words.any(), |list| list.child(div().text_color(theme.quiet).child("nothing yet.")))
                    .children(rows),
            )
            .child(
                div()
                    .px(px(14.))
                    .py(px(8.))
                    .border_t_1()
                    .border_color(Rgba { a: 0.14, ..theme.ink })
                    .text_color(theme.quiet)
                    .child("the last two minutes. never saved."),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phrase(text: &str) -> Phrase {
        Phrase { text: text.into(), ..Default::default() }
    }

    #[test]
    fn chinese_takes_time_to_say_too() {
        let long = |text: &str| spoken(&Phrase { text: text.into(), ..Default::default() }).0.as_secs_f32();
        assert!((long("我们明天早上八点见面") - 5. * A_WORD).abs() < 0.01);
        assert!((long("see you at eight") - 4. * A_WORD).abs() < 0.01);
    }

    #[test]
    fn a_sentence_is_sent_once_and_a_long_one_in_parts() {
        let start = Instant::now();
        let at = |seconds: f32| start + Duration::from_secs_f32(seconds);
        let mut cutter = Cutter::default();
        assert_eq!(cutter.hear("can", false, 0.2, at(0.)), None);
        assert_eq!(cutter.hear("can you \u{1}sent", false, 0.2, at(1.)), None);
        let whole = cutter.hear(" Can you \u{1}send me the link?", true, 1., at(2.)).unwrap();
        assert_eq!((whole.text.as_str(), whole.unsure.as_slice(), whole.late), ("Can you send me the link?", &[2][..], false));
        // Nobody stops for breath: what there is after six seconds goes, but for the last word.
        assert_eq!(cutter.hear("so", false, 0.2, at(3.)), None);
        assert_eq!(cutter.hear("so i went there and it", false, 0.2, at(9.)), Some(phrase("so i went there and")));
        assert_eq!(cutter.hear("so i went there and it was", false, 0.2, at(10.)), None);
        assert_eq!(cutter.hear("So I went there and it was shut.", true, 5., at(11.)), Some(Phrase { late: true, ..phrase("it was shut.") }));
        // The next sentence was growing already when that one settled.
        assert_eq!(cutter.hear("one two three four five six seven", false, 0.2, at(11.)), None);
        assert_eq!(cutter.hear("one two three four five six seven", false, 0.2, at(17.)), Some(phrase("one two three four five six")));
        assert_eq!(cutter.hear("One two.", true, 1., at(18.)), None);
        assert_eq!(cutter.hear("three four five six seven eight", false, 0.2, at(18.)), None);
        assert_eq!(cutter.hear("Three four five six seven eight.", true, 1., at(19.)), Some(phrase("seven eight.")));
    }

    #[test]
    fn words_stay_to_be_read_and_can_be_read_again() {
        let start = Instant::now();
        let at = |seconds: f32| start + Duration::from_secs_f32(seconds);
        let tile = |id: &str, voice| Tile { id: id.into(), name: id.into(), voice, ..Default::default() };
        let (ana, ben) = (tile("ana", 0), tile("ben", 0));
        let mut words = Words::default();
        words.add(&ana, phrase("one"), true, at(0.));
        words.add(&ana, phrase("two"), true, at(1.));
        words.add(&ben, phrase("late"), false, at(1.));
        let on = |words: &Words, t| words.pages(at(t)).iter().map(|(id, _, lines)| format!("{id} {}", lines.len())).collect::<Vec<_>>();
        assert_eq!(on(&words, 1.), ["ana 2"]);
        // A third starts over.
        words.add(&ana, phrase("three is a longer one with ten words in it"), true, at(2.));
        assert_eq!(on(&words, 2.), ["ana 1"]);
        // A second and a third of one for each word, and then it fades.
        assert!(!words.tick(at(6.2), &[]) && words.fading(at(6.2)));
        assert!(words.tick(at(6.7), &[]) && on(&words, 6.7).is_empty());
        // Ben talks, and none of it comes as text. Ana does, and hers came.
        for tenth in 70..100 {
            words.tick(at(tenth as f32 / 10.), &[tile("ana", 0), tile("ben", 3)]);
        }
        words.add(&ana, phrase("four"), false, at(10.));
        for tenth in 100..160 {
            words.tick(at(tenth as f32 / 10.), &[tile("ana", if tenth < 120 { 3 } else { 0 }), tile("ben", 0)]);
        }
        let past: Vec<_> = words.past.iter().map(|past| (past.name.as_str(), past.phrase.as_ref().map(|phrase| phrase.text.as_str()))).collect();
        assert_eq!(past[4..], [("ben", None), ("ana", Some("four"))]);
        // After two minutes it is gone for good.
        words.add(&ben, phrase("now"), false, at(125.));
        assert_eq!(words.past.iter().map(|past| past.at).min(), Some(at(9.9)));
    }
}
