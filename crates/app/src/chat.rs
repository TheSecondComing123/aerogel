//! What people write during a call. It is still here when we come back to the same one.
use std::{io::{Read, Write}, path::PathBuf, time::{Duration, Instant}};

use gpui::{App, Canvas, Context, Div, Entity, ExternalPaths, FontStyle, FontWeight, HighlightStyle, InteractiveText, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Rgba, ScrollHandle, SharedString, StyledText, UnderlineStyle, Window, canvas, div, prelude::*, px};

use crate::field::{self, Field, field};
use crate::theme::{CORNER, CORNER_LARGE, HIGH_SMALL};
use crate::math::{self, Typeset};
use crate::motion::Fade;
use crate::note::Note;
use crate::{Look, Stage, Theme, icon};
use rules::rich;

const WIDTH: Pixels = px(280.);
const NARROWEST: Pixels = px(200.);
/// What the people keep, however wide the chat is made.
const PEOPLE: Pixels = px(360.);
const SLIDE: Duration = Duration::from_millis(220);
/// More than anyone scrolls back, and a limit on what someone can fill our memory with.
const KEPT: usize = 500;
const FILE_LIMIT: u64 = 10 * 1024 * 1024;
const RECEIVED_LIMIT: usize = 20 * 1024 * 1024;
const CLIP: &[u8] = include_bytes!("../icons/paperclip-duotone.svg");
const FILE_ICON: &[u8] = include_bytes!("../icons/file-duotone.svg");
const DOWNLOAD: &[u8] = include_bytes!("../icons/download-simple-duotone.svg");

struct Staged { name: String, mime: String, bytes: Vec<u8> }

struct Attachment { by: String, offer: call::FileOffer, state: FileState }

enum FileState { Offered, Waiting, Cancelling, Ready(Vec<u8>), Saving(usize), Saved, Expired, Failed(String) }

impl Attachment {
    fn active(&self) -> bool { matches!(self.state, FileState::Waiting | FileState::Cancelling) }

    fn bytes(&self) -> usize {
        match &self.state { FileState::Ready(bytes) => bytes.len(), FileState::Saving(bytes) => *bytes, _ => 0 }
    }
}

fn file_size(size: u64) -> String {
    if size >= 1024 * 1024 { format!("{:.1} MB", size as f64 / (1024. * 1024.)) }
    else if size >= 1024 { format!("{:.1} KB", size as f64 / 1024.) }
    else { format!("{size} B") }
}

fn stage_file(path: PathBuf) -> Result<Staged, &'static str> {
    let name = path.file_name().and_then(|name| name.to_str()).ok_or("this file has no usable name")?.to_owned();
    let meta = std::fs::metadata(&path).map_err(|_| "couldn't read this file")?;
    if !meta.is_file() || meta.len() > FILE_LIMIT { return Err("choose a regular file up to 10 MB"); }
    if name.encode_utf16().count() > 120 { return Err("this file's name is too long"); }
    let mut file = std::fs::File::open(path).map_err(|_| "couldn't open this file")?.take(FILE_LIMIT + 1);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|_| "couldn't read this file")?;
    if bytes.len() as u64 > FILE_LIMIT || bytes.is_empty() { return Err("choose a nonempty file up to 10 MB"); }
    let mime = match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "txt" => "text/plain", _ => "application/octet-stream",
    }.into();
    Ok(Staged { name, mime, bytes })
}


/// Whoever picked the name was already asked about replacing what is there.
fn save(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::{ffi::OsStrExt, fs::OpenOptionsExt};
    let part = path.with_file_name(format!(".aerogel-{}", crate::link::random(b"abcdefghijklmnopqrstuvwxyz234567", 20)));
    let write = || {
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?.write_all(data)?;
        // From someone else, so macOS checks it before it runs anything, as with a browser.
        let from = format!("0081;{:x};Aerogel;", std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs());
        let file = std::ffi::CString::new(part.as_os_str().as_bytes())?;
        let marked = unsafe { libc::setxattr(file.as_ptr(), c"com.apple.quarantine".as_ptr(), from.as_ptr().cast(), from.len(), 0, 0) };
        // Some disks can't keep that mark. The file is still theirs to have.
        if marked != 0 { eprintln!("quarantine: {}", std::io::Error::last_os_error()); }
        std::fs::rename(&part, path)
    };
    write().inspect_err(|_| drop(std::fs::remove_file(&part)))
}

struct Message {
    /// Who wrote it. None for our own.
    from: Option<String>,
    name: SharedString,
    /// Whose color it has, as `Theme::person` counts.
    tint: usize,
    text: SharedString,
    math: Option<Typeset>,
    /// It didn't get out.
    lost: bool,
    file: Option<Attachment>,
}

pub struct Chat {
    /// The room it is from.
    room: Option<String>,
    messages: Vec<Message>,
    field: Entity<Field>,
    pub open: bool,
    /// As wide as they made it. A small window shows less.
    pub width: Pixels,
    /// While its edge is held: from there to the mouse.
    pulled: Option<Pixels>,
    /// How far the column is in, 0 to 1.
    slide: Fade,
    /// It opened or closed since the stage was last arranged.
    turned: bool,
    /// How many came while it was closed.
    pub unread: usize,
    /// The last of those: whose it is, their tint and what they say.
    news: Option<(SharedString, usize, SharedString)>,
    pub fresh: Option<Note>,
    scroll: ScrollHandle,
    generation: u64,
    staged: Option<Staged>,
    choosing: bool,
    file_problem: Option<String>,
}

impl Chat {
    pub fn new(cx: &mut Context<Stage>) -> Self {
        let field = cx.new(|cx| Field::new(String::new(), call::LONGEST, cx).tall(6));
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        Self {
            room: None,
            messages: Vec::new(),
            field,
            open: false,
            width: WIDTH,
            pulled: None,
            slide: Fade::still(0.),
            turned: false,
            unread: 0,
            news: None,
            fresh: None,
            scroll: ScrollHandle::new(),
            generation: 0, staged: None, choosing: false, file_problem: None,
        }
    }

    /// We are about to enter `room`.
    pub fn enter(&mut self, room: &str, cx: &mut Context<Stage>) {
        if self.room.as_deref() == Some(room) {
            return;
        }
        self.reset_files();
        self.room = Some(room.into());
        self.messages.drain(..).filter_map(|message| message.math).for_each(|math| math.drop(cx));
        // Meant for the people in that call.
        self.field.update(cx, |field, _| field.take());
        self.unread = 0;
        self.fresh = None;
    }

    /// Out of the way, once the call is over.
    pub fn shut(&mut self) {
        (self.open, self.pulled, self.slide) = (false, None, Fade::still(0.));
        self.reset_files();
    }

    /// `from` is their id, name and tint.
    pub fn add(&mut self, from: Option<(String, SharedString, usize)>, text: String, lost: bool, theme: &Theme, cx: &mut App) {
        let ours = from.is_none();
        // Older clients flatten newlines; this one preserves list and paragraph boundaries.
        let text = text.replace('\r', "");
        // Whoever reads back stays where they are.
        let below = self.scroll.max_offset().y + self.scroll.offset().y;
        let (from, name, tint) = from.map_or((None, "you".into(), 0), |(id, name, tint)| (Some(id), name, tint));
        if self.messages.len() == KEPT {
            if let Some(math) = self.remove_oldest().math {
                math.drop(cx);
            }
        }
        let math = address(&text).is_none().then(|| math::typeset(&text, &theme.chat(), cx)).flatten();
        if !self.open {
            self.unread += 1;
            self.news = Some((name.clone(), tint, rich::parse(text.lines().next().unwrap_or_default()).text.into()));
        }
        self.messages.push(Message { from, name, tint, text: text.into(), math, lost, file: None });
        if ours || below < px(8.) {
            self.scroll.scroll_to_bottom();
        }
    }

    fn reset_files(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.staged = None;
        self.choosing = false;
        self.file_problem = None;
        self.messages.retain(|message| message.file.is_none());
    }

    pub fn offer(&mut self, by: String, own: bool, name: SharedString, tint: usize, offer: call::FileOffer, cx: &mut App) {
        if self.messages.iter().any(|message| message.file.as_ref().is_some_and(|file| file.by == by && file.offer.id == offer.id)) { return; }
        if self.messages.len() == KEPT && let Some(math) = self.remove_oldest().math { math.drop(cx); }
        let below = self.scroll.max_offset().y + self.scroll.offset().y;
        if !self.open && !own {
            self.unread += 1;
            self.news = Some((name.clone(), tint, offer.name.clone().into()));
        }
        self.messages.push(Message { from: (!own).then(|| by.clone()), name, tint, text: "".into(), math: None, lost: false,
            file: Some(Attachment { by, offer, state: FileState::Offered }) });
        if own || below < px(8.) { self.scroll.scroll_to_bottom(); }
    }

    fn remove_oldest(&mut self) -> Message {
        let i = self.messages.iter().position(|message| !message.file.as_ref().is_some_and(Attachment::active)).unwrap_or(0);
        self.messages.remove(i)
    }

    fn downloading(&self) -> bool {
        self.messages.iter().filter_map(|message| message.file.as_ref()).any(Attachment::active)
    }

    fn file_mut(&mut self, by: &str, id: &str) -> Option<&mut Attachment> {
        self.messages.iter_mut().filter_map(|message| message.file.as_mut()).find(|file| file.by == by && file.offer.id == id)
    }

    pub fn received(&mut self, by: &str, id: &str, data: Vec<u8>) {
        let held: usize = self.messages.iter().filter_map(|message| message.file.as_ref()).map(Attachment::bytes).sum();
        if let Some(file) = self.file_mut(by, id).filter(|file| file.active()) {
            file.state = if matches!(file.state, FileState::Cancelling) { FileState::Offered }
            else if data.len() as u64 == file.offer.size && data.len() <= RECEIVED_LIMIT.saturating_sub(held) {
                FileState::Ready(data)
            } else { FileState::Failed("not enough room for another download".into()) };
        }
    }

    pub fn transfer_failed(&mut self, by: Option<&str>, id: &str, message: String) {
        if let Some(by) = by {
            if let Some(file) = self.file_mut(by, id).filter(|file| file.active()) {
                file.state = if matches!(file.state, FileState::Cancelling) { FileState::Offered } else { FileState::Failed(message) };
            }
        } else {
            self.file_problem = Some(message);
        }
    }

    pub fn expire(&mut self, by: &str, id: &str) {
        if let Some(file) = self.file_mut(by, id).filter(|file| matches!(file.state, FileState::Offered | FileState::Waiting | FileState::Cancelling | FileState::Failed(_))) {
            file.state = FileState::Expired;
        }
    }

    pub fn sender_left(&mut self, by: &str) {
        for file in self.messages.iter_mut().filter_map(|message| message.file.as_mut()).filter(|file| file.by == by) {
            if matches!(file.state, FileState::Offered | FileState::Waiting | FileState::Cancelling | FileState::Failed(_)) { file.state = FileState::Expired; }
        }
    }

    /// Draws every formula again, in the colors and size of `theme`.
    pub fn typeset(&mut self, theme: &Theme, cx: &mut App) {
        for message in &mut self.messages {
            if let Some(old) = message.math.take() {
                old.drop(cx);
                message.math = math::typeset(&message.text, &theme.chat(), cx);
            }
        }
    }

    /// What the stage leaves free for it, in a window this wide.
    pub fn takes(&self, window: Pixels) -> Pixels {
        if self.open { fit(self.width, window) } else { px(0.) }
    }

    /// Space is a letter of theirs. In front of a message it would be dropped anyway.
    pub fn writing(&self, window: &Window, cx: &App) -> bool {
        let field = self.field.read(cx);
        field.focus.is_focused(window) && !field.text().is_empty()
    }

    #[cfg(test)]
    pub fn expired_files(&self) -> usize {
        self.messages.iter().filter(|message| message.file.as_ref().is_some_and(|file| matches!(file.state, FileState::Expired))).count()
    }

    #[cfg(test)]
    pub fn typed(&self, cx: &App) -> String {
        self.field.read(cx).text().to_string()
    }

    /// All the way in at once.
    #[cfg(test)]
    pub fn still(&mut self, cx: &mut Context<Stage>) {
        self.slide = Fade::still(1.);
        cx.notify();
    }

    pub fn turned(&mut self) -> bool {
        std::mem::take(&mut self.turned)
    }

    pub fn settled(&self, now: Instant) -> bool {
        self.slide.settled(now)
    }
}

/// How many messages wait to be read.
pub fn count(unread: usize, theme: &Theme) -> Div {
    div()
        .flex_none()
        .min_w(px(18.))
        .px(px(5.))
        .rounded(px(CORNER))
        .bg(theme.ink)
        .text_color(theme.dark)
        .text_size(px(theme.small()))
        .font_weight(FontWeight(600.))
        .text_center()
        .child(if unread > 9 { "9+".into() } else { unread.to_string() })
}

fn fit(width: Pixels, window: Pixels) -> Pixels {
    width.min(window - PEOPLE).max(NARROWEST)
}

/// The address, if a message is one and nothing else.
fn address(text: &str) -> Option<&str> {
    let text = text.trim();
    rich::web_url(text).then_some(text)
}

#[derive(Clone, Copy)]
enum Format { Bold, Italic, Code, List, Link }
const FORMATS: [(Format, &[u8], &str); 5] = [
    (Format::Bold, include_bytes!("../icons/text-b-duotone.svg"), "bold (⌘B)"),
    (Format::Italic, include_bytes!("../icons/text-italic-duotone.svg"), "italic (⌘I)"),
    (Format::Code, include_bytes!("../icons/code-duotone.svg"), "code"),
    (Format::List, include_bytes!("../icons/list-bullets-duotone.svg"), "bullet"),
    (Format::Link, include_bytes!("../icons/link-simple-duotone.svg"), "link (⌘K)"),
];
impl Format {
    fn active(self, field: &Field) -> bool {
        match self {
            Self::Bold => field.decorated("**"), Self::Italic => field.decorated("*"),
            Self::Code => field.decorated("`"), Self::List => field.bulleted(), Self::Link => false,
        }
    }
}
const SEND: &[u8] = include_bytes!("../icons/paper-plane-tilt-duotone.svg");

fn rich_text(i: usize, text: &str, theme: &Theme) -> impl IntoElement + use<> {
    let rich = rich::parse(text);
    let mut highlights = Vec::new();
    let mut fonts = Vec::new();
    let mut links = Vec::new();
    let mut urls = Vec::new();
    for (range, mark) in rich.marks {
        let style = match mark {
            rich::Mark::Item => continue,
            rich::Mark::Bold => HighlightStyle { font_weight: Some(FontWeight(650.)), ..Default::default() },
            rich::Mark::Italic => {
                // Ours has none in its own file. A font they picked themselves may.
                if theme.font == "Mona Sans" { fonts.push((range.clone(), "Aerogel Sans Italic".into())); }
                HighlightStyle { font_style: Some(FontStyle::Italic), ..Default::default() }
            }
            rich::Mark::Code => {
                fonts.push((range.clone(), "Menlo".into()));
                HighlightStyle { color: Some(theme.accent.into()), background_color: Some(theme.base.into()), ..Default::default() }
            }
            rich::Mark::Link(url) => {
                links.push(range.clone());
                urls.push(url);
                HighlightStyle { color: Some(theme.accent.into()), underline: Some(UnderlineStyle { color: Some(theme.accent.into()), thickness: px(1.), wavy: false }), ..Default::default() }
            }
        };
        highlights.push((range, style));
    }
    let styled = StyledText::new(rich.text).with_highlights(highlights).with_font_family_overrides(fonts);
    InteractiveText::new(("rich message", i), styled).on_click(links, move |index, _, cx| {
        if let Some(url) = urls.get(index) { cx.open_url(url); }
    })
}

impl Stage {
    pub fn chat_button(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = if self.chat.open { Look::Open } else { Look::Plain };
        let button = self.short("chat", icon::CHAT, "chat", look, window).on_click(cx.listener(|this, _, window, cx| this.toggle_chat(window, cx)));
        let news = self.chat.news.as_ref().and_then(|(name, tint, line)| {
            let words = div()
                .debug_selector(|| "news".into())
                .flex()
                .gap(px(6.))
                .child(div().flex_none().max_w(px(120.)).truncate().font_weight(FontWeight(650.)).text_color(self.theme.person(*tint)).child(name.clone()))
                .child(div().min_w_0().truncate().child(line.clone()));
            self.above(&self.chat.fresh, words, Instant::now(), window)
        });
        div().relative().child(button).children(news)
    }

    pub fn close_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = self.chat.open;
        if open {
            self.toggle_chat(window, cx);
        }
        open
    }

    pub fn toggle_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chat = &mut self.chat;
        chat.open = !chat.open;
        chat.turned = true;
        let to = if chat.open { 1. } else { 0. };
        match cx.reduce_motion() {
            true => chat.slide = Fade::still(to),
            false => chat.slide.go(to, SLIDE, Instant::now()),
        }
        if chat.open {
            chat.unread = 0;
            chat.fresh = None;
            chat.scroll.scroll_to_bottom();
            window.focus(&chat.field.read(cx).focus.clone(), cx);
        } else {
            window.focus(&self.focus.clone(), cx);
        }
        cx.notify();
    }

    /// Lets the chat's edge follow the mouse, which can leave it and even the window.
    fn follow_edge(&self, cx: &mut Context<Self>) -> Canvas<()> {
        let stage = cx.entity().downgrade();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let this = stage.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    let right = window.viewport_size().width;
                    let moved = |this: &mut Self, cx: &mut Context<Self>| {
                        let Some(offset) = this.chat.pulled else { return };
                        // Let go where we couldn't see it.
                        if event.pressed_button != Some(MouseButton::Left) {
                            return this.let_go(cx);
                        }
                        this.chat.width = fit(right - event.position.x + offset, right);
                        cx.notify();
                    };
                    if phase.capture() {
                        this.update(cx, moved).ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        stage.update(cx, |this, cx| this.let_go(cx)).ok();
                    }
                });
            },
        )
        .absolute()
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        if self.chat.pulled.take().is_some() {
            self.keep();
            cx.notify();
        }
    }

    fn file_enabled(&self) -> bool {
        self.state == call::State::Connected && self.join.entry.as_ref().is_some_and(|entry| entry.key.is_some())
    }

    fn choose_file(&mut self, cx: &mut Context<Self>) {
        if !self.file_enabled() || self.chat.choosing { return; }
        let generation = self.chat.generation;
        self.chat.choosing = true;
        let picker = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Attach a file".into()) });
        cx.spawn(async move |this, cx| {
            let pick = match picker.await { Ok(Ok(Some(paths))) => paths.into_iter().next(), _ => None };
            let file = if let Some(path) = pick { Some(cx.background_executor().spawn(async move { stage_file(path) }).await) } else { None };
            this.update(cx, |this, cx| {
                if this.chat.generation != generation { return; }
                this.chat.choosing = false;
                if !this.file_enabled() { cx.notify(); return; }
                match file {
                    Some(Ok(file)) => { this.chat.staged = Some(file); this.chat.file_problem = None; }
                    Some(Err(error)) => this.chat.file_problem = Some(error.into()),
                    None => {},
                }
                cx.notify();
            }).ok();
        }).detach();
        cx.notify();
    }

    fn drop_file(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        if !self.file_enabled() || self.chat.choosing { return; }
        let [path] = paths.paths() else {
            self.chat.file_problem = Some("attach one file at a time".into());
            cx.notify();
            return;
        };
        let path = path.clone();
        let generation = self.chat.generation;
        self.chat.choosing = true;
        cx.spawn(async move |this, cx| {
            let file = cx.background_executor().spawn(async move { stage_file(path) }).await;
            this.update(cx, |this, cx| {
                if this.chat.generation != generation { return; }
                this.chat.choosing = false;
                if this.file_enabled() {
                    match file {
                        Ok(file) => { this.chat.staged = Some(file); this.chat.file_problem = None; }
                        Err(error) => this.chat.file_problem = Some(error.into()),
                    }
                }
                cx.notify();
            }).ok();
        }).detach();
        cx.notify();
    }

    fn save_file(&mut self, by: String, id: String, cx: &mut Context<Self>) {
        let generation = self.chat.generation;
        if self.chat.messages.iter().filter_map(|message| message.file.as_ref()).any(|file| matches!(file.state, FileState::Saving(_))) { return; }
        let Some(file) = self.chat.file_mut(&by, &id) else { return };
        let FileState::Ready(bytes) = &file.state else { return };
        let len = bytes.len();
        let FileState::Ready(data) = std::mem::replace(&mut file.state, FileState::Saving(len)) else { unreachable!() };
        let name = file.offer.name.clone();
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let picker = cx.prompt_for_new_path(&home.join("Downloads"), Some(&name));
        cx.spawn(async move |this, cx| {
            let path = match picker.await { Ok(Ok(Some(path))) => Some(path), _ => None };
            // Also when the call has ended by now: they said where they want it.
            let (state, problem) = if let Some(path) = path {
                let (data, saved) = cx.background_executor().spawn(async move {
                    let saved = save(&path, &data);
                    (data, saved.is_ok())
                }).await;
                if saved { (FileState::Saved, None) } else { (FileState::Ready(data), Some("couldn't save it there. try another folder.".into())) }
            } else { (FileState::Ready(data), None) };
            this.update(cx, |this, cx| {
                if this.chat.generation != generation { return; }
                if let Some(file) = this.chat.file_mut(&by, &id).filter(|file| matches!(file.state, FileState::Saving(_))) { file.state = state; }
                this.chat.file_problem = problem;
                cx.notify();
            }).ok();
        }).detach();
        cx.notify();
    }

    fn file_card(&self, file: &Attachment, own: bool, i: usize, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (word, action) = match &file.state {
            FileState::Offered if own => ("available in this call", None),
            FileState::Offered => ("available in this call", Some("download")),
            FileState::Waiting => ("downloading…", Some("cancel")),
            FileState::Cancelling => ("cancelling…", None),
            FileState::Ready(_) => ("ready to save", Some("save")),
            FileState::Saving(_) => ("choosing where to save…", None),
            FileState::Saved => ("saved", None),
            FileState::Expired => ("no longer available", None),
            FileState::Failed(reason) => (reason.as_str(), Some("retry")),
        };
        let by = file.by.clone();
        let id = file.offer.id.clone();
        div().flex().flex_col().gap(px(5.)).max_w_full().min_w_0()
            .child(div().flex().items_center().gap(px(6.))
                .child(crate::icon(FILE_ICON, 19., theme.accent))
                .child(div().min_w_0().flex_1().child(div().truncate().font_weight(FontWeight(600.)).child(file.offer.name.clone())).child(div().text_color(theme.quiet).child(file_size(file.offer.size)))))
            .child(div().text_color(theme.quiet).child(word.to_owned()))
            .children(action.filter(|action| *action == "save" || self.file_enabled() && (*action == "cancel" || !self.chat.downloading())).map(|action| {
                div().id(("file action", i)).flex().items_center().justify_center().gap(px(5.)).rounded(px(CORNER)).px(px(7.)).py(px(4.))
                    .bg(theme.ink).text_color(theme.dark).cursor_pointer()
                    .when(action != "cancel", |button| button.child(crate::icon(DOWNLOAD, 15., theme.dark)))
                    .child(action)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if action == "save" { this.save_file(by.clone(), id.clone(), cx); return; }
                        if !this.file_enabled() || (action != "cancel" && this.chat.downloading()) { return; }
                        if let Some(file) = this.chat.file_mut(&by, &id) {
                            match action {
                                "download" | "retry" if matches!(file.state, FileState::Offered | FileState::Failed(_)) => { file.state = FileState::Waiting; this.call.request_file(by.clone(), id.clone()); }
                                "cancel" if matches!(file.state, FileState::Waiting) => { file.state = FileState::Cancelling; this.call.cancel_file(by.clone(), id.clone()); }
                                _ => {},
                            }
                        }
                        cx.notify();
                    }))
            }))
    }

    fn format_chat(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.field.update(cx, |field, cx| {
            window.focus(&field.focus.clone(), cx);
            match format {
                Format::Bold => field.decorate("**", "**", false, window, cx),
                Format::Italic => field.decorate("*", "*", false, window, cx),
                Format::Code => field.decorate("`", "`", false, window, cx),
                Format::List => field.bullet(window, cx),
                Format::Link => field.decorate("[", "](https://)", true, window, cx),
            }
        });
        cx.notify();
    }

    fn say(&mut self, cx: &mut Context<Self>) {
        // Rather than lose it: it waits in the field until we are back.
        if self.state != call::State::Connected {
            return;
        }
        if self.file_enabled() && let Some(file) = self.chat.staged.take() {
            self.call.offer_file(file.name, file.mime, file.bytes);
            self.chat.file_problem = None;
        }
        let text = self.chat.field.update(cx, |field, cx| {
            cx.notify();
            field.take()
        });
        if !text.trim().is_empty() {
            self.call.say(text.trim().into());
        }
    }

    /// The column at the right of the stage. None while it is closed.
    pub fn column(&self, now: Instant, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (theme, chat) = (&self.theme, &self.chat);
        let slide = chat.slide.at(now);
        if slide == 0. {
            return None;
        }
        let width = fit(chat.width, window.viewport_size().width);
        let words = theme.chat();
        let mut last = None;
        let messages = chat.messages.iter().enumerate().map(|(i, message)| {
            // Said once for all they write in a row.
            let again = last.replace(&message.from) == Some(&message.from);
            let name = message.name.clone();
            let address = address(&message.text).map(String::from);
            let ours = message.from.is_none();
            // Theirs on the left under their name, ours on the right.
            let bubble = div()
                .id(i)
                .max_w_full()
                .px(px(10.))
                .py(px(5.))
                .rounded(px(CORNER_LARGE))
                .bg(match ours {
                    true => Rgba { a: 0.24, ..theme.accent },
                    false => Rgba { a: 0.08, ..theme.ink },
                })
                .text_size(px(words.text))
                .when(message.lost, |text| text.text_color(theme.leave))
                .map(|line| if let Some(file) = &message.file { line.child(self.file_card(file, ours, i, cx)) } else {
                    match &message.math {
                        Some(math) => line.child(math.show(i, width - px(44.), &words, window)),
                        None if address.is_some() => line.child(message.text.clone()),
                        None => line.child(rich_text(i, &message.text, &words)),
                    }
                })
                .when_some(address, |text, address| {
                    text.text_color(theme.accent).cursor_pointer().on_click(move |_, _, cx| cx.open_url(&address))
                });
            div()
                .px(px(12.))
                .pt(px(if again { 3. } else { 14. }))
                .flex()
                .flex_col()
                .map(|line| if ours { line.items_end() } else { line.items_start() })
                .when(!again && !ours, |line| {
                    line.child(div().max_w_full().mb(px(4.)).truncate().text_color(theme.person(message.tint)).font_weight(FontWeight(600.)).child(name))
                })
                .child(bubble)
                .when(message.lost, |line| line.child(div().text_color(theme.leave).child("didn't send")))
        }).collect::<Vec<_>>();
        let empty = chat.field.read(cx).text().is_empty();
        let send = self.state == call::State::Connected && (!chat.field.read(cx).text().trim().is_empty() || self.file_enabled() && chat.staged.is_some());
        Some(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(width)
                .right(-width * (1. - slide))
                .flex()
                .flex_col()
                .occlude()
                .on_mouse_down(MouseButton::Left, crate::stay)
                .bg(theme.base)
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.drop_file(paths, cx)))
                .key_context("Chat")
                .on_action(cx.listener(|this, _: &field::Submit, _, cx| this.say(cx)))
                .on_action(cx.listener(|this, _: &field::Bold, window, cx| this.format_chat(Format::Bold, window, cx)))
                .on_action(cx.listener(|this, _: &field::Italic, window, cx| this.format_chat(Format::Italic, window, cx)))
                .on_action(cx.listener(|this, _: &field::Link, window, cx| this.format_chat(Format::Link, window, cx)))
                .child(div().flex().items_center().gap(px(8.)).px(px(12.)).py(px(8.)).border_b_1().border_color(Rgba { a: 0.2, ..theme.ink })
                    .child(div().font_weight(FontWeight(650.)).child("chat"))
                    .child(div().flex_1().text_color(theme.quiet).child("everyone"))
                    .child(self.close_button("close chat", "close chat").on_click(cx.listener(|this, _, window, cx| this.toggle_chat(window, cx)))))
                .child(
                    div()
                        .id("messages")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&chat.scroll)
                        .when(chat.messages.is_empty(), |list| {
                            list.child(div().px(px(12.)).pt(px(14.)).text_color(theme.quiet).child("what you write here goes to everyone in the call."))
                        })
                        .children(messages),
                )
                .child(
                    div()
                        .relative()
                        .m(px(8.))
                        .px(px(9.))
                        .py(px(5.))
                        .rounded(px(CORNER))
                        .border_1()
                        .border_color(Rgba { a: 0.4, ..theme.ink })
                        .text_size(px(words.text))
                        .flex().flex_col().gap(px(8.))
                        .children(chat.file_problem.as_ref().map(|problem| div().text_color(theme.leave).child(problem.clone())))
                        .children(chat.staged.as_ref().map(|file| div().flex().items_center().gap(px(6.)).p(px(5.)).rounded(px(CORNER)).bg(Rgba { a: 0.1, ..theme.ink })
                            .child(crate::icon(FILE_ICON, 16., theme.accent))
                            .child(div().flex_1().min_w_0().child(div().truncate().child(file.name.clone())).child(div().text_color(theme.quiet).child(file_size(file.bytes.len() as u64))))
                            .child(self.close_button("remove attachment", "remove attachment").on_click(cx.listener(|this, _, _, cx| { this.chat.staged = None; cx.notify(); })))))
                        .child(div().relative().py(px(3.))
                            .when(empty, |line| line.child(div().absolute().text_color(theme.quiet).child("message everyone")))
                            .child(field(&chat.field, theme.accent, window, cx)))
                        .child(div().flex().items_center().flex_wrap().gap(px(3.))
                            .child(div().id("attach file").debug_selector(|| "attach file".into()).size(px(26.)).flex_none().rounded(px(CORNER))
                                .flex().items_center().justify_center().bg(Rgba { a: 0.1, ..theme.ink })
                                .tooltip(crate::tools::tip(if self.file_enabled() { "attach file (up to 10 MB)" } else { "files need a connected encrypted call" }, theme))
                                .child(crate::icon(CLIP, 16., if self.file_enabled() { theme.ink } else { theme.quiet }))
                                .when(self.file_enabled() && !chat.choosing, |button| button.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.choose_file(cx)))))
                            .children(FORMATS.into_iter().map(|(format, svg, tip)| {
                                let active = format.active(chat.field.read(cx));
                                div().id(tip).size(px(26.)).flex_none().rounded(px(CORNER))
                                    .flex().items_center().justify_center().cursor_pointer()
                                    .bg(if active { theme.accent } else { Rgba { a: 0.1, ..theme.ink } })
                                    .hover(|button| if active { button.opacity(0.9) } else { button.bg(Rgba { a: 0.2, ..theme.ink }) })
                                    .tooltip(crate::tools::tip(tip, theme))
                                    .child(crate::icon(svg, 16., if active { theme.dark } else { theme.ink }))
                                    .on_click(cx.listener(move |this, _, window, cx| this.format_chat(format, window, cx)))
                            }))
                            .child(div().flex_1())
                            .child(div().id("send chat").debug_selector(|| "send chat".into()).flex_none().flex().items_center().gap(px(4.))
                                .px(px(6.)).h(px(HIGH_SMALL)).rounded(px(CORNER))
                                .bg(if send { theme.accent } else { Rgba { a: 0.1, ..theme.ink } })
                                .text_color(if send { theme.dark } else { theme.quiet })
                                .tooltip(crate::tools::tip("send (enter). shift-enter starts a new line", theme))
                                .child(crate::icon(SEND, 16., if send { theme.dark } else { theme.quiet }))
                                .when(width >= px(280.), |button| button.child("send"))
                                .when(send, |button| button.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.say(cx)))))),
                )
                .child(
                    div()
                        .id("edge")
                        .debug_selector(|| "edge".into())
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(6.))
                        .cursor_col_resize()
                        .hover(|edge| edge.bg(Rgba { a: 0.12, ..theme.ink }))
                        .when(chat.pulled.is_some(), |edge| edge.bg(Rgba { a: 0.12, ..theme.ink }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, window, _| {
                                let edge = window.viewport_size().width - width;
                                this.chat.pulled = Some(event.position.x - edge);
                            }),
                        ),
                )
                .child(self.follow_edge(cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_room_for_people() {
        assert_eq!(fit(px(300.), px(960.)), px(300.));
        assert_eq!(fit(px(900.), px(960.)), px(600.));
        assert_eq!(fit(px(300.), px(600.)), px(240.));
        assert_eq!(fit(px(10.), px(960.)), NARROWEST);
    }

    #[test]
    fn a_saved_file_replaces_and_is_marked_as_someone_elses() {
        let dir = std::env::temp_dir().join(format!("aerogel-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("plan.txt");
        save(&path, b"one").unwrap();
        save(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let marks = std::process::Command::new("xattr").arg(&path).output().unwrap().stdout;
        assert!(String::from_utf8_lossy(&marks).contains("com.apple.quarantine"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing half-written stays");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_whole_address_is_a_link() {
        assert_eq!(address(" https://example.com/a?b "), Some("https://example.com/a?b"));
        assert_eq!(address("see https://example.com"), None);
        assert_eq!(address("https://example.com and"), None);
        assert_eq!(address("file:///etc/passwd"), None);
        assert_eq!(address("aerogel://example.com/r/x"), None);
    }
}
