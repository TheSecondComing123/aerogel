//! Who said yes to being recorded. Only the host's Mac records, and only while everyone in the call
//! has said yes to it. web/src/lib/rec.ts does the same, but for the recording.

pub const TOPIC: &str = "rec";

/// What is kept besides the picture and the sound.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Keep {
    pub chat: bool,
    pub words: bool,
    pub drawings: bool,
}

/// `n` names a recording: when it was asked for, in ms since 1970.
#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    Ask { n: u64, keep: Keep },
    /// With who says so, as nothing else in it is sealed with it.
    Answer { n: u64, yes: bool, id: String },
    /// `turn` counts these, as they may arrive in another order. `ms` is how much there is so far.
    At { n: u64, turn: u64, on: bool, ms: u64 },
    Off { n: u64 },
}

pub fn write(word: &Word) -> String {
    match word {
        Word::Ask { n, keep } => {
            let kept: String = [('c', keep.chat), ('w', keep.words), ('d', keep.drawings)].iter().filter(|kept| kept.1).map(|kept| kept.0).collect();
            format!("ask {n} {}", if kept.is_empty() { "-" } else { &kept })
        }
        Word::Answer { n, yes, id } => format!("{} {n} {id}", if *yes { "yes" } else { "no" }),
        Word::At { n, turn, on, ms } => format!("{} {n} {turn} {ms}", if *on { "on" } else { "paused" }),
        Word::Off { n } => format!("off {n}"),
    }
}

pub fn read(text: &str) -> Option<Word> {
    let number = |text: &str| ((1..=15).contains(&text.len()) && text.bytes().all(|digit| digit.is_ascii_digit())).then(|| text.parse().unwrap());
    let parts: Vec<_> = text.split(' ').collect();
    let n = number(parts.get(1)?)?;
    Some(match (parts[0], &parts[2..]) {
        ("ask", [kept]) => {
            let keep = Keep { chat: kept.contains('c'), words: kept.contains('w'), drawings: kept.contains('d') };
            // Nothing we don't know, which nobody could agree to.
            return Some(Word::Ask { n, keep }).filter(|word| write(word) == format!("ask {n} {kept}"));
        }
        (yes @ ("yes" | "no"), [id]) if (1..=64).contains(&id.len()) && id.bytes().all(|x| x.is_ascii_graphic()) => {
            Word::Answer { n, yes: yes == "yes", id: id.to_string() }
        }
        (on @ ("on" | "paused"), [turn, ms]) => Word::At { n, turn: number(turn)?, on: on == "on", ms: number(ms)? },
        ("off", []) => Word::Off { n },
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Asking,
    On,
    Paused,
}

/// A recording, as everyone sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    /// Whose Mac it is on.
    pub by: String,
    pub n: u64,
    pub keep: Keep,
    pub at: At,
    /// How much there was when it last changed.
    pub ms: u64,
    pub yes: Vec<String>,
    /// How often it went on or paused.
    pub turn: u64,
}

#[derive(Default)]
pub struct Consent {
    us: String,
    pub rec: Option<Rec>,
    /// What we said, to say it again without being asked again.
    said: Option<(String, u64, Keep, bool)>,
}

impl Consent {
    pub fn new(us: String) -> Self {
        Self { us, ..Self::default() }
    }

    fn ours(&mut self) -> Option<&mut Rec> {
        self.rec.as_mut().filter(|rec| rec.by == self.us)
    }

    /// Whether there is one of ours, or we ask for it.
    pub fn recording(&self) -> bool {
        self.rec.as_ref().is_some_and(|rec| rec.by == self.us)
    }

    /// Asks everyone. None if someone else already does.
    pub fn ask(&mut self, n: u64, keep: Keep) -> Option<Word> {
        if self.rec.is_some() {
            return None;
        }
        self.rec = Some(Rec { by: self.us.clone(), n, keep, at: At::Asking, ms: 0, yes: vec![self.us.clone()], turn: 0 });
        Some(Word::Ask { n, keep })
    }

    /// Everything someone who wasn't there to hear it has to know. There are `ms` of it now.
    pub fn again(&mut self, ms: u64) -> Vec<Word> {
        let Some(rec) = self.ours() else { return vec![] };
        let ask = Word::Ask { n: rec.n, keep: rec.keep };
        let at = Word::At { n: rec.n, turn: rec.turn, on: rec.at == At::On, ms };
        if rec.at == At::Asking { vec![ask] } else { vec![ask, at] }
    }

    /// Whether everything seen and heard now may be kept: we asked, and everyone `here` said yes.
    pub fn open(&self, here: impl IntoIterator<Item = String>) -> bool {
        self.rec.as_ref().is_some_and(|rec| rec.by == self.us && here.into_iter().all(|id| rec.yes.contains(&id)))
    }

    /// Ours goes on or pauses. None if that is nothing new.
    pub fn turn(&mut self, on: bool, ms: u64) -> Option<Word> {
        let rec = self.ours()?;
        let at = match (rec.at, on) {
            (At::Asking | At::Paused, true) => At::On,
            (At::On, false) => At::Paused,
            _ => return None,
        };
        (rec.at, rec.ms, rec.turn) = (at, ms, rec.turn + 1);
        Some(Word::At { n: rec.n, turn: rec.turn, on, ms })
    }

    /// Ends ours.
    pub fn stop(&mut self) -> Option<Word> {
        let n = self.ours()?.n;
        self.rec = None;
        Some(Word::Off { n })
    }

    /// Says yes or no, also after having said the other.
    pub fn answer(&mut self, yes: bool) -> Option<Word> {
        let rec = self.rec.as_mut().filter(|rec| rec.by != self.us)?;
        self.said = Some((rec.by.clone(), rec.n, rec.keep, yes));
        if !yes {
            rec.yes.retain(|id| *id != self.us);
        } else if !rec.yes.contains(&self.us) {
            rec.yes.push(self.us.clone());
        }
        Some(Word::Answer { n: rec.n, yes, id: self.us.clone() })
    }

    /// Takes in what `from` sent, who may be the host. Returns what to send back.
    pub fn hear(&mut self, from: &str, host: bool, word: Word) -> Option<Word> {
        match word {
            Word::Ask { n, keep } => {
                match &self.rec {
                    // One at a time, unless the same Mac starts over.
                    Some(rec) if rec.by != from || n < rec.n || (rec.n == n && rec.keep != keep) => return None,
                    Some(rec) if rec.n == n => {}
                    _ if !host || from == self.us => return None,
                    _ => self.rec = Some(Rec { by: from.into(), n, keep, at: At::Asking, ms: 0, yes: vec![from.into()], turn: 0 }),
                }
                let (_, _, _, yes) = self.said.as_ref().filter(|(by, at, extras, _)| by == from && *at == n && *extras == keep)?;
                return self.answer(*yes);
            }
            Word::Answer { n, yes, id } => {
                let ours = self.ours().is_some();
                let rec = self.rec.as_mut().filter(|rec| rec.n == n && id == from && rec.by != from)?;
                if !yes {
                    rec.yes.retain(|known| *known != id);
                    if ours {
                        return self.stop();
                    }
                } else if !rec.yes.contains(&id) {
                    rec.yes.push(id);
                }
            }
            Word::At { n, turn, on, ms } => {
                let rec = self.rec.as_mut().filter(|rec| rec.n == n && rec.by == from && turn > rec.turn)?;
                (rec.at, rec.ms, rec.turn) = (if on { At::On } else { At::Paused }, ms, turn);
            }
            Word::Off { n } => {
                self.said.take_if(|(by, at, _, _)| *at == n && by == from);
                self.rec.take_if(|rec| rec.n == n && rec.by == from);
            }
        }
        None
    }

    /// We may have missed what was said while we were away.
    pub fn away(&mut self) {
        let us = self.us.clone();
        match self.ours() {
            Some(rec) => rec.yes = vec![us],
            // It is told again soon, if there still is one.
            None => self.rec = None,
        }
    }

    /// Someone who comes back says so again.
    pub fn left(&mut self, id: &str) {
        self.rec.take_if(|rec| rec.by == id);
        if let Some(rec) = &mut self.rec {
            rec.yes.retain(|known| known != id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cases(of: &str) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(include_str!("../../../contracts/call.json")).unwrap()[of].clone()
    }

    #[test]
    fn over_the_wire() {
        let cases: Vec<(String, Option<String>)> = serde_json::from_value(cases("rec")).unwrap();
        for (text, want) in cases {
            assert_eq!(read(&text).map(|word| write(&word)), want, "{text:?}");
        }
    }

    /// The same steps as in rec.ts: who says what to Ben, what he sends back, and what he sees.
    #[test]
    fn as_someone_who_is_asked() {
        for case in cases("recAsked").as_array().unwrap() {
            let mut ben = Consent::new("ben".into());
            for step in case.as_array().unwrap() {
                let said = |i: usize| step[i].as_str();
                let sent = match said(0).unwrap() {
                    "ben" => ben.answer(said(1).unwrap() == "yes"),
                    "away" => {
                        ben.away();
                        None
                    }
                    "left" => {
                        ben.left(said(1).unwrap());
                        None
                    }
                    from => ben.hear(from, from == "maya", read(said(1).unwrap()).unwrap()),
                };
                assert_eq!(sent.map(|word| write(&word)).as_deref(), said(2), "{step}");
                let sees = ben.rec.as_ref().map(|rec| format!("{:?} {} {}", rec.at, rec.ms, rec.yes.join(",")));
                assert_eq!(sees.as_deref(), said(3), "{step}");
            }
        }
    }

    #[test]
    fn a_yes_is_for_one_recorder() {
        let mut ben = Consent::new("ben".into());
        let ask = Word::Ask { n: 5, keep: Keep::default() };
        ben.hear("maya", true, ask.clone());
        ben.answer(true).unwrap();
        ben.away();
        assert_eq!(ben.hear("theo", true, ask), None);
        assert_eq!(ben.rec.unwrap().yes, ["theo"]);
    }

    #[test]
    fn nothing_is_kept_without_every_yes() {
        let mut maya = Consent::new("maya".into());
        let open = |maya: &Consent, here: &[&str]| maya.open(here.iter().map(|id| id.to_string()));
        assert!(!open(&maya, &[]), "nobody asked");
        maya.ask(5, Keep::default()).unwrap();
        let answer = |maya: &mut Consent, from: &str, n, yes, id: &str| maya.hear(from, false, Word::Answer { n, yes, id: id.into() });
        assert!(!open(&maya, &["ben", "theo"]));
        answer(&mut maya, "ben", 5, true, "ben");
        answer(&mut maya, "ben", 5, true, "theo");
        answer(&mut maya, "theo", 4, true, "theo");
        assert!(!open(&maya, &["ben", "theo"]), "not for someone else, nor to another one");
        answer(&mut maya, "theo", 5, true, "theo");
        assert!(open(&maya, &["ben", "theo"]));
        assert_eq!(maya.turn(true, 0), Some(Word::At { n: 5, turn: 1, on: true, ms: 0 }));
        assert_eq!(maya.turn(true, 9), None, "said once");

        assert!(!open(&maya, &["ben", "theo", "priya"]), "someone came");
        assert_eq!(maya.turn(false, 700), Some(Word::At { n: 5, turn: 2, on: false, ms: 700 }));
        assert_eq!(maya.again(7).len(), 2);
        maya.left("theo");
        assert!(open(&maya, &["ben"]) && !open(&maya, &["ben", "theo"]), "back, he says it again");

        maya.away();
        assert!(!open(&maya, &["ben"]), "he may have said no meanwhile");
        answer(&mut maya, "ben", 5, true, "ben");
        assert!(open(&maya, &["ben"]));
        assert_eq!(answer(&mut maya, "ben", 5, false, "ben"), Some(Word::Off { n: 5 }), "one no ends it");
        answer(&mut maya, "ben", 5, true, "ben");
        assert!(!open(&maya, &["ben"]) && !open(&maya, &[]), "for good");
    }
}
