//! Deliberately small wire-compatible Markdown subset. No HTML or nested markup.
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Code,
    Link(String),
    /// The bullet a line of a list starts with.
    Item,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Rich {
    pub text: String,
    pub marks: Vec<(Range<usize>, Mark)>,
}

/// Where the bracket around an address closes. Wikipedia's have brackets of their own.
fn closing(text: &str) -> Option<usize> {
    let mut open = 0;
    text.find(|c| {
        open += i32::from(c == '(') - i32::from(c == ')');
        open < 0
    })
}

pub fn web_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) && !authority.is_empty() && !authority.contains('@')
        && !text.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\')
}

pub fn parse(text: &str) -> Rich {
    let mut result = Rich { text: String::new(), marks: Vec::new() };
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 { result.text.push('\n'); }
        let mut rest = line;
        if let Some(item) = rest.strip_prefix("- ").filter(|item| !item.trim().is_empty()) {
            let start = result.text.len();
            result.text.push_str("• ");
            result.marks.push((start..result.text.len(), Mark::Item));
            rest = item;
        }
        while !rest.is_empty() {
            let mut matched = None;
            for (marker, kind) in [("**", Mark::Bold), ("*", Mark::Italic), ("`", Mark::Code)] {
                // An unmatched double marker is never parsed as an empty italic span.
                if marker == "*" && rest.starts_with("**") { continue; }
                // 2*3*4 and 2**3**4 are sums, and a star next to another isn't italic's.
                let sum = |c: char| if marker == "*" { c.is_ascii_alphanumeric() || c == '*' } else { c.is_ascii_digit() };
                if let Some(after) = rest.strip_prefix(marker)
                    && let Some(end) = after.find(marker).filter(|end| *end > 0)
                    && (marker == "`" || {
                        let (inside, behind) = (&after[..end], &after[end + marker.len()..]);
                        inside.trim() == inside && !inside.contains('*')
                            && !line[..line.len() - rest.len()].ends_with(sum) && !behind.starts_with(sum)
                    })
                {
                    matched = Some((&after[..end], kind, &after[end + marker.len()..]));
                    break;
                }
            }
            if matched.is_none()
                && let Some(after) = rest.strip_prefix('[')
                && let Some((label, destination)) = after.split_once("](")
                && let Some(end) = closing(destination)
                && let (url, tail) = (&destination[..end], &destination[end + 1..])
                && !label.trim().is_empty() && !label.contains(['[', ']']) && web_url(url)
            {
                matched = Some((label, Mark::Link(url.to_owned()), tail));
            }
            match matched {
                Some((label, kind, tail)) => {
                    let start = result.text.len();
                    result.text.push_str(label);
                    result.marks.push((start..result.text.len(), kind));
                    rest = tail;
                }
                None => {
                    let len = if rest.starts_with("**") { 2 } else { rest.chars().next().unwrap().len_utf8() };
                    result.text.push_str(&rest[..len]);
                    rest = &rest[len..];
                }
            }
        }
    }
    result
}

impl Rich {
    /// Each piece as its kind, its length and itself. A link's address comes right after it.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn pack(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut put = |kind: u8, text: &str| {
            if !text.is_empty() {
                out.push(kind);
                out.extend((text.len() as u32).to_le_bytes());
                out.extend(text.as_bytes());
            }
        };
        let mut at = 0;
        for (range, mark) in &self.marks {
            put(b't', &self.text[at..range.start]);
            let kind = match mark {
                Mark::Bold => b'b',
                Mark::Italic => b'i',
                Mark::Code => b'c',
                Mark::Link(_) => b'l',
                Mark::Item => b'-',
            };
            put(kind, &self.text[range.clone()]);
            if let Mark::Link(url) = mark {
                put(b'u', url);
            }
            at = range.end;
        }
        put(b't', &self.text[at..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unicode_and_literal_markup() {
        let rich = parse("**北** *a* `🙂`\n- hello [docs](https://example.test/a)");
        assert_eq!(rich.text, "北 a 🙂\n• hello docs");
        let spans = rich.marks.iter().map(|(range, mark)| (&rich.text[range.clone()], mark)).collect::<Vec<_>>();
        assert_eq!(spans, vec![("北", &Mark::Bold), ("a", &Mark::Italic), ("🙂", &Mark::Code), ("• ", &Mark::Item), ("docs", &Mark::Link("https://example.test/a".into()))]);
        for raw in ["2*3*4", "2**3**4", "a * b * c", "5 *3*2", "*hi**", "a***hi*", "**unfinished", "* ", "[a](javascript:alert(1))", "[a](https://u@evil.test)", "[a](https://evil.test/a b)", "[a](file:///etc/passwd)"] {
            assert_eq!(parse(raw).text, raw, "{raw}");
            assert!(parse(raw).marks.is_empty(), "{raw}");
        }
        assert_eq!(parse("**inside `code`**").text, "inside `code`");
        assert_eq!(parse("[A](HTTPS://a.test)").text, "A");
        assert_eq!(parse("[[a](https://a.test)").text, "[a");
        let wiki = parse("([a](https://a.test/b_(c)) d)");
        assert_eq!((wiki.text.as_str(), &wiki.marks[0].1), ("(a d)", &Mark::Link("https://a.test/b_(c)".into())));
        assert_eq!(parse("a **b**").pack(), b"t\x02\0\0\0a b\x01\0\0\0b");
    }
}
