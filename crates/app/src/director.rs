//! Picks who is in the large picture of a call that isn't shown as a grid: one, two or three
//! people, and never us. It only knows who makes a sound and when.
use std::time::{Duration, Instant};

/// Look this often.
pub const TICK: Duration = Duration::from_millis(100);

/// Milliseconds.
type Time = i64;
const LONG_AGO: Time = -1_000_000_000;

/// How long someone talks before they get the floor. The second is for people talked over twice within `TWICE`.
const FLOOR: Time = 1200;
const SOONER: Time = 600;
const TWICE: Time = 20_000;
/// A pause this short is still the same person talking.
const PAUSE: Time = 400;
/// How long people talk at once before they are shown together.
const TOGETHER: Time = 2000;
/// Whoever got the picture keeps it this long.
const KEEP: Time = 4000;
/// The least there is between two changes.
const APART: Time = 1500;
/// Getting the floor back this soon is an answer, so both are shown.
const ANSWER: Time = 12_000;
/// One of two leaves the picture after being quiet this long.
const QUIET: Time = 6000;
/// Nobody has talked for this long: back to up to three people.
const SILENCE: Time = 6000;
/// How long someone who was talked over stays up.
const RAISED: Time = 5000;

struct Person {
    id: String,
    /// When they last made a sound, and when they began this time.
    last: Time,
    began: Time,
    /// Nobody else was talking when they began.
    clear: bool,
    /// They got the floor since they began.
    taken: bool,
    /// They are talking, or in a pause.
    open: bool,
    /// When they last got the floor, and lost it.
    took: Time,
    lost: Time,
    /// When they were talked over.
    cuts: Vec<Time>,
    /// When they came into the picture.
    entered: Time,
    raised: Time,
}

impl Person {
    fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            last: LONG_AGO,
            began: LONG_AGO,
            clear: false,
            taken: false,
            open: false,
            took: LONG_AGO,
            lost: LONG_AGO,
            cuts: Vec::new(),
            entered: LONG_AGO,
            raised: LONG_AGO,
        }
    }
}

pub struct Director {
    start: Instant,
    now: Time,
    /// We are the first, and have no id.
    people: Vec<Person>,
    shot: Vec<String>,
    since: Time,
    /// Nobody has the picture for themselves, and since when.
    resting: bool,
    rested: Time,
    floor: Option<String>,
    /// How long more than two have talked at once, and how long these two have.
    crowd: Time,
    both: Time,
    pair: Vec<String>,
    sharing: bool,
}

impl Director {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            now: 0,
            people: vec![Person::new("")],
            shot: Vec::new(),
            since: LONG_AGO,
            resting: true,
            rested: LONG_AGO,
            floor: None,
            crowd: 0,
            both: 0,
            pair: Vec::new(),
            sharing: false,
        }
    }

    /// Who is in the picture, the first in the largest part.
    pub fn shot(&self) -> &[String] {
        &self.shot
    }

    /// How long the picture has been as it is.
    pub fn unchanged(&self) -> Duration {
        Duration::from_millis((self.now - self.since).max(0) as u64)
    }

    /// They tried to talk and someone went over them.
    pub fn raised(&self, id: &str) -> bool {
        self.people.iter().any(|person| person.id == id && self.now < person.raised)
    }

    /// Takes who is here and whether they are talking. We go first, with no id. Returns whether
    /// anything looks different now.
    pub fn tick(&mut self, at: Instant, here: &[(&str, bool)], sharing: bool) -> bool {
        let now = at.saturating_duration_since(self.start).as_millis() as Time;
        let passed = now - std::mem::replace(&mut self.now, now);
        let raised = |people: &[Person], now| people.iter().filter(|person| now < person.raised).count();
        let before = (self.shot.clone(), raised(&self.people, now - passed));
        self.listen(here, passed);
        self.direct(sharing);
        before != (self.shot.clone(), raised(&self.people, now))
    }

    /// Nobody but `id` has made a sound for longer than a pause.
    fn alone(&self, id: &str) -> bool {
        self.people.iter().all(|other| other.id == id || self.now - other.last > PAUSE)
    }

    /// Works out who has the floor.
    fn listen(&mut self, here: &[(&str, bool)], passed: Time) {
        let now = self.now;
        self.people.retain(|person| here.iter().any(|(id, _)| *id == person.id));
        for (i, (id, _)) in here.iter().enumerate() {
            match self.people.iter().position(|person| person.id == *id) {
                Some(at) => self.people.swap(at, i),
                None => self.people.insert(i, Person::new(id)),
            }
        }
        let clear: Vec<_> = self.people.iter().map(|person| self.alone(&person.id)).collect();
        let talking = here.iter().filter(|(_, talks)| *talks).count();
        for ((person, clear), (_, talks)) in self.people.iter_mut().zip(clear).zip(here) {
            if *talks {
                if now - person.last > PAUSE {
                    (person.began, person.clear, person.taken, person.open) = (now, clear, false, true);
                }
                person.last = now;
            } else if person.open && now - person.last > PAUSE {
                person.open = false;
                // They began in a silence, someone began over them, and they gave up.
                if person.clear && !person.taken && talking > 0 {
                    person.cuts.retain(|cut| now - cut <= TWICE);
                    person.cuts.push(now);
                    person.raised = now + RAISED;
                }
            }
        }
        for i in 0..self.people.len() {
            let person = &self.people[i];
            let enough = if person.cuts.len() > 1 { SOONER } else { FLOOR };
            if !here[i].1 || person.taken || now - person.began < enough || !self.alone(&person.id) {
                continue;
            }
            let id = person.id.clone();
            if let Some(floor) = self.floor.replace(id.clone()).filter(|floor| *floor != id) {
                self.people.iter_mut().filter(|other| other.id == floor).for_each(|other| other.lost = now);
            }
            let person = &mut self.people[i];
            (person.taken, person.took, person.raised) = (true, now, LONG_AGO);
            person.cuts.clear();
        }
        self.floor.take_if(|floor| !self.people.iter().any(|person| person.id == *floor));
        let voices = self.voices();
        self.crowd = if voices.len() > 2 { self.crowd + passed } else { 0 };
        self.both = if voices.len() == 2 && voices == self.pair { self.both + passed } else { 0 };
        self.pair = voices;
    }

    /// Which of the others are talking, or in a pause.
    fn voices(&self) -> Vec<String> {
        self.people[1..].iter().filter(|person| self.now - person.last <= PAUSE).map(|person| person.id.clone()).collect()
    }

    fn person(&self, id: &str) -> Option<&Person> {
        self.people.iter().find(|person| person.id == id)
    }

    /// Changes the picture, if it is time.
    fn direct(&mut self, sharing: bool) {
        let now = self.now;
        let left: Vec<_> = self.shot.iter().filter(|id| self.person(id).is_some()).cloned().collect();
        self.show(left, self.resting);
        // Two others are always both there.
        if self.shot.is_empty() || self.people.len() <= 3 {
            return self.rest();
        }
        if std::mem::replace(&mut self.sharing, sharing) && !sharing {
            self.rest();
            self.rested = now;
        }
        let may = now - self.since >= APART;
        // The large picture is the shared screen's.
        if sharing || !may {
            return;
        }
        let silent = self.people.iter().all(|person| now - person.last >= SILENCE);
        let kept = self.shot.iter().any(|id| self.person(id).is_some_and(|person| now - person.entered < KEEP));
        let floor = self.floor.as_ref().and_then(|floor| self.person(floor));
        if silent || self.crowd >= TOGETHER {
            return self.rest();
        }
        if self.resting {
            match floor.filter(|floor| !floor.id.is_empty() && floor.took > self.rested) {
                Some(floor) => self.show(vec![floor.id.clone()], false),
                None => self.rest(),
            }
            return;
        }
        // We talk, so we see who to.
        if floor.is_some_and(|floor| floor.id.is_empty()) {
            return self.rest();
        }
        if self.both >= TOGETHER {
            let mut both = self.voices();
            both.sort_by_key(|id| !self.shot.contains(id));
            match both.iter().filter(|id| self.shot.contains(id)).count() {
                1 if self.shot.len() == 1 => return self.show(both, false),
                0 if !kept => return self.show(both, false),
                _ => {}
            }
        }
        if let Some(floor) = floor.filter(|floor| !self.shot.contains(&floor.id)) {
            let next = floor.id.clone();
            if self.shot.len() == 1 && (kept || now - floor.lost < ANSWER) {
                self.show(vec![self.shot[0].clone(), next], false);
            } else if !kept {
                self.show(vec![next], false);
            }
        } else if self.shot.len() == 2 && now - self.since >= KEEP {
            let floor = floor.map(|floor| floor.id.clone());
            let stay = |id: &&String| floor.as_ref() == Some(*id) || self.person(id).is_some_and(|person| now - person.last < QUIET);
            let stay: Vec<_> = self.shot.iter().filter(stay).cloned().collect();
            if stay.len() == 1 {
                self.show(stay, false);
            }
        }
    }

    /// Whoever is in the picture, and then those who had the floor last.
    fn rest(&mut self) {
        let mut others: Vec<_> = self.people[1..].iter().filter(|person| !self.shot.contains(&person.id)).collect();
        others.sort_by_key(|person| (-person.took, -person.last));
        let next = self.shot.iter().chain(others.iter().map(|person| &person.id)).take(3).cloned().collect();
        self.show(next, true);
    }

    fn show(&mut self, next: Vec<String>, resting: bool) {
        if next != self.shot {
            // Out of the picture of everyone, it is theirs from now on too.
            let own = self.resting && !resting;
            let new = self.people.iter_mut().filter(|person| next.contains(&person.id) && (own || !self.shot.contains(&person.id)));
            new.for_each(|person| person.entered = self.now);
            self.shot = next;
            self.since = self.now;
        }
        if resting && !self.resting {
            self.rested = self.now;
        }
        self.resting = resting;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two calls written down: who is here and talks when, and what should be seen then. The second
    /// has people talking over each other, leaving in the middle of a sentence and saying "mhm".
    #[test]
    fn cuts_a_call_like_a_film() {
        for call in include_str!("calls.txt").split("call ").skip(1) {
            let lines: Vec<Vec<_>> = call.lines().skip(1).map(|line| line.split(' ').collect()).collect();
            let of = |kind: &'static str| lines.iter().filter(move |line| line[0] == kind);
            let tenths = |text: &str| (text.parse::<f32>().unwrap() * 10.).round() as u64;
            let during = |t: u64, line: &[&str]| (tenths(line[line.len() - 2])..tenths(line[line.len() - 1])).contains(&t);
            let start = Instant::now();
            let mut director = Director::new(start);
            let (mut seen, mut raised) = (Vec::new(), Vec::new());
            for t in 90..tenths(of("end").next().unwrap()[1]) {
                let talks = |id: &str| of("talks").any(|line| line[1] == id && during(t, line));
                let mut here = vec![("", talks("you"))];
                here.extend(of("here").filter(|line| during(t, line)).map(|line| (line[1], talks(line[1]))));
                // The mockup looks for a share a moment after it starts.
                let sharing = of("share").any(|line| t >= tenths(line[1]) + 3 && t < tenths(line[2]));
                director.tick(start + TICK * t as u32, &here, sharing);
                let shot = if sharing { "share".into() } else { director.shot().join("+") };
                let up: Vec<_> = here.iter().map(|(id, _)| *id).filter(|id| director.raised(id)).collect();
                for (list, now) in [(&mut seen, shot), (&mut raised, up.join("+"))] {
                    if list.last().map_or(!now.is_empty(), |(_, was)| *was != now) {
                        list.push((t, now));
                    }
                }
            }
            let want = |kind| of(kind).map(|line| (tenths(line[1]), line[2].to_string())).collect::<Vec<_>>();
            assert_eq!(seen, want("shot"));
            assert_eq!(raised, want("up"));
        }
    }

    #[test]
    fn two_others_are_both_there() {
        let start = Instant::now();
        let mut director = Director::new(start);
        for t in 0..200 {
            director.tick(start + TICK * t, &[("", false), ("ana", t > 20), ("ben", false)], false);
            assert_eq!(director.shot(), ["ana", "ben"]);
        }
    }
}
