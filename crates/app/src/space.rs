//! Calls that come back: a link with a name and maybe a time, and what happened there. All of it
//! is only on this Mac.
use std::path::{Path, PathBuf};
use std::io;
use std::time::UNIX_EPOCH;

use gpui::{Context, Div, Entity, FontWeight, IntoElement, Point, PromptButton, PromptLevel, Rgba, Window, div, prelude::*, px};
use serde::{Deserialize, Serialize};

use crate::calendar::{self, Form, When};
use crate::theme::{CORNER, HIGH_LARGE};
use crate::field::{self, Field, field};
use crate::link::{self, Link};
use crate::{Look, Stage, ended, host, icon, recent};

pub const LONGEST_NAME: usize = 40;
/// How many past calls of each are kept.
const PAST: usize = 10;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Space {
    /// Calendars know it by this, whatever link it has.
    pub id: String,
    pub name: String,
    host: String,
    secret: String,
    key: String,
    /// Who came, the last time.
    #[serde(default)]
    who: Vec<String>,
    /// How often it went to a calendar: only a higher number replaces what is there.
    #[serde(default)]
    pub sent: u32,
    /// People wait until we let them in.
    #[serde(default)]
    pub waits: bool,
    pub when: Option<When>,
    /// Newest first.
    #[serde(default)]
    past: Vec<Past>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Past {
    /// In ms since 1970, when it was over.
    at: u64,
    minutes: u64,
    /// What was recorded of it.
    #[serde(default)]
    folder: Option<PathBuf>,
}

#[derive(Default, Deserialize, Serialize)]
struct File {
    space: Vec<Space>,
}

fn file() -> std::path::PathBuf {
    crate::Theme::path().with_file_name("spaces.toml")
}

pub fn load() -> io::Result<Vec<Space>> {
    load_at(&file())
}

fn load_at(path: &Path) -> io::Result<Vec<Space>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let file: File = toml::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(file.space)
}

/// Only for us to read: they have the keys, and what makes us their host.
fn save(space: &[Space]) -> io::Result<()> {
    save_at(&file(), space)
}

fn save_at(path: &Path, space: &[Space]) -> io::Result<()> {
    // Do not overwrite damaged files, even if they became damaged while Aerogel was open.
    load_at(path)?;
    link::write_private(path, &toml::to_string(&File { space: space.to_vec() }).map_err(io::Error::other)?)
}

impl Space {
    pub fn new(name: &str, host: &str) -> Self {
        let mut space = Self {
            id: link::random(b"abcdefghijklmnopqrstuvwxyz234567", 12),
            name: name.into(),
            host: String::new(),
            secret: String::new(),
            key: String::new(),
            who: Vec::new(),
            sent: 0,
            waits: false,
            when: None,
            past: Vec::new(),
        };
        space.renew(host);
        space
    }

    pub fn link(&self) -> Link {
        let link = Link::of(&self.host, &self.secret, &self.key);
        if self.waits { link.held() } else { link }
    }

    fn renew(&mut self, host: &str) {
        let link = Link::fresh(host);
        (self.host, self.key) = (host.into(), link.key);
        self.secret = link.secret.unwrap();
    }

    /// Someone came. `first` if nobody else has since we did.
    fn met(&mut self, name: &str, first: bool) {
        if first {
            self.who.clear();
        }
        if !self.who.iter().any(|other| other == name) {
            self.who.push(name.into());
        }
    }

    fn over(&mut self, at: u64, minutes: u64, folder: Option<PathBuf>) {
        self.past.insert(0, Past { at, minutes, folder });
        self.past.truncate(PAST);
    }
}

impl Stage {
    pub fn save_spaces(&mut self) -> bool {
        if !self.spaces_unavailable {
            match save(&self.spaces) {
                Ok(()) => return true,
                Err(e) => eprintln!("spaces: {e}"),
            }
        }
        self.spaces_unavailable = true;
        false
    }

    /// The one whose link we are at.
    pub fn at_space(&self) -> Option<usize> {
        let link = self.invite.as_ref()?;
        self.spaces.iter().position(|space| space.link().same(link))
    }

    /// Whether they came to a space of ours, which then isn't one of the recent calls too.
    pub fn met_at_space(&mut self, name: &str) -> bool {
        let Some(i) = self.at_space() else { return false };
        self.spaces[i].met(name, !self.met);
        self.save_spaces();
        true
    }

    pub fn space_over(&mut self) {
        if let (Some(i), Some(time)) = (self.at_space(), self.lasted) {
            let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
            let folder = self.tape.done.last().map(|folder| folder.path.clone());
            self.spaces[i].over(now, time.as_secs().div_ceil(60), folder);
            self.save_spaces();
        }
    }

    pub fn open_space(&mut self, i: usize, cx: &mut Context<Self>) {
        self.space = Some(i);
        self.naming = None;
        self.trouble = None;
        self.invite = Some(self.spaces[i].link());
        self.crowd = None;
        self.look();
        cx.notify();
    }

    /// Sees who is in them now.
    pub fn look_at_spaces(&self) {
        for link in self.spaces.iter().map(Space::link) {
            self.call.look(link.site(), link.room, link.secret);
        }
    }

    fn name_space(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let naming = cx.new(|cx| Field::new(String::new(), LONGEST_NAME, cx));
        window.focus(&naming.read(cx).focus.clone(), cx);
        self.naming = Some(naming);
        cx.notify();
    }

    fn make_space(&mut self, cx: &mut Context<Self>) {
        let Some(naming) = &self.naming else { return };
        let name = naming.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.naming = None;
            return cx.notify();
        }
        self.spaces.push(Space::new(&name, &host()));
        if self.save_spaces() {
            self.open_space(self.spaces.len() - 1, cx);
        } else {
            self.spaces.pop();
            self.naming = None;
            cx.notify();
        }
    }

    /// On the first screen.
    pub fn space_list(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        if self.spaces_unavailable {
            return div().text_color(theme.leave).child("couldn't read or save your spaces. restart after checking the saved file.").into_any_element();
        }
        let new = self
            .choice("new space")
            .debug_selector(|| "new space".into())
            .gap(theme.px(5.))
            .my(theme.px(-5.))
            .mr(theme.px(-8.))
            .pr(theme.px(8.))
            .child(icon(icon::PLUS, theme.icon_small(), theme.ink))
            .child("new space")
            .on_click(cx.listener(|this, _, window, cx| this.name_space(window, cx)));
        let naming = self.naming.as_ref().map(|naming| {
            let make = self.big_button("make space", None, "make it", true).on_click(cx.listener(|this, _, _, cx| this.make_space(cx)));
            div()
                .mt(theme.px(8.))
                .flex()
                .gap(theme.px(8.))
                .on_action(cx.listener(|this, _: &field::Submit, _, cx| this.make_space(cx)))
                .child(self.name_box(naming, window, cx))
                .child(make)
        });
        // What is on or comes next is on top, and what has no time keeps its place below.
        let now = calendar::now();
        let mut order: Vec<_> = (0..self.spaces.len()).collect();
        order.sort_by_key(|&i| {
            let space = &self.spaces[i];
            let on = self.there.get(&space.link().room).copied().and_then(recent::at_ours).is_some();
            if on { i64::MIN } else { space.when.as_ref().and_then(|when| when.here().until_next(now)).unwrap_or(i64::MAX) }
        });
        let rows: Vec<_> = order.into_iter().map(|i| self.space_row(i, cx).into_any_element()).collect();
        let none = self.spaces.is_empty() && self.naming.is_none();
        div()
            .child(div().flex().items_center().justify_between().font_weight(FontWeight(600.)).child("your spaces").child(new.font_weight(FontWeight(400.))))
            .children(naming)
            .when(none, |list| list.child(div().mt(theme.px(4.)).text_color(theme.quiet).child("a call that comes back, with its own link.")))
            .child(div().mt(theme.px(6.)).mx(theme.px(-8.)).flex().flex_col().gap(theme.px(2.)).children(rows))
            .into_any_element()
    }

    fn name_box(&self, naming: &Entity<Field>, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        div()
            .flex_1()
            .min_w_0()
            .px(theme.px(9.))
            .h(theme.px(HIGH_LARGE))
            .flex()
            .flex_col()
            .justify_center()
            .rounded(theme.px(CORNER))
            .border_1()
            .border_color(Rgba { a: 0.4, ..theme.ink })
            .relative()
            .when(naming.read(cx).text().is_empty(), |name| {
                name.child(div().absolute().text_color(theme.quiet).child("what is it called?"))
            })
            .child(field(naming, theme.accent, window, cx))
    }

    fn space_row(&self, i: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let space = &self.spaces[i];
        let there = self.there.get(&space.link().room).copied().and_then(recent::at_ours);
        let soon = there.is_some() || space.when.as_ref().is_some_and(|when| when.here().soon(calendar::now()));
        // A time is worth reading, and one that is near stands out. "any time" is not news.
        let (color, words) = match (&there, &space.when) {
            (Some(there), _) => (theme.accent, there.clone()),
            (None, Some(when)) => match when.here().next_words(calendar::now()) {
                Some(next) => (if soon { theme.accent } else { theme.ink }, next),
                None => (theme.quiet, "it's over".into()),
            },
            (None, None) => (theme.quiet, "any time".into()),
        };
        let blocks = (0..space.who.len().min(3)).map(|i| ended::person(theme.person(i + 1), false, 18. * theme.size, Point::default()));
        let link = space.link();
        let here = self.there.get(&link.room).is_some_and(|crowd| crowd.here > 0);
        let word = if here { "join" } else { "start" };
        // Only the one that is near is filled. The others show their edge once the mouse is on the row.
        let start = match soon {
            true => self.main_act("start space", word),
            false => self
                .act("start space", word, true)
                .border_color(Rgba { a: 0., ..theme.ink })
                .text_color(theme.quiet)
                .group_hover("space", |start| start.border_color(Rgba { a: 0.4, ..theme.ink }).text_color(theme.ink)),
        };
        // As wide either way, and in both weights.
        let start = start
            .w(px(theme.text * 4.2))
            .px_0()
            .flex()
            .justify_center()
            .debug_selector(move || format!("start space {i}"))
            .flex_none()
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.wait_at(link.clone(), true, window, cx)
            }));
        self.choice(("space", i))
            .debug_selector(move || format!("space {i}"))
            .group("space")
            .pr(theme.px(8.))
            .py(theme.px(7.))
            .when(soon, |row| row.bg(Rgba { a: 0.14, ..theme.accent }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(px(theme.head())).font_weight(FontWeight(600.)).child(space.name.clone()))
                    .child(div().truncate().text_color(color).when(soon, |words| words.font_weight(FontWeight(600.))).child(words)),
            )
            .child(div().flex().flex_none().gap(theme.px(2.)).children(blocks))
            .child(start)
            .on_click(cx.listener(move |this, _, _, cx| this.open_space(i, cx)))
    }

    /// The page of one.
    pub fn space_page(&self, i: usize, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let space = &self.spaces[i];
        let link = space.link();
        let line = Rgba { a: 0.14, ..theme.ink };
        let part = |name: &'static str| {
            div()
                .mt(px(18.))
                .pt(px(16.))
                .border_t_1()
                .border_color(line)
                .flex()
                .child(div().flex_none().w(px(104.)).text_color(theme.quiet).child(name))
        };
        let side = || div().flex_1().min_w_0().flex().flex_col();
        let here = self.crowd.is_some_and(|crowd| crowd.here > 0);
        // An older one doesn't know of it, and says so by not saying it.
        let cannot = space.waits && self.crowd.is_some_and(|crowd| !crowd.waits);
        let start = self.big_button("start", Some(icon::CAMERA), if here { "join" } else { "start" }, true).on_click(
            cx.listener(move |this, _, window, cx| this.wait_at(link.clone(), true, window, cx)),
        );
        let past: Vec<_> = space.past.iter().map(|past| {
            let date = calendar::local(past.at).0;
            div()
                .py(px(3.))
                .flex()
                .gap(px(14.))
                .child(div().flex_1().child(calendar::date_words(date)))
                .children(past.folder.as_ref().and_then(|path| self.past_folder(path, cx)))
                .child(div().text_color(theme.quiet).child(calendar::minutes_words(past.minutes)))
        }).collect();
        let when = space.when.as_ref().map_or_else(|| "whenever you start it".into(), |when| when.here().words());
        let page = div()
            .w(px(560.))
            .flex_none()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme.title()))
                            .line_height(px(theme.title() * 1.2))
                            .font_weight(FontWeight(theme.light))
                            .child(space.name.clone()),
                    )
                    .children(self.crowd.and_then(recent::at_ours).map(|there| div().flex_none().text_color(theme.accent).child(there)))
                    .child(start),
            )
            .child(
                part("the link").child(
                    side()
                        .child(self.link_box(cx))
                        .child(
                            div().mt(px(4.)).ml(px(-10.)).flex().items_center().gap(px(2.)).child(
                                self.button("replace link", icon::RENEW, "replace the link", Look::Plain)
                                    .on_click(cx.listener(move |this, _, window, cx| this.replace_link(i, window, cx))),
                            )
                            .child(div().text_color(theme.quiet).child("the old one won't lead to you anymore")),
                        )
                        .child(div().mt(px(6.)).child(self.check("space waits", space.waits, "people wait until you let them in", Self::hold_space, cx)))
                        .when(cannot, |side| {
                            side.child(div().mt(px(2.)).text_color(theme.leave).child("this server can't do that yet, so they come right in."))
                        }),
                ),
            )
            .child(
                part("when").items_center().child(
                    side().flex_row().items_center().justify_between().child(when).child(
                        self.button("space calendar", icon::CALENDAR, "add to a calendar", Look::Plain)
                            .mr(px(-10.))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.form = Some(Form::open(this.spaces[i].when.clone()));
                                cx.notify();
                            })),
                    ),
                ),
            )
            .child(
                part("on this mac").child(
                    side()
                        // The rows stand off each other, but not off the line.
                        .when(!past.is_empty(), |side| side.mt(px(-3.)))
                        .children(past)
                        .when(space.past.is_empty(), |side| side.child("the calls you have here show up as a list."))
                        .child(
                            div().mt(px(8.)).ml(px(-10.)).flex().child(
                                self.button("remove space", icon::CLEAR, "remove this space", Look::Plain)
                                    .on_click(cx.listener(move |this, _, window, cx| this.remove_space(i, window, cx))),
                            ),
                        ),
                ),
            );
        div()
            .id("space page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .py(px(24.))
            .on_mouse_down(gpui::MouseButton::Left, crate::stay)
            .when(self.spaces_unavailable, |page| page.child(div().text_color(theme.leave).child("couldn't save your spaces. your saved file was not replaced.")))
            .children(self.trouble.map(|trouble| div().text_color(theme.leave).child(trouble)))
            .child(page)
            .children(self.form.as_ref().map(|form| self.calendar_form(i, form, window, cx)))
    }

    /// The link says whether people wait there, so it takes another one.
    fn hold_space(&mut self, waits: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.space else { return };
        let title = if waits { "Make people wait?" } else { "Let people come right in?" };
        self.new_link(i, waits, title, window, cx);
    }

    fn replace_link(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.new_link(i, self.spaces[i].waits, "Replace the link?", window, cx);
    }

    fn new_link(&mut self, i: usize, waits: bool, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let detail = match waits == self.spaces[i].waits {
            true => "The old one won't lead to you anymore, in a calendar either.",
            false => "This takes a new link. The old one won't lead to you anymore, in a calendar either.",
        };
        let answers = [PromptButton::new("Replace the Link"), PromptButton::cancel("Cancel")];
        let answer = window.prompt(PromptLevel::Info, title, Some(detail), &answers, cx);
        let id = self.spaces[i].id.clone();
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| {
                    if let Some(i) = this.spaces.iter().position(|space| space.id == id) {
                        let old = this.spaces[i].clone();
                        this.spaces[i].waits = waits;
                        this.spaces[i].renew(&host());
                        if this.save_spaces() {
                            this.open_space(i, cx);
                        } else {
                            this.spaces[i] = old;
                            cx.notify();
                        }
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn remove_space(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let detail = Some("Its link and its list of calls go too. This can't be undone.");
        let answers = [PromptButton::new("Remove"), PromptButton::cancel("Cancel")];
        let answer = window.prompt(PromptLevel::Info, &format!("Remove {}?", self.spaces[i].name), detail, &answers, cx);
        let id = self.spaces[i].id.clone();
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                this.update_in(cx, |this, window, cx| {
                    let old = this.spaces.clone();
                    this.spaces.retain(|space| space.id != id);
                    if this.save_spaces() {
                        this.go_home(window, cx);
                    } else {
                        this.spaces = old;
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_spaces_are_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("aerogel-space-test-{}", link::random(b"abcdefghijklmnopqrstuvwxyz234567", 20)));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("spaces.toml");
        let space = Space::new("test", "call.example.com");
        assert!(load_at(&path).unwrap().is_empty());
        save_at(&path, &[space.clone()]).unwrap();
        assert_eq!(load_at(&path).unwrap(), [space.clone()]);
        for damaged in ["", "[[space]]\nname = \"lost\"\n"] {
            std::fs::write(&path, damaged).unwrap();
            assert!(load_at(&path).is_err());
            assert!(save_at(&path, &[space.clone()]).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn survives_the_file() {
        let mut space = Space::new("Ana's \"good\" lessons", "call.example.com");
        assert!(Link::read(&space.link().web()).is_some());
        space.met("Ana", true);
        space.when = Some(When::new(20_000, 960));
        space.waits = true;
        assert!(space.link().room.starts_with('w') && Link::read(&space.link().web()).is_some());
        for minutes in 0..12 {
            space.over(1, minutes, None);
        }
        assert_eq!((space.past.len(), space.past[0].minutes), (PAST, 11));
        let plain = Space::new("chess", "call.example.com");
        let text = toml::to_string(&File { space: vec![space.clone(), plain.clone()] }).unwrap();
        assert_eq!(toml::from_str::<File>(&text).unwrap().space, [space, plain]);
    }

    #[test]
    fn another_link_is_still_the_same_space() {
        let mut space = Space::new("chess", "call.example.com");
        let (id, link) = (space.id.clone(), space.link());
        space.renew("call.example.com");
        assert!(space.id == id && space.name == "chess" && !space.link().same(&link));
    }

    #[test]
    fn who_came_the_last_time() {
        let mut space = Space::new("chess", "call.example.com");
        for (name, first) in [("Ana", true), ("Ben", false), ("Ana", false), ("Eve", true)] {
            space.met(name, first);
        }
        assert_eq!(space.who, ["Eve"]);
    }
}
