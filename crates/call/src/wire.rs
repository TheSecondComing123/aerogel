//! Short data streams shared with web/src/lib/wire.ts and words.ts.

use futures_util::{Stream, StreamExt};
use std::time::Duration;

pub const LONGEST: usize = 500;
pub const CHAT: &str = "chat";
pub const WORDS: &str = "words";

pub fn max_text(topic: &str) -> usize {
    match topic {
        CHAT => LONGEST,
        WORDS => 3 * LONGEST,
        "sign" => 32,
        "rec" => 96,
        _ => 0,
    }
}

pub fn valid_size(topic: &str, bytes: Option<u64>) -> bool {
    bytes.is_some_and(|bytes| bytes > 0 && bytes <= (3 * max_text(topic)) as u64)
}

pub fn valid_text(topic: &str, text: &str) -> bool {
    text.encode_utf16().count() <= max_text(topic) && !text.trim().is_empty()
}

/// Bound the actual body and its lifetime, even when the header claimed a small message.
pub async fn read_text<S, E>(reader: &mut S, topic: &str) -> Option<String>
where
    S: Stream<Item = Result<String, E>> + Unpin,
{
    let most = max_text(topic);
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut text = String::new();
        let mut left = 3 * most;
        while let Some(part) = reader.next().await {
            let part = part.ok()?;
            left = left.checked_sub(part.len().max(1))?;
            text.push_str(&part);
        }
        valid_text(topic, &text).then_some(text)
    }).await.ok().flatten()
}

/// A few words someone said, written down where they were said.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Phrase {
    pub text: String,
    /// Which of its words may be wrong, counted from 0.
    #[serde(default)]
    pub unsure: Vec<usize>,
    /// Written down too long after it was said to be read along with.
    #[serde(default)]
    pub late: bool,
}

/// Keep valid speech even if optional confidence metadata is malformed.
pub fn phrase(text: &str) -> Option<Phrase> {
    if !valid_text(WORDS, text) {
        return None;
    }
    let said: serde_json::Value = serde_json::from_str(text).ok()?;
    let text = said["text"].as_str()?;
    let words = text.split_whitespace().count();
    if !(1..=80).contains(&words) {
        return None;
    }
    let unsure = said["unsure"].as_array().into_iter().flatten()
        .filter_map(|i| i.as_f64())
        .filter(|i| *i >= 0. && *i < words as f64 && i.fract() == 0.)
        .map(|i| i as usize).collect();
    Some(Phrase { text: text.into(), unsure, late: said["late"].as_bool().unwrap_or(false) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn cases() -> Value {
        serde_json::from_str(include_str!("../../../contracts/call.json")).unwrap()
    }

    #[test]
    fn shared_space_file_contract() {
        let cases: Vec<(String, Option<String>)> = serde_json::from_value(cases()["spaceFile"].clone()).unwrap();
        for (text, want) in cases {
            assert_eq!(rules::space::read(&text).map(|kept| kept.text()), want, "{text:?}");
        }
    }

    #[test]
    fn shared_caption_contract() {
        for case in cases()["captions"].as_array().unwrap() {
            let text = case[0].as_str().unwrap();
            assert_eq!(json!(phrase(text)), case[1], "{text:?}");
        }
        // A full-size phrase in a multibyte language need not fit the chat byte limit.
        let text = json!({"text":"漢".repeat(500)}).to_string();
        assert!(text.len() > 3 * LONGEST);
        assert!(valid_size(WORDS, Some(text.len() as u64)));
        assert_eq!(phrase(&text).unwrap().text, "漢".repeat(500));
        assert!(phrase(&json!({"text":"a ".repeat(81)}).to_string()).is_none());
        assert!(phrase(r#"{"text":"\uD800"}"#).is_none());
    }

    #[tokio::test]
    async fn actual_body_is_bounded() {
        let parts = |parts: Vec<String>| futures_util::stream::iter(parts.into_iter().map(Ok::<_, ()>));
        let mut too_long = parts(vec!["a".repeat(499), "bb".into(), "more".into()]);
        assert!(read_text(&mut too_long, CHAT).await.is_none());
        let mut multibyte = parts(vec!["漢".repeat(255), "漢".repeat(245)]);
        assert_eq!(read_text(&mut multibyte, CHAT).await, Some("漢".repeat(500)));
        let mut giant = parts(vec!["a".repeat(1501), "unread".into()]);
        assert!(read_text(&mut giant, CHAT).await.is_none());
        assert_eq!(giant.next().await, Some(Ok("unread".into())));
    }

    #[test]
    fn shared_text_bounds() {
        for case in cases()["textBounds"].as_array().unwrap() {
            let topic = case[0].as_str().unwrap();
            let body = case[2].as_str().unwrap().repeat(case[1].as_u64().unwrap() as usize);
            let body = if topic == WORDS { json!({"text":body}).to_string() } else { body };
            assert_eq!(valid_text(topic, &body), case[3].as_bool().unwrap(), "{case}");
        }
        for topic in [CHAT, WORDS, "sign", "rec"] {
            let max = 3 * max_text(topic) as u64;
            assert!(valid_size(topic, Some(max)));
            assert!(!valid_size(topic, Some(max + 1)));
            assert!(!valid_size(topic, Some(0)));
            assert!(!valid_size(topic, None));
        }
        assert!(!valid_size("unknown", Some(1)));
    }
}
