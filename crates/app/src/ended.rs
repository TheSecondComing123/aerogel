use std::time::Duration;

/// A length of time as people say it, to the second, minute or hour.
pub fn spoken(time: Duration) -> String {
    let count = |n: u64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    match time.as_secs() {
        s @ 0..60 => count(s, "second"),
        s @ 60..3600 => count(s / 60, "minute"),
        s if s % 3600 < 60 => count(s / 3600, "hour"),
        s => format!("{} {}", count(s / 3600, "hour"), count(s % 3600 / 60, "minute")),
    }
}

#[test]
fn speaks_time() {
    for (seconds, want) in [
        (0, "0 seconds"),
        (1, "1 second"),
        (59, "59 seconds"),
        (60, "1 minute"),
        (24 * 60 + 40, "24 minutes"),
        (3600, "1 hour"),
        (2 * 3600 + 61, "2 hours 1 minute"),
    ] {
        assert_eq!(spoken(Duration::from_secs(seconds)), want);
    }
}
