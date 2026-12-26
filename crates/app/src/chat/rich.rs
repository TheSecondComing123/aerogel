//! Deliberately small wire-compatible Markdown subset. No HTML or nested markup.
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Mark { Bold, Italic, Code, Link(String) }

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Rich {
    pub text: String,
    pub marks: Vec<(Range<usize>, Mark)>,
}

pub(super) fn web_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else { return false };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    matches!(scheme, "http" | "https") && !authority.is_empty() && !authority.contains('@')
        && !text.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\')
}

pub(super) fn parse(text: &str) -> Rich {
    let mut result = Rich { text: String::new(), marks: Vec::new() };
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 { result.text.push('\n'); }
        let mut rest = line;
        if let Some(item) = rest.strip_prefix("- ").filter(|item| !item.trim().is_empty()) {
            result.text.push_str("• ");
            rest = item;
        }
        while !rest.is_empty() {
            let mut matched = None;
            for (marker, kind) in [("**", Mark::Bold), ("*", Mark::Italic), ("`", Mark::Code)] {
                // An unmatched double marker is never parsed as an empty italic span.
                if marker == "*" && rest.starts_with("**") { continue; }
                // 2*3*4 and 2**3**4 are sums.
                let sum = |c: char| if marker == "*" { c.is_ascii_alphanumeric() } else { c.is_ascii_digit() };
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
                && let Some((url, tail)) = destination.split_once(')')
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unicode_and_literal_markup() {
        let rich = parse("**北** *a* `🙂`\n- hello [docs](https://example.test/a)");
        assert_eq!(rich.text, "北 a 🙂\n• hello docs");
        let spans = rich.marks.iter().map(|(range, mark)| (&rich.text[range.clone()], mark)).collect::<Vec<_>>();
        assert_eq!(spans, vec![("北", &Mark::Bold), ("a", &Mark::Italic), ("🙂", &Mark::Code), ("docs", &Mark::Link("https://example.test/a".into()))]);
        for raw in ["2*3*4", "2**3**4", "a * b * c", "5 *3*2", "**unfinished", "* ", "[a](javascript:alert(1))", "[a](https://u@evil.test)", "[a](https://evil.test/a b)", "[a](file:///etc/passwd)"] {
            assert_eq!(parse(raw).text, raw, "{raw}");
            assert!(parse(raw).marks.is_empty(), "{raw}");
        }
        assert_eq!(parse("**inside `code`**").text, "inside `code`");
    }
}
