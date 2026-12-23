//! Writes down who makes a sound when in a call, and who was large then, to tune the director on
//! real ones. Only on this Mac and only if asked: no names, and nothing that was said. It reads
//! like `calls.txt`, so a call can become a test.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub struct Notes {
    start: Instant,
    /// Tenths of a second since then.
    now: u128,
    /// Everyone's id, by the number they go by.
    known: Vec<String>,
    /// What goes on, and since when.
    open: Vec<(String, u128)>,
    shot: String,
    lines: Vec<String>,
}

fn seconds(tenths: u128) -> f32 {
    tenths as f32 / 10.
}

impl Notes {
    pub fn new(start: Instant) -> Self {
        Self { start, now: 0, known: Vec::new(), open: Vec::new(), shot: String::new(), lines: Vec::new() }
    }

    fn name(&mut self, id: &str) -> String {
        if id.is_empty() {
            return "you".into();
        }
        let at = self.known.iter().position(|known| known == id).unwrap_or_else(|| {
            self.known.push(id.into());
            self.known.len() - 1
        });
        format!("p{}", at + 1)
    }

    /// Takes the same as `Director::tick`, and what came of it.
    pub fn tick(&mut self, at: Instant, here: &[(&str, bool)], sharing: bool, shot: &[String]) {
        self.now = at.saturating_duration_since(self.start).as_millis() / 100;
        let mut on = Vec::new();
        for (id, talks) in here {
            let name = self.name(id);
            if !id.is_empty() {
                on.push(format!("here {name}"));
            }
            if *talks {
                on.push(format!("talks {name}"));
            }
        }
        if sharing {
            on.push("share".into());
        }
        self.go_on(on);
        let shot = match sharing {
            true => "share".into(),
            false => shot.iter().map(|id| self.name(id)).collect::<Vec<_>>().join("+"),
        };
        if shot != self.shot {
            self.lines.push(format!("shot {} {shot}", seconds(self.now)));
            self.shot = shot;
        }
    }

    fn go_on(&mut self, on: Vec<String>) {
        let now = self.now;
        for (what, since) in self.open.extract_if(.., |(what, _)| !on.contains(what)) {
            self.lines.push(format!("{what} {} {}", seconds(since), seconds(now)));
        }
        for what in on {
            if !self.open.iter().any(|(open, _)| *open == what) {
                self.open.push((what, now));
            }
        }
    }

    fn finish(mut self) -> String {
        self.go_on(Vec::new());
        self.lines.push(format!("end {}\n", seconds(self.now)));
        self.lines.join("\n")
    }

    /// Into a file of its own, beside the settings.
    pub fn save(self) {
        let when = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let folder = crate::Theme::path().with_file_name("calls");
        let file = folder.join(format!("{when}.txt"));
        if let Err(e) = std::fs::create_dir_all(folder).and_then(|_| std::fs::write(file, self.finish())) {
            eprintln!("notes: {e}");
        }
    }
}

#[test]
fn says_when_but_not_who() {
    let start = Instant::now();
    let mut notes = Notes::new(start);
    let mut at = |tenths: u32, here: &[(&str, bool)], sharing, shot: &[&str]| {
        let shot: Vec<_> = shot.iter().map(|id| id.to_string()).collect();
        notes.tick(start + crate::director::TICK * tenths, here, sharing, &shot);
    };
    at(0, &[("", false), ("ana", false), ("ben", false)], false, &["ana", "ben"]);
    at(5, &[("", false), ("ana", false), ("ben", true)], false, &["ana", "ben"]);
    at(20, &[("", true), ("ana", false), ("ben", true)], false, &["ben"]);
    at(25, &[("", true), ("ana", false)], false, &["ana"]);
    at(30, &[("", false), ("ana", false)], true, &["ana"]);
    assert_eq!(
        notes.finish(),
        "shot 0 p1+p2\nshot 2 p2\nhere p2 0 2.5\ntalks p2 0.5 2.5\nshot 2.5 p1\ntalks you 2 3\nshot 3 share\nhere p1 0 3\nshare 3 3\nend 3\n"
    );
}
