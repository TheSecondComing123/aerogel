//! A space as a file, which the app and the site both save and open. Whoever has it can open the
//! room and is its host, so nothing in it is taken on trust: its size, its shape and every field.

/// More than any real one, by far.
pub const LARGEST: usize = 2048;
pub const LONGEST_NAME: usize = 40;
const FIRST: &str = "aerogel space 1";
const NOTE: &str = "whoever has this file can open this room and is its host. keep it to people you trust.";
const BASE32: &str = "abcdefghijklmnopqrstuvwxyz234567";
/// Day 200 000 is in the year 2517.
const LAST_DAY: i64 = 200_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub id: String,
    pub name: String,
    pub host: String,
    pub secret: String,
    pub key: String,
    pub waits: bool,
    pub when: Option<Time>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Time {
    pub day: i64,
    pub minute: i64,
    pub lasts: u64,
    /// never, daily, weekly or monthly.
    pub repeat: String,
    pub until: Option<i64>,
    pub zone: Option<String>,
}

fn of(text: &str, letters: impl Fn(char) -> bool, lengths: std::ops::RangeInclusive<usize>) -> Option<String> {
    (lengths.contains(&text.len()) && text.chars().all(letters)).then(|| text.into())
}

fn time(text: &str) -> Option<Time> {
    let parts: Vec<_> = text.split(' ').collect();
    let &[day, minute, lasts, repeat, until, zone] = &*parts else { return None };
    // No signs, no spaces, nothing a number could hide.
    let number = |text: &str, most: i64| of(text, |c| c.is_ascii_digit(), 1..=6)?.parse().ok().filter(|&n: &i64| n <= most);
    let day = number(day, LAST_DAY)?;
    Some(Time {
        day,
        minute: number(minute, 1439)?,
        lasts: number(lasts, 1440).filter(|&lasts| lasts > 0)? as u64,
        repeat: ["never", "daily", "weekly", "monthly"].contains(&repeat).then(|| repeat.into())?,
        until: if until == "-" { None } else { Some(number(until, LAST_DAY).filter(|&until| until >= day)?) },
        zone: if zone == "-" { None } else { Some(of(zone, |c| c.is_ascii_alphanumeric() || "_+-/".contains(c), 1..=64)?) },
    })
}

/// What a file holds, or nothing if anything about it is off.
pub fn read(text: &str) -> Option<Kept> {
    if text.len() > LARGEST {
        return None;
    }
    let text = text.strip_suffix('\n')?;
    let mut lines = text.split('\n');
    if lines.next()? != FIRST || lines.next()? != NOTE {
        return None;
    }
    let mut field = |word: &str| lines.next()?.strip_prefix(word)?.strip_prefix(' ').map(str::to_string);
    let id = of(&field("id")?, |c| BASE32.contains(c), 12..=12)?;
    let name = field("name")?;
    let host = of(&field("host")?, |c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-:[]".contains(c), 1..=253)?;
    let secret = of(&field("secret")?, |c| BASE32.contains(c), 32..=32)?;
    let key = of(&field("key")?, |c| c.is_ascii_alphanumeric() || "-_".contains(c), 22..=64)?;
    let waits = match &*field("waits")? {
        "yes" => true,
        "no" => false,
        _ => return None,
    };
    let when = match lines.next() {
        Some(line) => Some(time(line.strip_prefix("when ")?)?),
        None => None,
    };
    let named = name == name.trim() && (1..=LONGEST_NAME).contains(&name.chars().count()) && !name.chars().any(|c| c.is_control() || c == char::REPLACEMENT_CHARACTER);
    (named && lines.next().is_none()).then_some(Kept { id, name, host, secret, key, waits, when })
}

impl Kept {
    /// The file. `read` gives back the same, or nothing if a field is not as it has to be.
    pub fn text(&self) -> String {
        let Self { id, name, host, secret, key, .. } = self;
        let waits = if self.waits { "yes" } else { "no" };
        let dash = |text: Option<String>| text.unwrap_or_else(|| "-".into());
        let when = self.when.as_ref().map_or_else(String::new, |Time { day, minute, lasts, repeat, until, zone }| {
            format!("when {day} {minute} {lasts} {repeat} {} {}\n", dash(until.map(|until| until.to_string())), dash(zone.clone()))
        });
        format!("{FIRST}\n{NOTE}\nid {id}\nname {name}\nhost {host}\nsecret {secret}\nkey {key}\nwaits {waits}\n{when}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept() -> Kept {
        Kept {
            id: "abcdefgh2345".into(),
            name: "Ana's \"good\" lessons".into(),
            host: "call.example.com".into(),
            secret: "abcdefghijklmnopqrstuvwxyz234567".into(),
            key: "ABCDEFGHIJKLMNOPQRSTUV".into(),
            waits: true,
            when: Some(Time { day: 20_800, minute: 960, lasts: 30, repeat: "weekly".into(), until: Some(20_900), zone: Some("America/New_York".into()) }),
        }
    }

    #[test]
    fn a_file_is_read_as_it_was_written() {
        let space = kept();
        assert_eq!(read(&space.text()), Some(space.clone()));
        let plain = Kept { waits: false, when: None, ..space };
        assert_eq!(read(&plain.text()), Some(plain));
    }

    #[test]
    fn nothing_off_is_taken() {
        let good = kept().text();
        let off = [
            good.replace("space 1", "space 2"),
            good.replace("id abc", "id ABC"),
            good.replace("name Ana", "name  Ana"),
            good.replace("name Ana", "name \u{7}Ana"),
            good.replace("host call", "host call/r/x#"),
            good.replace("secret abc", "secret ab"),
            good.replace("key ABC", "key A#C"),
            good.replace("waits yes", "waits maybe"),
            good.replace("960", "1440"),
            good.replace("20800", "-1"),
            good.replace("20900", "20799"),
            good.replace("weekly", "yearly"),
            good.replace("America/New_York", "a b"),
            good.replace('\n', "\r\n"),
            good.trim_end().into(),
            format!("{good}more\n"),
            format!("{good}{}", " ".repeat(LARGEST)),
            String::new(),
        ];
        for text in off {
            assert_eq!(read(&text), None, "{text:?}");
        }
        let long = Kept { name: "x".repeat(LONGEST_NAME + 1), ..kept() };
        assert_eq!(read(&long.text()), None);
        let wide = Kept { name: "é".repeat(LONGEST_NAME), ..kept() };
        assert_eq!(read(&wide.text()), Some(wide));
    }
}
