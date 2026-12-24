//! A raised hand, or a reaction: what someone shows in front of their name. Sent encrypted, like
//! the chat. web/src/lib/sign.ts does the same.

pub const TOPIC: &str = "sign";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum React {
    Yes,
    Heart,
    Laugh,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// When the hand went up, in ms since 1970.
    Up(u64),
    Down,
    /// Has everyone with a hand up say so again.
    Ask,
    React(React),
}

const WORDS: [(&str, Sign); 5] = [
    ("down", Sign::Down),
    ("ask", Sign::Ask),
    ("yes", Sign::React(React::Yes)),
    ("heart", Sign::React(React::Heart)),
    ("laugh", Sign::React(React::Laugh)),
];

pub fn write(sign: Sign) -> String {
    match sign {
        Sign::Up(at) => format!("up {at}"),
        _ => WORDS.iter().find(|(_, known)| *known == sign).unwrap().0.into(),
    }
}

pub fn read(text: &str) -> Option<Sign> {
    if let Some(at) = text.strip_prefix("up ") {
        let time = (1..=15).contains(&at.len()) && at.bytes().all(|digit| digit.is_ascii_digit());
        return time.then(|| Sign::Up(at.parse().unwrap()));
    }
    WORDS.iter().find(|(word, _)| *word == text).map(|(_, sign)| *sign)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same cases as in web/src/lib/lib.test.ts.
    #[test]
    fn over_the_wire() {
        assert_eq!(read("up 1798035005000"), Some(Sign::Up(1798035005000)));
        assert_eq!(read("up 0"), Some(Sign::Up(0)));
        for (_, sign) in WORDS {
            assert_eq!(read(&write(sign)), Some(sign));
        }
        assert_eq!(write(Sign::Up(5)), "up 5");
        for bad in ["", "up", "up ", "up -1", "up 1.5", "up 1234567890123456", " up 1", "up 1 ", "up 1\n", "UP 1", "hand", "yes ", "down\n", "👍"] {
            assert_eq!(read(bad), None, "{bad:?}");
        }
    }
}
