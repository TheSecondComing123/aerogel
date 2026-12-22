//! A link to a call: https://<host>/r/<room>#<key>, or the same with aerogel:// to open it here.
//! The key stays on this side of the #, so the site knows which room but can't decrypt it.
//! web/src/lib/link.ts has the same rules.

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    host: String,
    pub room: String,
    pub key: String,
}

impl Link {
    /// A new call on `host`.
    pub fn fresh(host: &str) -> Self {
        Self {
            host: host.into(),
            // 60 bits: enough that nobody comes across a call by guessing.
            room: random(b"abcdefghijklmnopqrstuvwxyz234567", 12),
            // 132 bits.
            key: random(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", 22),
        }
    }

    /// None if it isn't a call link, or not all of one.
    pub fn read(text: &str) -> Option<Self> {
        let (scheme, rest) = text.trim().split_once("://")?;
        let (host, rest) = rest.split_once("/r/")?;
        let (room, key) = rest.split_once('#')?;
        let of = |text: &str, more: &str| {
            text.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c))
        };
        let whole = matches!(scheme, "aerogel" | "https" | "http")
            && !host.is_empty()
            && of(host, ".-:[]")
            && (8..=64).contains(&room.len())
            && of(room, "")
            && !room.contains(|c: char| c.is_ascii_uppercase())
            && key.len() >= 22
            && of(key, "-_");
        whole.then(|| Self {
            host: host.to_lowercase(),
            room: room.into(),
            key: key.into(),
        })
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

    pub fn host(&self) -> &str {
        &self.host
    }

    /// What to send people.
    pub fn web(&self) -> String {
        format!("{}/r/{}#{}", self.site(), self.room, self.key)
    }
}

/// `alphabet` has to have a power of two letters, or some would come up more than others.
fn random(alphabet: &[u8], length: usize) -> String {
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
            assert_eq!(Link::read(&link.web()), Some(link.clone()));
            let here = link.web().replacen("https", "aerogel", 1).replacen("http", "aerogel", 1);
            assert_eq!(Link::read(&here), Some(link));
        }
        assert_ne!(Link::fresh("a"), Link::fresh("a"));
    }

    #[test]
    fn asks_over_https_unless_it_is_this_mac() {
        let site = |host| Link::fresh(host).site();
        assert_eq!(site("localhost:5173"), "http://localhost:5173");
        assert_eq!(site("localhost.example.com"), "https://localhost.example.com");
        let plain = format!("http://example.com/r/abcdefgh#{KEY}");
        assert_eq!(Link::read(&plain).unwrap().site(), "https://example.com");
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
