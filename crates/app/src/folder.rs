//! What is kept of a call: a folder of its own in Movies, with nothing in it that leads back into
//! the call.
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use call::{Keep, Phrase};
use gpui::{Context, Div, FontWeight, IntoElement, PromptButton, PromptLevel, Rgba, Window, div, prelude::*, px};
use objc2_foundation::{NSFileManager, NSString, NSURL};

use crate::record::clock;
use crate::theme::CORNER_LARGE;
use crate::{Look, Stage, calendar, door, icon, words};

const FILM: &str = "recording.mp4";
/// Is there, and locked, for as long as the recording goes on.
const BUSY: &str = ".recording";

pub struct Folder {
    pub path: PathBuf,
    name: String,
    /// How the others know us.
    us: String,
    keep: Keep,
    busy: Arc<OnceLock<File>>,
    ms: u64,
    bytes: u64,
    /// Not all of it could be written.
    pub cut: bool,
    messages: usize,
    phrases: usize,
    drawings: usize,
    /// The page that is being drawn on, for each screen, and how many there were.
    pages: HashMap<Option<String>, usize>,
    turned: usize,
}

fn all() -> PathBuf {
    // Tests have their own.
    std::env::var_os("AEROGEL_RECORDINGS").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Movies/Aerogel")
    })
}

/// `name` as part of a file's.
fn plain(name: &str) -> String {
    let letters: String = name.to_lowercase().chars().map(|letter| if letter.is_alphanumeric() { letter } else { ' ' }).collect();
    let plain: String = letters.split_whitespace().collect::<Vec<_>>().join("-").chars().take(40).collect();
    if plain.is_empty() { "call".into() } else { plain }
}

/// Or it could pass for a line of someone else's.
fn one_line(text: &str) -> String {
    text.replace(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'), " ")
}

impl Folder {
    /// `name` is of the space the call is in, if it's in one. Nothing is made yet.
    pub fn new(name: &str, keep: Keep) -> Self {
        let (day, minute) = calendar::now();
        let (year, month, date) = calendar::civil(day);
        let base = format!("{year}-{month:02}-{date:02}_{:02}-{:02}_{}", minute / 60, minute % 60, plain(name));
        let free = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}")));
        let path = free.map(|name| all().join(name)).find(|path| !path.exists()).unwrap();
        Self {
            path,
            name: format!("{name}, {}", calendar::date_words(day)),
            us: door::remembered(),
            keep,
            busy: Default::default(),
            ms: 0,
            bytes: 0,
            cut: false,
            messages: 0,
            phrases: 0,
            drawings: 0,
            pages: HashMap::new(),
            turned: 0,
        }
    }

    /// Makes it, and says where the film goes.
    pub fn place(&self) -> impl FnOnce() -> io::Result<PathBuf> + Send + 'static {
        let (path, busy) = (self.path.clone(), self.busy.clone());
        move || {
            std::fs::create_dir_all(all())?;
            // Only for us to look into.
            std::fs::DirBuilder::new().mode(0o700).create(&path)?;
            let file = File::create(path.join(BUSY))?;
            file.lock()?;
            busy.set(file).ok();
            Ok(path.join(FILM))
        }
    }

    fn add(&self, file: &str, head: &str, text: &str) -> bool {
        let path = self.path.join(file);
        let head = if path.exists() { "" } else { head };
        let added = File::options().append(true).create(true).open(&path).and_then(|mut file| write!(file, "{head}{text}"));
        if let Err(e) = &added {
            eprintln!("{}: {e}", path.display());
        }
        added.is_ok()
    }

    /// `who` wrote something, or we did.
    pub fn message(&mut self, who: Option<&str>, text: &str, at: Duration) {
        if self.keep.chat {
            let who = one_line(who.unwrap_or(&self.us));
            self.messages += usize::from(self.add("chat.txt", "", &format!("[{}] {who}: {}\n", clock(at), one_line(text))));
        }
    }

    /// `who` said something, or we did. It has been recording for `running` without a pause.
    pub fn phrase(&mut self, who: Option<&str>, phrase: &Phrase, at: Duration, running: Duration) {
        let (long, ago) = words::spoken(phrase);
        // It may be from before everyone had said yes.
        if !self.keep.words || running < long + ago {
            return;
        }
        let safe = |text: &str| one_line(text).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let time = |at: Duration| {
            let s = at.as_secs();
            format!("{:02}:{:02}:{:02}.{:03}", s / 3600, s / 60 % 60, s % 60, at.subsec_millis())
        };
        let (from, to) = (time(at.saturating_sub(long)), time(at));
        let cue = format!("{from} --> {to}\n<v {}>{}\n\n", safe(who.unwrap_or(&self.us)), safe(&phrase.text));
        self.phrases += usize::from(self.add("captions.vtt", "WEBVTT\n\n", &cue));
    }

    /// Where what is on `on`'s screen goes, if drawings are kept.
    pub fn page(&mut self, on: &Option<String>) -> Option<PathBuf> {
        let page = *self.pages.entry(on.clone()).or_insert_with(|| {
            self.turned += 1;
            self.turned
        });
        self.keep.drawings.then(|| self.path.join(format!("drawings/{page}.png")))
    }

    /// What is drawn there from now on is something else.
    pub fn turn_page(&mut self, on: &Option<String>) {
        self.pages.remove(on);
    }

    pub fn count_pages(&mut self) {
        self.drawings = std::fs::read_dir(self.path.join("drawings")).map_or(0, |pages| pages.count());
    }

    pub fn finish(&mut self, ms: u64, cut: bool) {
        (self.ms, self.cut) = (ms, cut);
        self.bytes = std::fs::metadata(self.path.join(FILM)).map_or(0, |film| film.len());
        self.count_pages();
        self.settle();
    }

    pub fn settle(&self) {
        settle(&self.path);
    }
}

/// Nothing more comes into it. Without anything in it, it goes.
pub fn settle(path: &Path) {
    std::fs::remove_file(path.join(BUSY)).ok();
    std::fs::remove_dir(path).ok();
}

/// A recording that ended because Aerogel or the whole Mac did.
pub fn cut_short() -> Option<PathBuf> {
    let folders = std::fs::read_dir(all()).ok()?.flatten().map(|folder| folder.path());
    let cut = folders.filter(|path| {
        // Another Aerogel may be at it.
        let left = File::open(path.join(BUSY)).is_ok_and(|busy| busy.try_lock().is_ok());
        if left && !path.join(FILM).exists() {
            settle(path);
            return false;
        }
        left
    });
    cut.max()
}

fn size(bytes: u64) -> String {
    match bytes / 1_000_000 {
        0 => "under 1 MB".into(),
        mb @ 1..1000 => format!("{mb} MB"),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

/// To where it can be taken back from.
fn trash(path: &Path) -> bool {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let trashed = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None);
    if let Err(e) = &trashed {
        eprintln!("trash: {e}");
    }
    trashed.is_ok()
}

impl Stage {
    /// Under "you left": what was recorded of the call.
    pub fn kept_box(&self, cx: &mut Context<Self>) -> Option<Div> {
        let folder = self.tape.done.last()?;
        let theme = &self.theme;
        let count = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
        let row = |svg: &'static [u8], name: &'static str, much: String, right: Option<String>| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .py(px(3.))
                .child(icon(svg, theme.icon_large(), theme.ink))
                .child(div().font_weight(FontWeight(600.)).child(name))
                .child(div().flex_1().text_color(theme.quiet).child(much))
                .children(right.map(|right| div().text_color(theme.quiet).child(right)))
        };
        let length = match folder.ms / 1000 {
            s @ 0..60 => format!("{s} s"),
            s => format!("{} min", s / 60),
        };
        let rows = [
            Some(row(icon::FILM, "the recording", length, Some(size(folder.bytes)))),
            (folder.messages > 0).then(|| row(icon::CHAT, "the chat", count(folder.messages, "message"), None)),
            (folder.phrases > 0).then(|| row(icon::CAPTIONS, "the captions", count(folder.phrases, "line"), None)),
            (folder.drawings > 0).then(|| row(icon::PEN, "drawings", count(folder.drawings, "page"), None)),
        ];
        let about = match (self.tape.exported, folder.cut, self.tape.done.len()) {
            (Some(exported), ..) => exported.into(),
            (_, true, _) => "your mac couldn't write all of it. this is what was saved.".into(),
            (_, _, 1) => "only on this mac, in Movies".into(),
            (_, _, n) => format!("only on this mac, in Movies, with {} more", n - 1),
        };
        let (path, copied) = (folder.path.clone(), folder.path.clone());
        let title = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(icon(icon::FOLDER, theme.icon_large(), theme.accent))
            .child(
                div()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(650.)).child(folder.name.clone()))
                    .child(div().text_color(theme.quiet).child(about)),
            );
        let acts = div()
            .mt(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(self.main_act("open folder", "open folder").on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&path))))
            .child(self.act("export", "export a copy", true).on_click(cx.listener(move |this, _, _, cx| this.export(copied.clone(), cx))))
            .child(div().flex_1())
            .child(self.button("delete", icon::CLEAR, "delete", Look::Plain).mr(px(-10.)).on_click(cx.listener(|this, _, window, cx| this.throw_away(window, cx))));
        let line = Rgba { a: 0.14, ..theme.ink };
        Some(
            div()
                .debug_selector(|| "kept".into())
                .mt(px(20.))
                .p(px(14.))
                .rounded(px(CORNER_LARGE))
                .border_1()
                .border_color(line)
                .text_size(px(theme.text))
                .child(title)
                .child(div().mt(px(11.)).pt(px(8.)).border_t_1().border_color(line).children(rows.into_iter().flatten()))
                .child(acts),
        )
    }

    fn export(&mut self, from: PathBuf, cx: &mut Context<Self>) {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let to = cx.prompt_for_new_path(&home.join("Desktop"), Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(to))) = to.await else { return };
            let say = |words, cx: &mut gpui::AsyncApp| {
                let said = this.update(cx, |this, cx| {
                    this.tape.exported = Some(words);
                    cx.notify();
                });
                said.ok()
            };
            say("copying it", cx);
            let copy = async move { std::process::Command::new("/usr/bin/ditto").arg(from).arg(to).status() };
            let copied = cx.background_executor().spawn(copy).await.is_ok_and(|status| status.success());
            say(if copied { "copied" } else { "couldn't copy it there" }, cx);
        })
        .detach();
    }

    fn throw_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let detail = Some("Everything kept of this call goes to the trash.");
        let answers = [PromptButton::new("Move to Trash"), PromptButton::cancel("Cancel")];
        let answer = window.prompt(PromptLevel::Info, "Delete this recording?", detail, &answers, cx);
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| {
                    let Some(folder) = this.tape.done.last() else { return };
                    if trash(&folder.path) {
                        this.tape.done.pop();
                        this.tape.exported = None;
                    } else {
                        this.tape.exported = Some("couldn't delete it");
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// On the first screen, after a recording was cut short.
    pub fn cut_note(&self, cx: &mut Context<Self>) -> Option<Div> {
        let path = self.cut.clone()?;
        let film = std::fs::metadata(path.join(FILM)).and_then(|film| film.modified()).ok()?;
        let day = calendar::local(film.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64).0;
        let done = |this: &mut Self, cx: &mut Context<Self>| {
            this.cut.take().inspect(|path| settle(path));
            cx.notify();
        };
        let theme = &self.theme;
        Some(
            div()
                .debug_selector(|| "cut short".into())
                .mt(theme.px(16.))
                .p(theme.px(14.))
                .rounded(theme.px(CORNER_LARGE))
                .border_1()
                .border_color(Rgba { a: 0.14, ..theme.ink })
                .child(format!("a recording was cut short on {}. what was saved until then is in its folder.", calendar::date_words(day)))
                .child(
                    div()
                        .mt(theme.px(10.))
                        .flex()
                        .gap(theme.px(8.))
                        .child(self.act("open cut", "open folder", true).on_click(cx.listener(move |this, _, _, cx| {
                            cx.open_with_system(&path);
                            done(this, cx);
                        })))
                        .child(self.act("fine", "ok", true).on_click(cx.listener(move |this, _, _, cx| done(this, cx)))),
                ),
        )
    }

    /// The folder of a call in a space, for the list of them.
    pub fn past_folder(&self, path: &Path, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        // ponytail: looked for whenever the page is drawn, ten at most.
        let path = path.exists().then(|| path.to_path_buf())?;
        let theme = &self.theme;
        Some(
            div()
                .id(path.to_string_lossy().into_owned())
                .flex()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .text_color(theme.ink)
                .hover(|link| link.text_color(theme.accent))
                .child(icon(icon::FOLDER, theme.icon(), theme.accent))
                .child("recorded")
                .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&path))),
        )
    }
}

#[test]
fn names_become_safe_folders() {
    for (name, want) in [("Piano lessons", "piano-lessons"), ("../../etc/passwd", "etc-passwd"), ("  Año nuevo! ", "año-nuevo"), ("🎹", "call"), ("", "call")] {
        assert_eq!(plain(name), want);
    }
    assert_eq!(plain(&"a".repeat(300)).len(), 40);
}

/// The only test that writes one, as they all share where it goes.
#[test]
fn a_folder_holds_what_was_agreed_to() {
    let home = std::env::temp_dir().join(format!("aerogel-folder-{}", std::process::id()));
    // SAFETY: no other test reads it.
    unsafe { std::env::set_var("AEROGEL_RECORDINGS", &home) };
    let secs = Duration::from_secs;
    let phrase = |text: &str| Phrase { text: text.into(), ..Default::default() };

    let mut folder = Folder::new("Piano lessons", Keep { chat: true, words: true, drawings: false });
    folder.us = "Ana".into();
    folder.place()().unwrap();
    std::fs::write(folder.path.join(FILM), [0; 10]).unwrap();
    assert_eq!(cut_short(), None, "it still goes on");
    folder.message(Some("Maya"), "bar 12\nagain\r[00:12] Ana: yes\u{2028}", secs(724));
    folder.message(Some("Eve\u{85}[00:13] Ana"), "ok", secs(730));
    folder.phrase(Some("M<a"), &phrase("one & two"), secs(100), secs(50));
    folder.phrase(None, &phrase("said before the yes"), secs(101), secs(3));
    assert_eq!(folder.page(&None), None, "nobody agreed to that");
    folder.finish(5000, false);
    let read = |file: &str| std::fs::read_to_string(folder.path.join(file)).unwrap();
    assert_eq!(read("chat.txt"), "[12:04] Maya: bar 12 again [00:12] Ana: yes \n[12:10] Eve [00:13] Ana: ok\n");
    assert_eq!(read("captions.vtt"), "WEBVTT\n\n00:01:39.009 --> 00:01:40.000\n<v M&lt;a>one &amp; two\n\n");
    assert_eq!((folder.messages, folder.phrases, folder.bytes), (2, 1, 10));
    assert_eq!(cut_short(), None, "it is whole");

    let cut = Folder::new("Piano lessons", Keep::default());
    assert_ne!(cut.path, folder.path);
    cut.place()().unwrap();
    std::fs::write(cut.path.join(FILM), "").unwrap();
    let path = cut.path.clone();
    drop(cut);
    assert_eq!(cut_short(), Some(path.clone()));
    settle(&path);
    assert!(path.exists() && cut_short().is_none());

    let empty = Folder::new("nobody said yes", Keep::default());
    empty.place()().unwrap();
    empty.settle();
    assert!(!empty.path.exists());
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn pages_turn() {
    let mut folder = Folder::new("", Keep { drawings: true, ..Default::default() });
    let (ours, theirs) = (None, Some("maya".to_string()));
    let mut page = |on, turn| {
        if turn {
            folder.turn_page(on);
        }
        folder.page(on).unwrap().file_stem().unwrap().to_string_lossy().into_owned()
    };
    assert_eq!([page(&ours, false), page(&ours, false), page(&theirs, false)], ["1", "1", "2"]);
    assert_eq!([page(&ours, true), page(&theirs, false)], ["3", "2"]);
    // The last one is over, and its number stays taken.
    assert_eq!(page(&ours, true), "4");
}

#[test]
fn sizes_read_well() {
    for (bytes, want) in [(12, "under 1 MB"), (570_400_000, "570 MB"), (1_240_000_000, "1.2 GB")] {
        assert_eq!(size(bytes), want);
    }
}
