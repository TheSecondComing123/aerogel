//! A link to a call: https://<host>/r/<room>#<key>, or the same with aerogel:// to open it here.
//! The key stays on this side of the #, so the site knows which room but can't decrypt it.
//! web/src/lib/link.ts has the same rules.

use std::io::{self, Write};
use std::path::Path;
use std::os::unix::fs::OpenOptionsExt;

use sha2::Digest;

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    host: String,
    pub room: String,
    pub key: String,
    /// What shows the server that we started this call. Never in the link itself.
    pub secret: Option<String>,
}

impl Link {
    /// A new call on `host`.
    pub fn fresh(host: &str) -> Self {
        // 160 bits.
        let secret = random(b"abcdefghijklmnopqrstuvwxyz234567", 32);
        Self {
            host: host.into(),
            room: room_of(&secret),
            // 132 bits.
            key: random(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", 22),
            secret: Some(secret),
        }
    }

    /// Our own call on `host`: the same one every time, until we want another.
    pub fn mine(host: &str) -> io::Result<Self> {
        Self::mine_at(&mine_file(), host)
    }

    fn mine_at(path: &Path, host: &str) -> io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(kept) => {
                if let Some(link) = Self::mine_in(&kept, host) {
                    return Ok(link);
                }
                // A good link on another server is no use here.
                let its = kept.split(' ').next().unwrap_or_default();
                if its == host || Self::mine_in(&kept, its).is_none() {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid saved personal link"));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let link = Self::fresh(host);
        write_private(path, &link.lines())?;
        Ok(link)
    }

    pub fn current_mine(host: &str) -> Option<Self> {
        Self::mine_in(&std::fs::read_to_string(mine_file()).ok()?, host)
    }

    /// The one these make, as kept.
    pub fn of(host: &str, secret: &str, key: &str) -> Self {
        Self { host: host.into(), room: room_of(secret), key: key.into(), secret: Some(secret.into()) }
    }

    /// The same, where people wait until the host lets them in: the site tells by the room's name.
    pub fn held(self) -> Self {
        Self { room: format!("w{}", self.room), ..self }
    }

    fn mine_in(kept: &str, host: &str) -> Option<Self> {
        let (line, key) = kept.split_once('\n')?;
        let (its, secret) = line.split_once(' ')?;
        let link = Self::of(host, secret, key);
        // Half a file is no link.
        (its == host && Self::read(&link.web()).is_some_and(|read| read.key == link.key)).then_some(link)
    }

    /// Makes our own call another one. Whoever has the old link no longer finds us there.
    pub fn renew(host: &str) -> io::Result<Self> {
        let link = Self::fresh(host);
        write_private(&mine_file(), &link.lines())?;
        Ok(link)
    }

    fn lines(&self) -> String {
        format!("{} {}\n{}", self.host, self.secret.as_deref().unwrap_or_default(), self.key)
    }

    /// The call link in `text`, whatever is around it. None if there isn't one, or not all of it.
    pub fn read(text: &str) -> Option<Self> {
        text.split_whitespace().find_map(Self::read_word)
    }

    fn read_word(word: &str) -> Option<Self> {
        let (before, rest) = word.split_once("://")?;
        let scheme = before.rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_').next()?.to_ascii_lowercase();
        let (host, rest) = rest.split_once("/r/")?;
        let (room, key) = rest.split_once('#')?;
        // The end of a sentence, or of brackets.
        let key = key.trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && !"-_".contains(c));
        let of = |text: &str, more: &str| {
            text.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c))
        };
        let whole = matches!(&*scheme, "aerogel" | "https" | "http")
            && !host.is_empty()
            && of(host, ".-:[]")
            && (8..=64).contains(&room.len())
            && of(room, "")
            && !room.contains(|c: char| c.is_ascii_uppercase())
            && key.len() >= 22
            && of(key, "-_");
        let host = host.to_lowercase();
        // Our own link may have been kept before the keys were, but its own file has one.
        let own = std::fs::read_to_string(mine_file()).unwrap_or_default().replacen('\n', " ", 1);
        whole.then(|| Self {
            secret: kept().lines().chain([&*own]).find_map(|line| ours(line, &host, room, key)),
            host,
            room: room.into(),
            key: key.into(),
        })
    }

    /// Keeps what makes us its host, or quitting would leave a call locked for good.
    pub fn remember(&self) {
        let Some(secret) = &self.secret else { return };
        let call = format!("{} {secret}", self.host);
        let line = format!("{call} {}", self.key);
        let kept = match std::fs::read_to_string(file()) {
            Ok(kept) => kept,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                eprintln!("{}: {e}", file().display());
                return;
            }
        };
        // Also without the key, as it was kept before.
        let others = kept.lines().filter(|other| other.split(' ').take(2).ne(call.split(' '))).take(CALLS - 1);
        let text = [&*line].into_iter().chain(others).collect::<Vec<_>>().join("\n");
        keep(&file(), &text);
    }

    /// Where to ask to be let in. Only a server on this Mac may do without https.
    pub fn site(&self) -> String {
        let name = self.host.rsplit_once(':').map_or(&*self.host, |(name, _)| name);
        let scheme = match name {
            "localhost" | "127.0.0.1" | "[::1]" => "http",
            _ => "https",
        };
        format!("{scheme}://{}", self.host)
    }

    /// The same call, whoever started it.
    pub fn same(&self, other: &Self) -> bool {
        (&self.host, &self.room, &self.key) == (&other.host, &other.room, &other.key)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// What to send people.
    pub fn web(&self) -> String {
        format!("{}/r/{}#{}", self.site(), self.room, self.key)
    }
}

/// How many calls we started are kept.
const CALLS: usize = 20;

fn file() -> std::path::PathBuf {
    crate::Theme::path().with_file_name("hosted")
}

fn mine_file() -> std::path::PathBuf {
    crate::Theme::path().with_file_name("mine")
}

/// Only for us to read.
pub fn keep(file: &std::path::Path, text: &str) {
    if let Err(e) = write_private(file, text) {
        eprintln!("{}: {e}", file.display());
    }
}

/// Keep the previous file intact if writing or syncing the new one fails.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent directory"))?;
    std::fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".aerogel-{}.tmp", random(b"abcdefghijklmnopqrstuvwxyz234567", 20)));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
    let result = file.write_all(text.as_bytes()).and_then(|_| file.sync_all()).and_then(|_| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// The calls we started, newest first: the host, the secret and the key of each.
fn kept() -> String {
    std::fs::read_to_string(file()).unwrap_or_default()
}

/// The secret in `line`, if it's for this call. Never for the same room on another host, which
/// would learn it, or with another key: a server knows our rooms, and could send a link with a
/// key of its own to hear us with.
fn ours(line: &str, host: &str, room: &str, key: &str) -> Option<String> {
    let mut parts = line.split(' ');
    let (its, secret, kept) = (parts.next()?, parts.next()?, parts.next()?);
    (its == host && kept == key && room_of(secret) == room.strip_prefix('w').unwrap_or(room)).then(|| secret.into())
}

/// The room is named after the secret, so the server knows who started a call without keeping a
/// list. 80 bits: nobody comes across a call, or finds another secret for one, by guessing.
fn room_of(secret: &str) -> String {
    let hash = sha2::Sha256::digest(secret);
    hash[..10].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `alphabet` has to have a power of two letters, or some would come up more than others.
pub fn random(alphabet: &[u8], length: usize) -> String {
    assert!(alphabet.len().is_power_of_two());
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).expect("macOS always has random numbers");
    bytes.iter().map(|b| alphabet[*b as usize % alphabet.len()] as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "abcdefghijklmnopqrst-_";

    #[test]
    fn reads_what_it_writes() {
        for host in ["localhost:5173", "[::1]:80", "call.example.com"] {
            let link = Link::fresh(host);
            assert!(!link.web().contains(link.secret.as_ref().unwrap()));
            let sent = Link { secret: None, ..link.clone() };
            assert!(sent.same(&link));
            assert_eq!(Link::read(&link.web()), Some(sent.clone()));
            let here = link.web().replacen("https", "aerogel", 1).replacen("http", "aerogel", 1);
            assert_eq!(Link::read(&here), Some(sent));
        }
        assert_ne!(Link::fresh("a"), Link::fresh("a"));
    }

    #[test]
    fn private_write_and_personal_link_preserve_existing_data() {
        let dir = std::env::temp_dir().join(format!("aerogel-link-test-{}", random(b"abcdefghijklmnopqrstuvwxyz234567", 20)));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("mine");
        let link = Link::mine_at(&path, "call.example.com").unwrap();
        assert_eq!(Link::mine_at(&path, "call.example.com").unwrap(), link);
        let other = Link::mine_at(&path, "another.example.com").unwrap();
        assert!(other.host == "another.example.com" && other.key != link.key);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), other.lines());
        write_private(&path, "invalid").unwrap();
        assert!(Link::mine_at(&path, "call.example.com").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "invalid");
        // A failed rename must not leave the temporary secret behind.
        let blocked = dir.join("directory");
        std::fs::create_dir(&blocked).unwrap();
        assert!(write_private(&blocked, "secret").is_err());
        assert!(blocked.is_dir());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn our_own_link_survives_the_file() {
        let link = Link::fresh("call.example.com");
        assert_eq!(Link::mine_in(&link.lines(), "call.example.com"), Some(link.clone()));
        assert_eq!(Link::mine_in(&link.lines(), "other.example.com"), None);
        for bad in ["", "call.example.com secret", "call.example.com secret\nshort", &format!("call.example.com secret\n{KEY}\nmore"), "\n\n"] {
            assert_eq!(Link::mine_in(bad, "call.example.com"), None, "{bad}");
        }
    }

    #[test]
    fn only_the_same_host_gets_the_secret() {
        let line = "call.example.com secret key";
        assert_eq!(ours(line, "call.example.com", "2bb80d537b1da3e38bd3", "key"), Some("secret".into()));
        assert_eq!(ours(line, "call.example.com", "w2bb80d537b1da3e38bd3", "key"), Some("secret".into()));
        assert_eq!(ours(line, "evil.example.com", "2bb80d537b1da3e38bd3", "key"), None);
        assert_eq!(ours(line, "call.example.com", "aaaaaaaaaaaaaaaaaaaa", "key"), None);
        assert_eq!(ours("", "", "", ""), None);
    }

    #[test]
    fn another_key_does_not_make_us_its_host() {
        let line = "call.example.com secret key";
        assert_eq!(ours(line, "call.example.com", "2bb80d537b1da3e38bd3", "theirs"), None);
        // Kept without a key, there is nothing to tell by.
        assert_eq!(ours("call.example.com secret", "call.example.com", "2bb80d537b1da3e38bd3", "key"), None);
    }

    /// web/src/lib/server.test.ts checks the same pair.
    #[test]
    fn names_the_room_as_the_site_does() {
        assert_eq!(room_of("secret"), "2bb80d537b1da3e38bd3");
    }

    #[test]
    fn asks_over_https_unless_it_is_this_mac() {
        let site = |host| Link::fresh(host).site();
        assert_eq!(site("localhost:5173"), "http://localhost:5173");
        assert_eq!(site("localhost.example.com"), "https://localhost.example.com");
        let plain = format!("http://example.com/r/abcdefgh#{KEY}");
        assert_eq!(Link::read(&plain).unwrap().site(), "https://example.com");
    }

    /// web/src/lib/server.test.ts has the same cases.
    #[test]
    fn finds_the_call_in_what_someone_pasted() {
        let link = format!("https://call.example.com/r/abcdefgh12#{KEY}");
        let shout = link.replacen("https", "HTTPS", 1);
        for text in [format!("join me: {link} ok?"), format!("aerogel\n{link}\nat 5"), format!("加入{link}"), format!("<{link}>"), format!("({link})."), format!("{link}。"), shout] {
            assert_eq!(Link::read(&text).map(|found| found.web()).as_ref(), Some(&link), "{text}");
        }
        assert_eq!(Link::read(&format!("x{link}")), None);
    }

    #[test]
    fn refuses_anything_else() {
        for bad in [
            "",
            "hello",
            "https://example.com/r/abcdefgh",
            "https://example.com/r/abcdefgh#short",
            &format!("https://example.com/r/abc#{KEY}"),
            &format!("https://example.com/r/ABCDEFGH#{KEY}"),
            &format!("https://example.com/r/abcdefgh/x#{KEY}"),
            &format!("https://me@example.com/r/abcdefgh#{KEY}"),
            &format!("https://example.com/evil/r/abcdefgh#{KEY}"),
            &format!("https:///r/abcdefgh#{KEY}"),
            &format!("file://example.com/r/abcdefgh#{KEY}"),
            &format!("https://example.com/r/abcdefgh#{KEY}&x=1"),
        ] {
            assert_eq!(Link::read(bad), None, "{bad}");
        }
    }
}
