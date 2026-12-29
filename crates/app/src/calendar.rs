//! A call as an event for any calendar, made here so that nobody else sees the link. The page's is
//! web/src/lib/calendar.ts.
use std::time::UNIX_EPOCH;

use gpui::{Context, Div, FontWeight, IntoElement, MouseButton, Rgba, ScrollHandle, SharedString, Window, anchored, deferred, div, point, prelude::*, px, rgb};
use objc2::rc::Retained;
use objc2_foundation::{NSDate, NSString, NSTimeZone};
use serde::{Deserialize, Serialize};

use crate::space::Space;
use crate::{Stage, link};

const HOUR: u64 = 3_600_000;

/// As calendars write it, from ms since 1970.
fn time(ms: u64) -> String {
    let secs = ms / 1000;
    let (year, month, day) = civil((secs / 86400) as i64);
    format!("{year}{month:02}{day:02}T{:02}{:02}{:02}Z", secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

/// The year, month and day of a day counted from 1970: Howard Hinnant's civil_from_days, with
/// years that begin in March.
pub fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let march = (5 * day + 2) / 153;
    let month = if march < 10 { march + 3 } else { march - 9 };
    (era * 400 + year + i64::from(month <= 2), month, day - (153 * march + 2) / 5 + 1)
}

/// The day, counted from 1970, and the minute of it, on a clock here.
pub type Local = (i64, i64);

pub fn local(ms: u64) -> Local {
    day_and_minute(clock_in(&NSTimeZone::localTimeZone(), ms as i64 / 60_000))
}

/// What a clock in `zone` says then, both in minutes since 1970.
fn clock_in(zone: &NSTimeZone, minutes: i64) -> i64 {
    // Not today's: the clock may have changed since.
    let date = NSDate::dateWithTimeIntervalSince1970(minutes as f64 * 60.);
    minutes + zone.secondsFromGMTForDate(&date) as i64 / 60
}

fn day_and_minute(minutes: i64) -> Local {
    (minutes.div_euclid(1440), minutes.rem_euclid(1440))
}

pub fn now() -> Local {
    local(ms_now())
}

fn ms_now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn weekday(day: i64) -> &'static str {
    ["thursday", "friday", "saturday", "sunday", "monday", "tuesday", "wednesday"][day.rem_euclid(7) as usize]
}

pub fn date_words(day: i64) -> String {
    let (_, month, day) = civil(day);
    let months = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    format!("{day} {}", months[month as usize - 1])
}

fn clock(minute: i64) -> String {
    let (hour, half) = (minute / 60, if minute < 720 { "am" } else { "pm" });
    format!("{}:{:02} {half}", (hour + 11) % 12 + 1, minute % 60)
}

pub fn minutes_words(minutes: u64) -> String {
    let count = |n: u64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    match (minutes / 60, minutes % 60) {
        (0, minutes) => count(minutes, "minute"),
        (hours, 0) => count(hours, "hour"),
        (hours, minutes) => format!("{} {}", count(hours, "hour"), count(minutes, "minute")),
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
    Monthly,
}

/// When a call is, on the clock where it was made, so it stays at four when the clocks change.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct When {
    /// The first day, from 1970, and the minute of it.
    day: i64,
    minute: i64,
    lasts: u64,
    #[serde(default)]
    repeat: Repeat,
    /// The last day, if there is one.
    until: Option<i64>,
    /// Where that clock is. We may have travelled since.
    #[serde(default)]
    zone: Option<String>,
    /// How many days later that is here than there. Months aren't all as long, so it matters where the day was picked.
    #[serde(skip)]
    later: i64,
}

impl When {
    /// As a space's file has it.
    pub fn kept(&self) -> rules::space::Time {
        let repeat = match self.repeat {
            Repeat::Never => "never",
            Repeat::Daily => "daily",
            Repeat::Weekly => "weekly",
            Repeat::Monthly => "monthly",
        };
        rules::space::Time { day: self.day, minute: self.minute, lasts: self.lasts, repeat: repeat.into(), until: self.until, zone: self.zone.clone() }
    }

    pub fn of(time: rules::space::Time) -> Self {
        let repeat = match &*time.repeat {
            "daily" => Repeat::Daily,
            "weekly" => Repeat::Weekly,
            "monthly" => Repeat::Monthly,
            _ => Repeat::Never,
        };
        Self { day: time.day, minute: time.minute, lasts: time.lasts, repeat, until: time.until, zone: time.zone, later: 0 }
    }

    pub fn new(day: i64, minute: i64) -> Self {
        Self { day, minute, lasts: 30, repeat: Repeat::Never, until: None, zone: None, later: 0 }
    }

    /// The same, on the clock here.
    pub fn here(&self) -> Self {
        self.on_the_clock_in(&NSTimeZone::localTimeZone(), ms_now() as i64 / 60_000)
    }

    fn made_in(&self) -> Option<Retained<NSTimeZone>> {
        NSTimeZone::timeZoneWithName(&NSString::from_str(self.zone.as_ref()?))
    }

    // ponytail: goes by the next one. Later ones are an hour off while only one of two places has changed its clocks.
    fn on_the_clock_in(&self, here: &NSTimeZone, now: i64) -> Self {
        let name = here.name().to_string();
        let Some(zone) = self.made_in().filter(|_| self.zone.as_ref() != Some(&name)) else { return self.clone() };
        let day = self.next(day_and_minute(clock_in(&zone, now))).unwrap_or(self.day);
        let there = day * 1440 + self.minute;
        let ahead = clock_in(&zone, there) - there;
        let (moved, minute) = day_and_minute(clock_in(here, there - ahead));
        let shift = moved - day;
        Self { day: self.day + shift, minute, until: self.until.map(|until| until + shift), zone: Some(name), later: self.later + shift, ..self.clone() }
    }

    fn on(&self, day: i64) -> bool {
        let regular = match self.repeat {
            Repeat::Never => day == self.day,
            Repeat::Daily => true,
            Repeat::Weekly => (day - self.day) % 7 == 0,
            // A month without that day is left out, as calendars do.
            Repeat::Monthly => civil(day - self.later).2 == civil(self.day - self.later).2,
        };
        regular && day >= self.day && self.until.is_none_or(|until| day <= until)
    }

    /// The days it is on, from `day` on.
    fn days(&self, day: i64) -> impl Iterator<Item = i64> {
        let from = day.max(self.day);
        // The 31st can be two months away.
        (from..from + 800).filter(|&day| self.on(day))
    }

    /// The day of the one that is on, or comes next.
    fn next(&self, (today, minute): Local) -> Option<i64> {
        // One may go on past midnight.
        self.days(today - 1).find(|day| (day - today) * 1440 + self.minute + self.lasts as i64 > minute)
    }

    pub fn next_words(&self, now: Local) -> Option<String> {
        let day = self.next(now)?;
        let name = match day - now.0 {
            ..=0 => "today".into(),
            1 => "tomorrow".into(),
            2..7 => weekday(day).into(),
            _ => date_words(day),
        };
        Some(format!("{name} at {}", clock(self.minute)))
    }

    /// How many minutes until the next one starts. Below zero, it is on.
    pub fn until_next(&self, now: Local) -> Option<i64> {
        self.next(now).map(|day| (day - now.0) * 1440 + self.minute - now.1)
    }

    /// Within the hour, or on now.
    pub fn soon(&self, now: Local) -> bool {
        self.until_next(now).is_some_and(|minutes| minutes <= 60)
    }

    pub fn words(&self) -> String {
        let day = match self.repeat {
            Repeat::Never => date_words(self.day),
            Repeat::Daily => "every day".into(),
            Repeat::Weekly => format!("every {}", weekday(self.day)),
            Repeat::Monthly if self.later < 0 && civil(self.day - self.later).2 == 1 => "the last day of every month".into(),
            Repeat::Monthly => format!("day {} of every month", civil(self.day).2),
        };
        let until = self.until.filter(|_| self.repeat != Repeat::Never).map_or_else(String::new, |until| format!(", until {}", date_words(until)));
        format!("{day} at {}, for {}{until}", clock(self.minute), minutes_words(self.lasts))
    }
}

/// Letters that mean something in such a file, and lines of at most 75 bytes.
fn text(name: &str, words: &str) -> String {
    let words = words.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(['\r', '\n'], " ");
    let mut line = 0;
    format!("{name}:{words}").chars().fold(String::new(), |mut all, letter| {
        if line + letter.len_utf8() > 75 {
            all += "\r\n ";
            line = 1;
        }
        line += letter.len_utf8();
        all.push(letter);
        all
    })
}

/// Half an hour from the next full hour on. They move it to when they mean.
fn event(link: &str, host: &str, now: u64) -> String {
    let from = (now / HOUR + 1) * HOUR;
    let lines = [
        "BEGIN:VCALENDAR".into(),
        "VERSION:2.0".into(),
        "PRODID:-//aerogel//call//EN".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{now}@{}", host.split(':').next().unwrap()),
        format!("DTSTAMP:{}", time(now)),
        format!("DTSTART:{}", time(from)),
        format!("DTEND:{}", time(from + HOUR / 2)),
        "SUMMARY:aerogel call".into(),
        format!("LOCATION:{link}"),
        format!("URL:{link}"),
        format!("DESCRIPTION:{link}"),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
    ];
    lines.map(|line: String| line + "\r\n").concat()
}

/// A space, over the one of it that is there already.
fn space_event(space: &Space, when: &When, zone: &str, now: u64) -> String {
    let at = |minute: i64| {
        let (year, month, day) = civil(when.day + minute / 1440);
        format!("TZID={zone}:{year}{month:02}{day:02}T{:02}{:02}00", minute / 60 % 24, minute % 60)
    };
    let link = space.link();
    let often = match when.repeat {
        Repeat::Never => None,
        Repeat::Daily => Some("DAILY"),
        Repeat::Weekly => Some("WEEKLY"),
        Repeat::Monthly => Some("MONTHLY"),
    };
    // How many, not until when: that would have to be in another time zone.
    let count = when.until.map_or_else(String::new, |until| format!(";COUNT={}", (when.day..=until).filter(|&day| when.on(day)).count()));
    let lines = [
        "BEGIN:VCALENDAR".into(),
        "VERSION:2.0".into(),
        "PRODID:-//aerogel//call//EN".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{}@{}", space.id, link.host().split(':').next().unwrap()),
        format!("SEQUENCE:{}", space.sent),
        format!("DTSTAMP:{}", time(now)),
        format!("DTSTART;{}", at(when.minute)),
        format!("DTEND;{}", at(when.minute + when.lasts as i64)),
    ]
    .into_iter()
    .chain(often.map(|often| format!("RRULE:FREQ={often}{count}")))
    .chain([
        text("SUMMARY", &space.name),
        text("LOCATION", &link.web()),
        text("URL", &link.web()),
        text("DESCRIPTION", &link.web()),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
    ]);
    lines.map(|line: String| line + "\r\n").collect()
}

/// Which list of the form is open.
#[derive(Clone, Copy, Debug, PartialEq)]
enum List {
    Day,
    Minute,
    Lasts,
    Until,
}

pub struct Form {
    when: When,
    today: i64,
    list: Option<List>,
    scroll: ScrollHandle,
}

impl Form {
    /// On the clock where it was made, or saving it while we travel would move the later ones.
    pub fn open(when: Option<When>) -> Self {
        let zone = when.as_ref().and_then(When::made_in).unwrap_or_else(NSTimeZone::localTimeZone);
        let mut form = Self::new(when, day_and_minute(clock_in(&zone, ms_now() as i64 / 60_000)));
        form.when.zone = Some(zone.name().to_string());
        form
    }

    /// As it was, or the next full hour.
    fn new(when: Option<When>, now: Local) -> Self {
        let hour = now.1 / 60 + 1;
        let mut when = when.unwrap_or_else(|| When::new(now.0 + hour / 24, hour % 24 * 60));
        // One that repeats goes on from its next day.
        when.day = when.next(now).unwrap_or(now.0);
        when.until = when.until.filter(|&until| until > when.day);
        Self { when, today: now.0, list: None, scroll: ScrollHandle::new() }
    }

    /// What a list offers, what each says, and which is picked.
    fn choices(&self, list: List) -> Vec<(i64, String, bool)> {
        let when = &self.when;
        let all = |values: Vec<i64>, picked: i64, words: &dyn Fn(i64) -> String| values.into_iter().map(|value| (value, words(value), value == picked)).collect();
        match list {
            List::Day => all((self.today..self.today + 60).collect(), when.day, &day_words),
            List::Minute => all((0..96).map(|quarter| quarter * 15).collect(), when.minute, &clock),
            List::Lasts => all(vec![15, 30, 45, 60, 90, 120, 180], when.lasts as i64, &|minutes| minutes_words(minutes as u64)),
            List::Until => {
                let forever = When { until: None, ..when.clone() };
                let days = forever.days(when.day + 1).take(52);
                [NEVER].into_iter().chain(days).map(|day| (day, until_words(day), when.until.unwrap_or(NEVER) == day)).collect()
            }
        }
    }

    fn pick(&mut self, list: List, value: i64) {
        self.list = None;
        match list {
            List::Day => self.when.day = value,
            List::Minute => self.when.minute = value,
            List::Lasts => self.when.lasts = value as u64,
            List::Until => self.when.until = (value != NEVER).then_some(value),
        }
        self.settle();
    }

    /// The last day may not be one of its days anymore.
    fn settle(&mut self) {
        let when = &mut self.when;
        when.until = when.until.filter(|&until| until > when.day && when.repeat != Repeat::Never && when.on(until));
    }
}

const NEVER: i64 = -1;

fn day_words(day: i64) -> String {
    format!("{} {}", &weekday(day)[..3], date_words(day))
}

fn until_words(day: i64) -> String {
    if day == NEVER { "never".into() } else { format!("after {}", date_words(day)) }
}

/// Of the zone's name, America/New_York.
fn city(zone: &str) -> String {
    zone.rsplit('/').next().unwrap().replace('_', " ").to_lowercase()
}

impl Stage {
    pub fn calendar_form(&self, i: usize, form: &Form, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let when = &form.when;
        let label = |words: SharedString| div().mt(px(13.)).mb(px(5.)).text_color(theme.quiet).child(words);
        let repeats = [Repeat::Never, Repeat::Daily, Repeat::Weekly, Repeat::Monthly].map(|repeat| {
            let name = ["never", "daily", "weekly", "monthly"][repeat as usize];
            self.segment(name, when.repeat == repeat).flex_1().flex().justify_center().on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.form {
                    form.when.repeat = repeat;
                    form.settle();
                }
                cx.notify();
            }))
        });
        let zone = when.zone.clone().unwrap_or_default();
        let away = zone != NSTimeZone::localTimeZone().name().to_string();
        let starts = if away { format!("starts, in {}", city(&zone)) } else { "starts".into() };
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.form = None;
            cx.notify();
        };
        let panel = self
            .panel()
            .w(px(380.))
            .px(px(22.))
            .pt(px(18.))
            .pb(px(22.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(theme.lead()))
                            .line_height(px(theme.lead() * 1.3))
                            .font_weight(FontWeight(theme.light))
                            .child(format!("add {} to a calendar", self.spaces[i].name)),
                    )
                    .child(self.close_button("close form", "close").debug_selector(|| "close form".into()).mr(px(-8.)).mt(px(-4.)).on_click(cx.listener(move |this, _, _, cx| close(this, cx)))),
            )
            .child(label(starts.into()))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(self.drop_down(form, List::Day, day_words(when.day), cx).flex_1())
                    .child(self.drop_down(form, List::Minute, clock(when.minute), cx).w(px(112.))),
            )
            .child(label("repeats".into()))
            .child(div().mx(px(-2.)).flex().gap(px(4.)).children(repeats))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().flex_1().child(label("lasts".into())).child(self.drop_down(form, List::Lasts, minutes_words(when.lasts), cx)))
                    .when(when.repeat != Repeat::Never, |row| {
                        let until = until_words(when.until.unwrap_or(NEVER));
                        row.child(div().flex_1().child(label("ends".into())).child(self.drop_down(form, List::Until, until, cx)))
                    }),
            )
            .child(div().mt(px(16.)).text_color(theme.quiet).child(format!(
                "times are for {}. the event has the link in it, so whoever sees it can {}. so can the company that runs the calendar.",
                city(&zone),
                if self.spaces[i].waits { "ask to come in" } else { "come in" }
            )))
            .child(
                div().mt(px(14.)).flex().flex_col().child(
                    self.big_button("open calendar", None, "open in calendar", true)
                        .justify_center()
                        .on_click(cx.listener(move |this, _, _, cx| this.space_to_calendar(i, cx))),
                ),
            );
        let room = window.viewport_size();
        let around = div()
            .id("around form")
            .w(room.width)
            .h(room.height)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(Rgba { a: 0.55, ..rgb(0x11181f) })
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| close(this, cx)))
            .child(panel.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    // Anywhere else in the form only closes the list.
                    cx.stop_propagation();
                    if let Some(form) = &mut this.form {
                        form.list = None;
                    }
                    cx.notify();
                }),
            ));
        deferred(anchored().position(point(px(0.), px(0.))).child(around))
    }

    fn drop_down(&self, form: &Form, list: List, words: String, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let id = ["pick day", "pick time", "pick length", "pick end"][list as usize];
        let open = (form.list == Some(list)).then(|| {
            let choices = form.choices(list);
            let rows = choices.into_iter().enumerate().map(|(i, (value, words, picked))| {
                self.choice((id, i))
                    .debug_selector(move || format!("{id} {i}"))
                    .when(picked, |row| row.font_weight(FontWeight(650.)).bg(Rgba { a: 0.08, ..theme.ink }))
                    .child(words)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(form) = &mut this.form {
                            form.pick(list, value);
                        }
                        cx.notify();
                    }))
            });
            let rows = div().id((id, 1000_usize)).max_h(px(190.)).overflow_y_scroll().track_scroll(&form.scroll).children(rows);
            let list = self.panel().min_w(px(150.)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(rows);
            let list = anchored().snap_to_window_with_margin(px(8.)).child(list);
            div().absolute().top_full().mt(px(4.)).left_0().child(deferred(list).priority(2))
        });
        let button = self
            .select(id, words)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(form) = &mut this.form {
                    form.list = (form.list != Some(list)).then_some(list);
                    form.scroll = ScrollHandle::new();
                    form.scroll.scroll_to_item(form.choices(list).iter().position(|choice| choice.2).unwrap_or(0));
                }
                cx.notify();
            }));
        div().relative().child(button).children(open)
    }

    fn space_to_calendar(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(form) = self.form.take() else { return };
        let old = self.spaces[i].clone();
        let space = &mut self.spaces[i];
        space.sent += 1;
        space.when = Some(form.when.clone());
        let event = space_event(space, &form.when, form.when.zone.as_deref().unwrap_or_default(), ms_now());
        if self.save_spaces() {
            if let Err(e) = open(&event, cx) {
                eprintln!("calendar: {e}");
                self.trouble = Some("couldn't export the calendar event.");
            }
        } else {
            self.spaces[i] = old;
        }
        cx.notify();
    }

    /// Hands it to whichever app opens those, which asks before it adds anything.
    pub fn add_to_calendar(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = &self.invite else { return };
        if let Err(e) = open(&event(&invite.web(), invite.host(), ms_now()), cx) {
            eprintln!("calendar: {e}");
            self.trouble = Some("couldn't export the calendar event.");
        }
        self.inviting = false;
        cx.notify();
    }
}

fn export_file(dir: &std::path::Path, event: &str) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let path = dir.join(format!("aerogel-call-{}.ics", link::random(b"abcdefghijklmnopqrstuvwxyz234567", 20)));
    let mut file = std::fs::OpenOptions::new().mode(0o600).write(true).create_new(true).open(&path)?;
    if let Err(e) = file.write_all(event.as_bytes()).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}

fn open(event: &str, cx: &mut Context<Stage>) -> std::io::Result<()> {
    let dir = std::env::temp_dir();
    // The calendar app may read the URL asynchronously; retain files for a week.
    if let Ok(files) = std::fs::read_dir(&dir) {
        for file in files.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("aerogel-call-") && name.ends_with(".ics")
                && file.file_type().is_ok_and(|kind| kind.is_file())
                && file.metadata().and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age.as_secs() >= 7 * 86400)) {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
    let file = export_file(&dir, event)?;
    cx.open_url(&format!("file://{}", file.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_exports_do_not_replace_one_another() {
        let dir = std::env::temp_dir().join(format!("aerogel-calendar-test-{}", link::random(b"abcdefghijklmnopqrstuvwxyz234567", 20)));
        std::fs::create_dir(&dir).unwrap();
        let a = export_file(&dir, "event one").unwrap();
        let b = export_file(&dir, "event two").unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read_to_string(a).unwrap(), "event one");
        assert_eq!(std::fs::read_to_string(b).unwrap(), "event two");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// 31 December 2026, a thursday.
    const DAY: i64 = 20_818;

    #[test]
    fn a_space_as_an_event() {
        let mut space = Space::new("Piano; with, Ana", "call.example.com");
        (space.id, space.sent) = ("abc".into(), 2);
        let when = When { lasts: 45, repeat: Repeat::Weekly, until: Some(DAY + 21), ..When::new(DAY, 960) };
        let made = space_event(&space, &when, "America/New_York", 1798035005000);
        let start = "UID:abc@call.example.com|SEQUENCE:2|DTSTAMP:20261223T141005Z|DTSTART;TZID=America/New_York:20261231T160000|\
             DTEND;TZID=America/New_York:20261231T164500|RRULE:FREQ=WEEKLY;COUNT=4|SUMMARY:Piano\\; with\\, Ana|LOCATION:";
        assert!(made.contains(&start.replace('|', "\r\n")), "{made}");
        assert!(made.split("\r\n").all(|line| line.len() <= 75));
        assert!(made.replace("\r\n ", "").contains(&format!("URL:{}\r\n", space.link().web())));
        // Past midnight, at the end of the year.
        let late = When { lasts: 90, ..When::new(DAY, 1410) };
        let made = space_event(&space, &late, "Asia/Shanghai", 0);
        assert!(made.contains("DTEND;TZID=Asia/Shanghai:20270101T010000\r\nSUMMARY"), "{made}");
    }

    #[test]
    fn when_the_next_one_is() {
        let weekly = When { lasts: 45, repeat: Repeat::Weekly, until: Some(DAY + 7), ..When::new(DAY, 960) };
        for (now, want) in [
            ((DAY - 8, 0), Some("31 december at 4:00 pm")),
            ((DAY - 3, 0), Some("thursday at 4:00 pm")),
            ((DAY - 1, 1439), Some("tomorrow at 4:00 pm")),
            ((DAY, 1004), Some("today at 4:00 pm")),
            ((DAY, 1005), Some("7 january at 4:00 pm")),
            ((DAY + 7, 1005), None),
        ] {
            assert_eq!(weekly.next_words(now).as_deref(), want, "{now:?}");
        }
        assert!(weekly.soon((DAY, 900)) && !weekly.soon((DAY, 899)) && weekly.soon((DAY, 1000)));
        assert_eq!(weekly.words(), "every thursday at 4:00 pm, for 45 minutes, until 7 january");
        // February has no 31st.
        let monthly = When { repeat: Repeat::Monthly, ..When::new(DAY, 0) };
        assert_eq!(monthly.days(DAY).take(4).map(date_words).collect::<Vec<_>>(), ["31 december", "31 january", "31 march", "31 may"]);
        assert_eq!(monthly.words(), "day 31 of every month at 12:00 am, for 30 minutes");
        // Still on, just after midnight.
        assert_eq!(When::new(DAY, 1430).next((DAY + 1, 5)), Some(DAY));
    }

    #[test]
    fn it_stays_when_it_is_while_we_travel() {
        let zone = |name: &str| NSTimeZone::timeZoneWithName(&NSString::from_str(name)).unwrap();
        let weekly = When { repeat: Repeat::Weekly, until: Some(DAY + 21), zone: Some("America/New_York".into()), ..When::new(DAY, 960) };
        let now = (DAY - 2) * 1440;
        let words = |place: &str| weekly.on_the_clock_in(&zone(place), now).words();
        assert_eq!(words("America/New_York"), "every thursday at 4:00 pm, for 30 minutes, until 21 january");
        assert_eq!(words("America/Los_Angeles"), "every thursday at 1:00 pm, for 30 minutes, until 21 january");
        assert_eq!(words("Asia/Shanghai"), "every friday at 5:00 am, for 30 minutes, until 22 january");
        let back = weekly.on_the_clock_in(&zone("Asia/Shanghai"), now).on_the_clock_in(&zone("America/New_York"), now);
        assert_eq!(back, weekly);
        // The first of a month there is the last of one here, and those aren't all the 28th.
        let monthly = When { repeat: Repeat::Monthly, until: None, zone: Some("Asia/Shanghai".into()), ..When::new(DAY + 1, 660) };
        let ours = monthly.on_the_clock_in(&zone("America/New_York"), now);
        assert_eq!(ours.days(DAY).take(4).map(date_words).collect::<Vec<_>>(), ["31 december", "31 january", "28 february", "31 march"]);
        assert_eq!(ours.words(), "the last day of every month at 10:00 pm, for 30 minutes");
        assert_eq!(ours.on_the_clock_in(&zone("Asia/Shanghai"), now), monthly);
        for made in ["America/New_York", "Asia/Shanghai"] {
            let made = When { zone: Some(made.into()), until: None, ..weekly.clone() };
            let form = Form::open(Some(made.clone()));
            assert_eq!((form.when.zone, form.when.minute), (made.zone, made.minute), "wherever we are");
        }
        assert!(Form::open(None).when.zone.is_some());
    }

    #[test]
    fn the_form_keeps_an_end_that_fits() {
        let mut form = Form::new(None, (DAY, 1430));
        assert_eq!((form.when.day, form.when.minute), (DAY + 1, 0), "the next full hour");
        form.when.repeat = Repeat::Weekly;
        form.pick(List::Until, DAY + 15);
        assert_eq!(form.when.until, Some(DAY + 15));
        form.pick(List::Day, DAY + 2);
        assert_eq!(form.when.until, None, "not one of its days anymore");
        assert_eq!(form.choices(List::Until)[1].1, "after 9 january");
    }

    /// The same as in web/src/lib/lib.test.ts.
    #[test]
    fn a_call_as_an_event() {
        let link = "https://call.example.com/r/2bb80d537b1da3e38bd3#abcdefghijklmnopqrst-_";
        let made = event(link, "call.example.com", 1798035005000);
        let want = format!(
            "BEGIN:VCALENDAR|VERSION:2.0|PRODID:-//aerogel//call//EN|BEGIN:VEVENT|UID:1798035005000@call.example.com|\
             DTSTAMP:20261223T141005Z|DTSTART:20261223T150000Z|DTEND:20261223T153000Z|SUMMARY:aerogel call|\
             LOCATION:{link}|URL:{link}|DESCRIPTION:{link}|END:VEVENT|END:VCALENDAR|"
        );
        assert_eq!(made, want.replace('|', "\r\n"));
        assert!(event(link, "localhost:5173", 1798759800000).contains("DTSTART:20270101T000000Z"));
        assert_eq!(time(1_835_352_000_000), "20280228T120000Z");
        assert_eq!(time(1_835_438_400_000), "20280229T120000Z");
        assert_eq!(time(1_835_524_800_000), "20280301T120000Z");
    }
}
