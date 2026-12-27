//! When someone's sound breaks up, pictures stop, so that the sound has the line to itself. They come back small
//! and grow a step at a time, and a step that was too much is taken back.
use std::collections::{BTreeMap, VecDeque};

/// How often to ask, in ms like every time here.
pub const EVERY: f64 = 500.;
/// The share of the last while that is missing when words get lost, and of the time since we last asked.
const BREAKS: f64 = 0.15;
const BREAKS_NOW: f64 = 0.35;
/// Of ours, the share that has to be sent again for a second. With a fifth of the packets lost it is often a third.
const AGAIN_LONG: f64 = 0.5;
const WHILE: f64 = 2_000.;
/// Of a picture's packets, the share asked for again when its line has trouble too.
const TROUBLE: f64 = 0.02;
/// How long pictures stay away. Twice as long each time they come back too early, if that cost words.
const REST: f64 = 5_000.;
const LONGEST: f64 = 96_000.;
const COSTS: f64 = 0.02;
/// How long before they grow. Twice as long each time that was too early.
const GROWS: f64 = 20_000.;
const GROWS_LAST: f64 = 320_000.;
/// How long for both when the line carried as much before.
const FITS: f64 = 3_000.;
/// About what a camera adds to what arrives in a second, in bytes, as it comes back and with each step it grows.
const ADDS: [f64; 3] = [12_000., 30_000., 180_000.];
/// If the sound breaks up this soon after pictures came back or grew, it was them.
const EARLY: f64 = 20_000.;
/// Where they may not fit, they go again at the first sign right after, before words get lost. Of others' sound this many
/// samples less than before wait to be played, or this much more of ours has to be sent again. Of how many packets at
/// least, as silence sends few, over how long, and for how long to look.
const DRAINS: f64 = 4_800.;
const AGAIN: f64 = 0.3;
const ENOUGH: f64 = 20.;
const LATELY: f64 = 1_000.;
const LOOKS: f64 = 6_000.;
/// If it didn't help after this long, pictures stay for that long whatever happens.
const HELPS: f64 = 10_000.;
const LEAVES: f64 = 120_000.;
/// What was already on its way still breaks up the sound for about this long.
const CLEARS: f64 = 1_500.;
/// A sound that isn't heard of at all for this long was cut off, which no picture did.
const CUT: f64 = 2_500.;
/// Of ours, as we are told once a second, and on a bad line not even that.
const CUT_OURS: f64 = 4_500.;
/// How long after that what was missed is still counted, and sent again.
const CATCHES_UP: f64 = 3_000.;

/// A large picture that has been arriving for this long, in at least so many packets, without being there yet is too much
/// for the line. It would be asked for anew before the end each time, and never be seen.
const ARRIVES: f64 = 1_500.;
const STARTED: f64 = 100.;
/// Of what stands still less than that comes at times.
const STARTS: f64 = 10.;

/// What was heard of someone's microphone so far, in samples or packets.
pub struct Sound {
    pub who: String,
    pub missing: f64,
    pub all: f64,
    /// What tells of trouble sooner, so far. Of ours the packets that had to be sent again and all of them, of others' the
    /// samples that arrived and those that were played.
    pub sign: (f64, f64),
}

pub struct Picture {
    pub id: String,
    pub who: String,
    /// The lowest go first and come back last.
    pub rank: u8,
    /// How often some of it was asked for again, and its packets, so far.
    pub again: f64,
    pub packets: f64,
    /// How often it changed on our screen so far.
    pub frames: f64,
    /// Known to be too much for the line for now.
    pub slow: bool,
}

/// The pictures to do without, those to ask for in their smallest size, and those in the one above.
#[derive(Clone, Default, PartialEq)]
pub struct Plan {
    pub away: Vec<String>,
    pub small: Vec<String>,
    pub middle: Vec<String>,
}

const AWAY: u8 = 0;
const SMALL: u8 = 1;
const MIDDLE: u8 = 2;

type Counts = BTreeMap<String, (f64, f64)>;

pub struct Spare {
    seen: VecDeque<(f64, Counts)>,
    /// The pictures that aren't whole.
    sizes: BTreeMap<String, u8>,
    rest: f64,
    grows: f64,
    changed: f64,
    /// What last came back or grew, and from which size.
    grew: Option<(Vec<String>, u8)>,
    /// The size from which growing was too much the last time.
    stuck: Option<u8>,
    /// What the line carried in a second when it broke up, in bytes.
    room: Option<f64>,
    /// When what last came back or grew may be too much for the line: the sign of each sound until then:
    /// of ours the share sent again, of others' what waits to be played.
    usual: BTreeMap<String, f64>,
    /// Until when what we hear is still from before.
    deaf: f64,
    /// How much was missing when the first went.
    was: f64,
    leave: f64,
    /// What came of each sound so far, since when, and until when it says nothing about the line.
    came: BTreeMap<String, (f64, f64, f64)>,
    /// The pictures that went last, and which sizes they had.
    went: BTreeMap<String, Option<u8>>,
    /// The frames of each picture so far, its packets by then, and when that was.
    shown: BTreeMap<String, (f64, f64, f64)>,
}

impl Default for Spare {
    fn default() -> Self {
        Self {
            seen: VecDeque::new(), sizes: BTreeMap::new(), rest: REST, grows: GROWS, changed: 0., grew: None, stuck: None, room: None, usual: BTreeMap::new(),
            deaf: 0., was: 0., leave: 0., came: BTreeMap::new(), went: BTreeMap::new(), shown: BTreeMap::new(),
        }
    }
}

/// The share that went bad between two counts. They start again with a new track.
fn share(from: Option<&Counts>, to: &Counts, key: &str) -> f64 {
    let (Some((bad, all)), Some((bad_before, all_before))) = (to.get(key), from.and_then(|from| from.get(key))) else { return 0. };
    if all > all_before && bad > bad_before { (bad - bad_before) / (all - all_before) } else { 0. }
}

impl Spare {
    /// `line` is what arrived so far, in bytes.
    pub fn next(&mut self, now: f64, line: Option<f64>, sounds: &[Sound], pictures: &[Picture]) -> Plan {
        self.look(now, line, sounds, pictures);
        let of = |size| self.sizes.iter().filter(|(_, is)| **is == size).map(|(id, _)| id.clone()).collect();
        Plan { away: of(AWAY), small: of(SMALL), middle: of(MIDDLE) }
    }

    /// Whether someone was cut off, or only just came back. The first moments of that look like a slow line.
    fn cut(&mut self, now: f64, line: Option<f64>, sound: &Sound, pictures: &[Picture]) -> bool {
        let (so_far, cut) = if line.is_none() { (sound.all, CUT_OURS) } else { (sound.sign.0, CUT) };
        let (came, since, until) = self.came.entry(sound.who.clone()).or_insert((so_far, now, 0.));
        if now - *since >= cut {
            *until = now + CATCHES_UP;
            if now - self.changed <= cut + WHILE {
                for picture in pictures.iter().filter(|picture| picture.who == sound.who) {
                    match self.went.remove(&picture.id) {
                        Some(Some(size)) => self.sizes.insert(picture.id.clone(), size),
                        Some(None) => self.sizes.remove(&picture.id),
                        None => None,
                    };
                }
            }
        }
        if so_far != *came {
            (*came, *since) = (so_far, now);
        }
        now < *until
    }

    fn look(&mut self, now: f64, line: Option<f64>, sounds: &[Sound], pictures: &[Picture]) {
        let sounds: Vec<_> = sounds.iter().filter(|sound| !self.cut(now, line, sound, pictures)).collect();
        let mut counts: Counts = sounds.iter().map(|sound| (format!("s{}", sound.who), (sound.missing, sound.all)))
            .chain(sounds.iter().map(|sound| (format!("a{}", sound.who), sound.sign)))
            .chain(pictures.iter().map(|picture| (format!("p{}", picture.id), (picture.again, picture.packets))))
            .collect();
        counts.extend(line.map(|bytes| ("line".into(), (bytes, now / 1000.))));
        self.sizes.retain(|id, _| pictures.iter().any(|picture| picture.id == *id));
        self.shown.retain(|id, _| pictures.iter().any(|picture| picture.id == *id));
        for picture in pictures {
            let shown = self.shown.entry(picture.id.clone()).or_insert((picture.frames, picture.packets, now));
            let size = self.sizes.get(&picture.id).copied();
            if picture.frames != shown.0 || size == Some(AWAY) {
                *shown = (picture.frames, picture.packets, now);
            } else if picture.packets - shown.1 < STARTS {
                shown.2 = now;
            } else if now - shown.2 >= ARRIVES && picture.packets - shown.1 >= STARTED {
                *shown = (picture.frames, picture.packets, now);
                if size.is_none() {
                    self.sizes.insert(picture.id.clone(), MIDDLE);
                    self.grows = (self.grows * 2.).min(GROWS_LAST);
                    self.stuck = Some(MIDDLE);
                } else {
                    // Not even that. On the site a still picture takes its place.
                    self.sizes.insert(picture.id.clone(), AWAY);
                    self.rest = (self.rest * 2.).min(LONGEST);
                }
                (self.grew, self.room, self.changed) = (None, None, now);
            }
        }
        if now < self.deaf {
            self.seen.clear();
        }
        while self.seen.len() > 1 && now - self.seen[1].0 >= WHILE {
            self.seen.pop_front();
        }
        let first = self.seen.front().map(|(_, counts)| counts);
        let last = self.seen.back().map(|(_, counts)| counts);
        // Less than that is too short to tell.
        let long = self.seen.front().is_some_and(|(at, _)| now - at >= WHILE / 2.);
        let looks = self.grew.is_some() && now - self.changed <= LOOKS;
        let lately = self.seen.iter().find(|(at, _)| *at >= self.changed.max(now - LATELY)).map(|(_, counts)| counts);
        let broken: BTreeMap<&str, f64> = sounds.iter().filter_map(|sound| {
            let key = format!("s{}", sound.who);
            let early = format!("a{}", sound.who);
            let missing = share(first, &counts, &key);
            let sign = |from| share(from, &counts, &early);
            let enough = |from: Option<&Counts>| from.and_then(|counts| counts.get(&early)).is_some_and(|(_, before)| sound.sign.1 - before >= ENOUGH);
            let usual = self.usual.get(&sound.who).filter(|_| looks);
            let soon = if line.is_none() {
                enough(lately) && (long && sign(lately) > AGAIN_LONG || usual.is_some_and(|usual| sign(lately) > usual + AGAIN))
            } else {
                usual.is_some_and(|usual| sound.sign.0 - sound.sign.1 < usual - DRAINS)
            };
            (soon || long && missing > BREAKS || share(last, &counts, &key) > BREAKS_NOW).then_some((sound.who.as_str(), missing))
        }).collect();
        // If only one person's sound breaks up it may be their line. If other pictures have trouble too it is ours.
        let ours = pictures.iter().any(|picture| {
            share(first, &counts, &format!("p{}", picture.id)) > TROUBLE && !broken.contains_key(picture.who.as_str())
        });
        // What arrives in a second, over a while and since we last asked.
        let (arrives, arrives_now) = (share(first, &counts, "line"), share(last, &counts, "line"));
        let usual = sounds.iter().map(|sound| {
            let usual = if line.is_none() { share(first, &counts, &format!("a{}", sound.who)) } else { sound.sign.0 - sound.sign.1 };
            (sound.who.clone(), usual)
        }).collect();
        self.seen.push_back((now, counts));

        let size = |picture: &&Picture| self.sizes.get(&picture.id).copied();
        let of = |rank: u8, from: Vec<&Picture>| -> Vec<String> {
            from.iter().filter(|picture| picture.rank == rank).map(|picture| picture.id.clone()).collect()
        };
        if broken.is_empty() {
            let waited = now - self.changed;
            if waited >= EARLY && self.stuck.is_some() && self.stuck == self.grew.as_ref().map(|(_, from)| *from) {
                // What was too much before now fits, so the line is a better one.
                (self.grows, self.stuck) = (GROWS, None);
            }
            let slow = |id: &String| pictures.iter().any(|picture| picture.slow && picture.id == *id);
            if !self.sizes.is_empty() && self.sizes.keys().all(slow) {
                return;
            }
            let Some(from) = self.sizes.iter().filter(|(id, _)| !slow(id)).map(|(_, size)| *size).min() else {
                if waited >= EARLY {
                    (self.rest, self.grows, self.room) = (REST, GROWS, None);
                }
                return;
            };
            let such: Vec<_> = pictures.iter().filter(|picture| size(picture) == Some(from) && !picture.slow).collect();
            let Some(rank) = such.iter().map(|picture| picture.rank).max() else { return };
            let ids = of(rank, such);
            let more = ADDS[from as usize] * ids.len() as f64;
            let next = self.grew.as_ref().is_some_and(|(_, before)| *before == from);
            let fits = self.room.is_some_and(|room| arrives > 0. && arrives + more < room);
            if waited < if next || fits { FITS } else if from == AWAY { self.rest } else { self.grows } {
                return;
            }
            for id in &ids {
                if from == MIDDLE { self.sizes.remove(id); } else { self.sizes.insert(id.clone(), from + 1); }
            }
            (self.grew, self.changed) = (Some((ids, from)), now);
            self.usual = if fits { BTreeMap::new() } else { usual };
            return;
        }
        if now < self.leave {
            return;
        }
        let before = self.sizes.clone();
        let on: Vec<_> = pictures.iter()
            .filter(|picture| size(picture) != Some(AWAY) && (ours || broken.contains_key(picture.who.as_str())))
            .collect();
        let worst = broken.values().copied().fold(0., f64::max);
        // The lower one, as some of it comes in bursts.
        self.room = Some(arrives.min(arrives_now)).filter(|room| *room > 0.);
        let early = now - self.changed < EARLY;
        if let Some((ids, from)) = self.grew.take().filter(|(ids, _)| early && on.iter().any(|picture| ids.contains(&picture.id))) {
            // Away and not just small, as the server goes on with the large one until the small one is there.
            for id in ids.into_iter().filter(|id| pictures.iter().any(|picture| picture.id == *id)) {
                self.sizes.insert(id, AWAY);
            }
            if from == AWAY {
                if worst > COSTS {
                    self.rest = (self.rest * 2.).min(LONGEST);
                }
            } else {
                self.grows = (self.grows * 2.).min(GROWS_LAST);
                self.stuck = Some(from);
            }
        } else if let Some(rank) = on.iter().map(|picture| picture.rank).min() {
            if !self.sizes.values().any(|size| *size == AWAY) {
                self.was = worst;
            }
            self.sizes.extend(of(rank, on).into_iter().map(|id| (id, AWAY)));
        } else {
            if now - self.changed > HELPS && worst > self.was * 0.6 && self.sizes.values().any(|size| *size == AWAY) {
                self.sizes.clear();
                self.leave = now + LEAVES;
            }
            return;
        }
        self.went = self.sizes.iter().filter(|(id, size)| before.get(*id) != Some(size)).map(|(id, _)| (id.clone(), before.get(id).copied())).collect();
        (self.changed, self.deaf) = (now, now + CLEARS);
    }

    /// The same in text, a line for each sound and picture, for the site. The answer has a line for each kind.
    pub fn read(&mut self, now: f64, text: &str) -> String {
        let (mut line, mut sounds, mut pictures) = (None, vec![], vec![]);
        // Whole numbers, as reading others would make the site's copy twice as large.
        let number = |text: &str| text.parse::<u64>().unwrap_or(0) as f64;
        for about in text.lines() {
            match about.split('\t').collect::<Vec<_>>()[..] {
                ["line", bytes] => line = Some(number(bytes)),
                ["sound", who, missing, all, bad, of] => sounds.push(Sound {
                    who: who.into(),
                    missing: number(missing),
                    all: number(all),
                    sign: (number(bad), number(of)),
                }),
                ["picture", id, who, rank, again, packets, frames, slow] => pictures.push(Picture {
                    id: id.into(),
                    who: who.into(),
                    rank: rank.parse().unwrap_or(0),
                    again: number(again),
                    packets: number(packets),
                    frames: number(frames),
                    slow: slow == "1",
                }),
                _ => {}
            }
        }
        let plan = self.next(now, line, &sounds, &pictures);
        [plan.away.join("\t"), plan.small.join("\t"), plan.middle.join("\t")].join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A call that goes on, half a second at a time.
    struct Call {
        spare: Spare,
        now: f64,
        /// What arrives in a second, and so far.
        room: f64,
        line: f64,
        people: Vec<(&'static str, u8, [f64; 4])>,
        /// How many samples of each sound wait to be played.
        waits: f64,
        /// Frames of each picture so far, and whether they go on coming.
        frames: f64,
        shows: bool,
        slow: bool,
    }

    impl Call {
        fn new(people: &[(&'static str, u8)]) -> Self {
            let mut call = Self { spare: Spare::default(), now: 0., room: 0., line: 0., waits: 9_600., frames: 0., shows: true, slow: false, people: people.iter().map(|(who, rank)| (*who, *rank, [0.; 4])).collect() };
            (0..5).for_each(|_| { call.goes(&[], &[]); });
            call
        }

        /// What is away, small and middling after a moment in which some sounds broke up and some pictures had trouble.
        fn goes(&mut self, broken: &[(&str, f64)], trouble: &[&str]) -> String {
            self.now += EVERY;
            self.line += self.room / 2.;
            self.frames += if self.shows { 15. } else { 0. };
            for (who, _, [missing, all, again, packets]) in &mut self.people {
                *all += 24_000.;
                *missing += broken.iter().find(|(id, _)| id == who).map_or(0., |(_, share)| (share * 24_000.).round());
                *packets += 100.;
                *again += if trouble.contains(who) { 10. } else { 0. };
            }
            let text: String = self.people.iter().map(|(who, rank, [missing, all, again, packets])| {
                format!("sound\t{who}\t{missing}\t{all}\t{}\t{all}\npicture\t{who}\t{who}\t{rank}\t{again}\t{packets}\t{}\t{}\n", all + self.waits, self.frames, self.slow as u8)
            }).collect();
            self.spare.read(self.now, &format!("line\t{}\n{text}", self.line)).replace('\t', " ").replace('\n', "/")
        }

        /// How long until something changes, in seconds, while all is well.
        fn after(&mut self) -> (f64, String) {
            let (from, before) = (self.now, self.goes(&[], &[]));
            loop {
                let after = self.goes(&[], &[]);
                if after != before || self.now - from > 600_000. {
                    return ((self.now - from) / 1000., after);
                }
            }
        }
    }

    #[test]
    fn a_picture_goes_when_its_sound_breaks_up_and_grows_back() {
        let mut call = Call::new(&[("ann", 0)]);
        // As it is with a tenth of the packets lost, when nothing is gained without the picture.
        for _ in 0..8 {
            assert_eq!(call.goes(&[("ann", 0.14)], &["ann"]), "//");
        }
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        assert_eq!(call.after(), (5., "/ann/".into()));
        // Too early, so it takes twice as long.
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        assert_eq!(call.after(), (10., "/ann/".into()));
        assert_eq!(call.after(), (20., "//ann".into()));
        // Too large, but small it was fine for long.
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        assert_eq!(call.after(), (10., "/ann/".into()));
        assert_eq!(call.after(), (40., "//ann".into()));
        // Now it fits, so the line got better.
        assert_eq!(call.after(), (20., "//".into()));
        call.after();
        // All was well for long, so this is something new.
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        assert_eq!(call.after(), (5., "/ann/".into()));
    }

    #[test]
    fn a_picture_that_never_gets_here_is_had_smaller() {
        let mut call = Call::new(&[("ann", 2)]);
        call.shows = false;
        assert_eq!(call.after(), (1.5, "//ann".into()));
        call.shows = true;
        assert_eq!(call.after(), (40., "//".into()));
        // Still too much, so it takes twice as long.
        call.shows = false;
        assert_eq!(call.after(), (1.5, "//ann".into()));
        // Nor does the small one get here.
        assert_eq!(call.after(), (1.5, "ann//".into()));
        assert_eq!(call.after(), (10., "/ann/".into()));
        assert_eq!(call.after(), (1.5, "ann//".into()));
        // Not as long as we know it is too much.
        call.slow = true;
        (0..100).for_each(|_| assert_eq!(call.goes(&[], &[]), "ann//"));
        call.slow = false;
        assert_eq!(call.goes(&[], &[]), "/ann/");
        call.shows = true;
        assert_eq!(call.after(), (80., "//ann".into()));
    }

    #[test]
    fn what_fits_comes_back_soon() {
        // It broke up while 60 kB arrived in a second, of which the sound takes 8.
        let mut call = Call::new(&[("ann", 0)]);
        call.room = 60_000.;
        (0..5).for_each(|_| assert_eq!(call.goes(&[], &[]), "//"));
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        call.room = 8_000.;
        assert_eq!(call.after(), (3., "/ann/".into()));
        call.room = 18_000.;
        assert_eq!(call.after(), (3., "//ann".into()));
        call.room = 45_000.;
        assert_eq!(call.after(), (20., "//".into()));
    }

    #[test]
    fn what_does_not_fit_goes_before_words_get_lost() {
        let mut call = Call::new(&[("ann", 0)]);
        call.room = 12_000.;
        (0..5).for_each(|_| assert_eq!(call.goes(&[], &[]), "//"));
        // It says nothing while no picture just came back.
        call.waits = 0.;
        assert_eq!(call.goes(&[], &[]), "//");
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        (call.waits, call.room) = (14_400., 7_000.);
        assert_eq!(call.after(), (5., "/ann/".into()));
        call.waits = 8_640.;
        assert_eq!(call.goes(&[], &[]), "ann//");
        // That cost no words, so there is no harm in trying again as soon.
        assert_eq!(call.after(), (5., "/ann/".into()));
        // This time it does. A little less says nothing, nor does more of it later on.
        call.waits = 4_800.;
        (0..14).for_each(|_| assert_eq!(call.goes(&[], &[]), "/ann/"));
        call.waits = 0.;
        assert_eq!(call.goes(&[], &[]), "/ann/");
    }

    #[test]
    fn a_little_for_long_is_as_bad_as_a_lot_at_once() {
        let mut call = Call::new(&[("ann", 0)]);
        let after = (1..).find(|_| call.goes(&[("ann", 0.25)], &["ann"]) != "//");
        assert_eq!(after, Some(3));
    }

    #[test]
    fn on_our_own_bad_line_who_talks_goes_last_and_comes_back_first() {
        let mut call = Call::new(&[("ann", 0), ("ben", 1), ("cat", 0)]);
        let all = ["ann", "ben", "cat"];
        assert_eq!(call.goes(&[("ben", 0.5)], &all), "ann cat//");
        // What was on its way.
        assert_eq!(call.goes(&[("ben", 0.5)], &all), "ann cat//");
        assert_eq!(call.goes(&[("ben", 0.5)], &all), "ann cat//");
        assert_eq!(call.goes(&[("ben", 0.5)], &all), "ann ben cat//");
        assert_eq!(call.after(), (5., "ann cat/ben/".into()));
        assert_eq!(call.after(), (3., "/ann ben cat/".into()));
        assert_eq!(call.after(), (20., "/ann cat/ben".into()));
        assert_eq!(call.after(), (3., "//ann ben cat".into()));
    }

    #[test]
    fn a_bad_line_of_theirs_costs_only_their_picture() {
        let mut call = Call::new(&[("ann", 0), ("ben", 1), ("cat", 0)]);
        assert_eq!(call.goes(&[("ben", 0.5)], &["ben"]), "ben//");
    }

    #[test]
    fn pictures_that_were_not_the_reason_stay() {
        let mut call = Call::new(&[("ann", 0)]);
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        let after = (1..).find(|_| call.goes(&[("ann", 0.5)], &["ann"]) == "//");
        // Not before what was on its way has had time to clear.
        assert!((20..=22).contains(&after.unwrap()));
        for _ in 0..200 {
            assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "//");
        }
    }

    #[test]
    fn what_we_send_has_no_line() {
        let mut spare = Spare::default();
        let mut say = |now: f64, lost: u32, all: u32| spare.read(now, &format!("sound\tus\t{lost}\t{all}\t0\t0\npicture\tcamera\tus\t0\t0\t0\t0\t0"));
        assert_eq!(say(0., 0, 0), "\n\n");
        assert_eq!(say(500., 0, 1_000), "\n\n");
        assert_eq!(say(1_000., 850, 2_000), "camera\n\n");
        // That it has to go again tells as much.
        let mut spare = Spare::default();
        let mut say = |now: f64, again: u32, packets: u32| spare.read(now, &format!("sound\tus\t0\t0\t{again}\t{packets}\npicture\tcamera\tus\t0\t0\t0\t0\t0"));
        assert_eq!(say(0., 0, 0), "\n\n");
        assert_eq!(say(500., 0, 25), "\n\n");
        assert_eq!(say(1_000., 26, 50), "camera\n\n");
    }

    #[test]
    fn a_cut_costs_no_picture() {
        // Someone falls silent all at once, after a moment in which their sound broke up.
        let mut spare = Spare::default();
        let (mut missing, mut arrived) = (0, 0);
        let plans: Vec<_> = (0..40).map(|i| {
            let cut = (6..16).contains(&i);
            missing += if i == 6 || i == 16 { 12_000 } else { 0 };
            arrived += if cut { 0 } else { 24_000 };
            spare.read(i as f64 * EVERY, &format!("line\t{arrived}\nsound\tann\t{missing}\t{}\t{arrived}\t{arrived}\npicture\tann\tann\t0\t0\t{i}\t{i}\t0", i * 24_000))
        }).collect();
        assert_eq!(plans[6], "ann\n\n");
        assert!(plans[12..].iter().all(|plan| plan == "\n\n"), "{plans:?}");
        // Of ours the first that is heard again is that all of it got lost.
        let mut spare = Spare::default();
        let (mut lost, mut all) = (0, 0);
        for i in 0..40 {
            (lost, all) = match i { 6..16 => (lost, all), 16 => (lost + 1_000, all + 1_000), _ => (lost, all + 1_000) };
            assert_eq!(spare.read(i as f64 * EVERY, &format!("sound\tus\t{lost}\t{all}\t0\t0\npicture\tcamera\tus\t0\t0\t0\t0\t0")), "\n\n");
        }
    }

    #[test]
    fn lost_reports_are_no_cut() {
        // Ours are heard of once a second, and on a bad line two of those in a row get lost at times.
        let mut spare = Spare::default();
        let (mut lost, mut all) = (0, 0);
        for i in 0..24 {
            if i % 2 == 0 && !(6..10).contains(&i) {
                (lost, all) = (lost + if i < 4 { 300 } else { 170 }, all + 1_000);
            }
            let plan = spare.read(i as f64 * EVERY, &format!("sound\tus\t{lost}\t{all}\t0\t0\npicture\tcamera\tus\t0\t0\t0\t0\t0"));
            assert_eq!(plan, if i < 2 { "\n\n" } else { "camera\n\n" }, "{i}");
        }
    }

    #[test]
    fn who_left_is_forgotten() {
        let mut call = Call::new(&[("ann", 0), ("ben", 0)]);
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann", "ben"]), "ann ben//");
        call.people.remove(0);
        assert_eq!(call.goes(&[], &[]), "ben//");
    }
}
