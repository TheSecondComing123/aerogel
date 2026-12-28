//! The calls we were in lately, to get back to without looking for the link.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px};
use serde::{Deserialize, Serialize};

use crate::link::{self, Link};
use crate::{Stage, host};

/// How many are kept.
pub const CALLS: usize = 5;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Recent {
    link: String,
    /// Who we met there, the last time.
    who: Vec<String>,
    /// In seconds since 1970.
    when: u64,
}

#[cfg(test)]
impl Recent {
    pub fn of(link: &Link) -> Self {
        Self { link: link.web(), who: vec!["Maximiliana Featherstone".into(), "Ana".into()], when: 0 }
    }
}

#[derive(Default, Deserialize, Serialize)]
struct File {
    #[serde(default)]
    call: Vec<Recent>,
}

fn file() -> std::path::PathBuf {
    crate::Theme::path().with_file_name("recent.toml")
}

/// Newest first.
pub fn load() -> Vec<Recent> {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let file: File = toml::from_str(&text).unwrap_or_else(|e| {
        eprintln!("recent: {e}");
        File::default()
    });
    file.call
}

/// Only for us to read: the links have their keys.
pub fn save(call: &[Recent]) {
    link::keep(&file(), &toml::to_string(&File { call: call.to_vec() }).unwrap());
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// `first` if nobody else has been in the call since we came.
fn add(calls: &mut Vec<Recent>, link: String, name: &str, first: bool, when: u64) {
    let at = calls.iter().position(|call| call.link == link);
    let mut who = at.map(|at| calls.remove(at).who).unwrap_or_default();
    if first {
        who.clear();
    }
    if !who.iter().any(|other| other == name) {
        who.push(name.into());
    }
    calls.insert(0, Recent { link, who, when });
    calls.truncate(CALLS);
}

/// The site says the same, web/src/lib/recent.ts.
pub fn names(who: &[String]) -> String {
    // A name written from right to left would turn the words around it too.
    let turns = |c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}');
    let apart = |name: &String| if name.contains(turns) { format!("\u{2068}{name}\u{2069}") } else { name.clone() };
    match &who.iter().map(apart).collect::<Vec<_>>()[..] {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, _] => format!("{one}, {two} and 1 other"),
        [one, two, more @ ..] => format!("{one}, {two} and {} others", more.len()),
    }
}

/// The site says the same.
pub fn there_now(people: usize) -> String {
    if people == 1 { "1 person there now".into() } else { format!("{people} people there now") }
}

/// Who is at a call of ours, if anyone is.
pub fn at_ours(crowd: call::Crowd) -> Option<String> {
    match crowd {
        call::Crowd { waiting: 1, .. } => Some("1 person waiting".into()),
        call::Crowd { waiting: 2.., .. } => Some(format!("{} people waiting", crowd.waiting)),
        call::Crowd { here: 1.., .. } => Some(there_now(crowd.here)),
        _ => None,
    }
}

/// The site says the same.
fn ago(time: Duration) -> String {
    let count = |n: u64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match time.as_secs() / 60 {
        0 => "just now".into(),
        minutes @ 1..60 => count(minutes, "minute"),
        minutes @ 60..1440 => count(minutes / 60, "hour"),
        minutes => count(minutes / 1440, "day"),
    }
}

impl Stage {
    /// Someone is in the call with us, so it's one to get back to. The link that is always ours
    /// has its own place.
    pub fn keep_recent(&mut self, name: &str) {
        if name.is_empty() || self.met_at_space(name) {
            return;
        }
        if let Some(link) = self.invite.as_ref().filter(|_| !self.at_ours()) {
            add(&mut self.recent, link.web(), name, !self.met, now());
            save(&self.recent);
        }
    }

    pub fn recents(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let rows = self.recent.iter().enumerate().map(|(i, call)| self.recent_row(i, call, cx));
        let title = div().pb(theme.px(4.)).text_color(theme.quiet).child("recent calls");
        div()
            .child(title)
            // Lines the names up with the title, and the times with what is above.
            .child(div().mx(theme.px(-8.)).children(rows))
    }

    fn recent_row(&self, i: usize, call: &Recent, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let link = call.link.clone();
        let there = Link::read(&link).and_then(|link| self.there.get(&link.room).copied()).filter(|crowd| crowd.here > 0);
        let time = Duration::from_secs(now().saturating_sub(call.when));
        let (color, words) = match there {
            Some(crowd) => (theme.accent, there_now(crowd.here)),
            None => (theme.quiet, ago(time)),
        };
        self.choice(("recent", i))
            .debug_selector(move || format!("recent {i}"))
            .group("recent")
            .relative()
            .pr(theme.px(8.))
            .py(theme.px(3.))
            // Behind us, so quieter than what is ahead. Someone there now is not.
            .child(div().flex_1().min_w_0().truncate().when(there.is_some(), |names| names.font_weight(FontWeight(600.))).child(names(&call.who)))
            .child(div().flex_none().text_color(color).group_hover("recent", |words| words.opacity(0.)).child(words))
            .child(
                self.close_button(("forget", i), "forget")
                    .debug_selector(move || format!("forget {i}"))
                    .absolute()
                    .right(px(2.))
                    .py(theme.px(3.))
                    .opacity(0.)
                    .group_hover("recent", |close| close.opacity(1.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.recent.remove(i);
                        save(&this.recent);
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.visit(&link, window, cx);
            }))
    }

    /// Sees who is in them now. Only on the server we use anyway: the others needn't know each
    /// time we open the app.
    pub fn look_at_recents(&self) {
        let links = self.recent.iter().filter_map(|call| Link::read(&call.link));
        for link in links.filter(|link| link.host() == host()) {
            self.call.look(link.site(), link.room, link.secret);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_calls_and_who_was_there() {
        let mut calls = vec![];
        for (when, (link, name, first)) in
            [("a", "Ana", true), ("a", "Ben", false), ("a", "Ana", false), ("b", "Eve", true)].into_iter().enumerate()
        {
            add(&mut calls, link.into(), name, first, when as u64);
        }
        assert_eq!(calls.iter().map(|call| names(&call.who)).collect::<Vec<_>>(), ["Eve", "Ana and Ben"]);
        add(&mut calls, "a".into(), "Kai", true, 9);
        assert_eq!((calls[0].link.as_str(), names(&calls[0].who).as_str(), calls.len()), ("a", "Kai", 2));
        for link in ["c", "d", "e", "f"] {
            add(&mut calls, link.into(), "Kai", true, 9);
        }
        assert_eq!((calls.len(), calls[0].link.as_str()), (CALLS, "f"));
        let text = toml::to_string(&File { call: calls.clone() }).unwrap();
        assert_eq!(toml::from_str::<File>(&text).unwrap().call, calls);
    }

    /// The same cases as in web/src/lib/lib.test.ts.
    #[test]
    fn says_who_and_when() {
        let who = |n| names(&["Ana", "Ben", "Eve", "Kai"].map(String::from)[..n]);
        assert_eq!([1, 2, 3, 4].map(who), ["Ana", "Ana and Ben", "Ana, Ben and 1 other", "Ana, Ben and 2 others"]);
        assert_eq!(names(&["דנה", "Ben"].map(String::from)), "\u{2068}דנה\u{2069} and Ben");
        for (seconds, want) in [
            (59, "just now"),
            (60, "1 minute ago"),
            (3599, "59 minutes ago"),
            (7200, "2 hours ago"),
            (86400, "1 day ago"),
            (3 * 86400, "3 days ago"),
        ] {
            assert_eq!(ago(Duration::from_secs(seconds)), want);
        }
    }
}
