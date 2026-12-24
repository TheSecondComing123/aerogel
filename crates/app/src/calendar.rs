//! A call as an event for any calendar, made here so that nobody else sees the link. The page's is
//! web/src/lib/calendar.ts.
use gpui::Context;

use crate::{Stage, link};

const HOUR: u64 = 3_600_000;

/// As calendars write it, from ms since 1970.
fn time(ms: u64) -> String {
    let secs = ms / 1000;
    // Howard Hinnant's civil_from_days, with years that begin in March.
    let days = secs / 86400 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let march = (5 * day + 2) / 153;
    let month = if march < 10 { march + 3 } else { march - 9 };
    let (year, day) = (era * 400 + year + u64::from(month <= 2), day - (153 * march + 2) / 5 + 1);
    format!("{year}{month:02}{day:02}T{:02}{:02}{:02}Z", secs / 3600 % 24, secs / 60 % 60, secs % 60)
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

impl Stage {
    /// Hands it to whichever app opens those, which asks before it adds anything.
    pub fn add_to_calendar(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = &self.invite else { return };
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let file = std::env::temp_dir().join("aerogel-call.ics");
        link::keep(&file, &event(&invite.web(), invite.host(), now));
        cx.open_url(&format!("file://{}", file.display()));
        self.inviting = false;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
