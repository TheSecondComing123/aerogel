//! When someone's sound breaks up, pictures stop, so that the sound has the line to itself. They come back small
//! and grow a step at a time, and a step that was too much is taken back.
use std::collections::{BTreeMap, VecDeque};

/// How often to ask, in ms like every time here.
pub const EVERY: f64 = 500.;
/// The share of the last while that is missing when words get lost, and of the time since we last asked.
const BREAKS: f64 = 0.15;
const BREAKS_NOW: f64 = 0.35;
const WHILE: f64 = 2_000.;
/// Of a picture's packets, the share asked for again when its line has trouble too.
const TROUBLE: f64 = 0.02;
/// How long pictures stay away. Twice as long each time they come back too early.
const REST: f64 = 10_000.;
const LONGEST: f64 = 96_000.;
/// How long before they grow. Twice as long each time that was too early.
const GROWS: f64 = 20_000.;
const GROWS_LAST: f64 = 320_000.;
/// How long for both when the line carried as much before.
const FITS: f64 = 3_000.;
/// About what a camera adds to what arrives in a second, in bytes, as it comes back and with each step it grows.
const ADDS: [f64; 3] = [12_000., 30_000., 180_000.];
/// If the sound breaks up this soon after pictures came back or grew, it was them.
const EARLY: f64 = 20_000.;
/// Where they may not fit, they go again at once if fewer of someone's packets arrive right after, before words get
/// lost: less than this share of what did before. Over how long, and for how long to look.
const ARRIVES: f64 = 0.8;
const LATELY: f64 = 1_000.;
const LOOKS: f64 = 6_000.;
/// If it didn't help after this long, pictures stay for that long whatever happens.
const HELPS: f64 = 10_000.;
const LEAVES: f64 = 120_000.;
/// What was already on its way still breaks up the sound for about this long.
const CLEARS: f64 = 1_500.;

/// What was heard of someone's microphone so far, in samples or packets.
pub struct Sound {
    pub who: String,
    pub missing: f64,
    pub all: f64,
    /// The packets of it that arrived, less those that had to be sent again.
    pub packets: f64,
}

pub struct Picture {
    pub id: String,
    pub who: String,
    /// The lowest go first and come back last.
    pub rank: u8,
    /// How often some of it was asked for again, and its packets, so far.
    pub again: f64,
    pub packets: f64,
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
    /// When what last came back or grew may be too much for the line: how many
    /// packets of each sound arrived in a second until then.
    usual: BTreeMap<String, f64>,
    /// Until when what we hear is still from before.
    deaf: f64,
    /// How much was missing when the first went.
    was: f64,
    leave: f64,
}

impl Default for Spare {
    fn default() -> Self {
        Self {
            seen: VecDeque::new(), sizes: BTreeMap::new(), rest: REST, grows: GROWS, changed: 0., grew: None, stuck: None, room: None, usual: BTreeMap::new(),
            deaf: 0., was: 0., leave: 0.,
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

    fn look(&mut self, now: f64, line: Option<f64>, sounds: &[Sound], pictures: &[Picture]) {
        let mut counts: Counts = sounds.iter().map(|sound| (format!("s{}", sound.who), (sound.missing, sound.all)))
            .chain(sounds.iter().map(|sound| (format!("a{}", sound.who), (sound.packets, now / 1000.))))
            .chain(pictures.iter().map(|picture| (format!("p{}", picture.id), (picture.again, picture.packets))))
            .collect();
        counts.extend(line.map(|bytes| ("line".into(), (bytes, now / 1000.))));
        self.sizes.retain(|id, _| pictures.iter().any(|picture| picture.id == *id));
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
        let lately = self.seen.iter().find(|(at, _)| looks && *at >= self.changed.max(now - LATELY)).map(|(_, counts)| counts);
        let broken: BTreeMap<&str, f64> = sounds.iter().filter_map(|sound| {
            let key = format!("s{}", sound.who);
            let missing = share(first, &counts, &key);
            // Someone muted sends nothing.
            let arrives = Some(share(lately, &counts, &format!("a{}", sound.who))).filter(|arrives| *arrives > 0.);
            let fewer = self.usual.get(&sound.who).zip(arrives).is_some_and(|(usual, arrives)| arrives < usual * ARRIVES);
            (fewer || long && missing > BREAKS || share(last, &counts, &key) > BREAKS_NOW).then_some((sound.who.as_str(), missing))
        }).collect();
        // If only one person's sound breaks up it may be their line. If other pictures have trouble too it is ours.
        let ours = pictures.iter().any(|picture| {
            share(first, &counts, &format!("p{}", picture.id)) > TROUBLE && !broken.contains_key(picture.who.as_str())
        });
        // What arrives in a second, over a while and since we last asked.
        let (arrives, arrives_now) = (share(first, &counts, "line"), share(last, &counts, "line"));
        let usual = sounds.iter().map(|sound| (sound.who.clone(), share(first, &counts, &format!("a{}", sound.who)))).collect();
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
            let Some(from) = self.sizes.values().copied().min() else {
                if waited >= EARLY {
                    (self.rest, self.grows, self.room) = (REST, GROWS, None);
                }
                return;
            };
            let such: Vec<_> = pictures.iter().filter(|picture| size(picture) == Some(from)).collect();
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
                self.rest = (self.rest * 2.).min(LONGEST);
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
                ["sound", who, missing, all, packets] => sounds.push(Sound {
                    who: who.into(),
                    missing: number(missing),
                    all: number(all),
                    packets: number(packets),
                }),
                ["picture", id, who, rank, again, packets] => pictures.push(Picture {
                    id: id.into(),
                    who: who.into(),
                    rank: rank.parse().unwrap_or(0),
                    again: number(again),
                    packets: number(packets),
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
        /// How many packets of each sound arrive in half a second, and so far.
        voice: (f64, f64),
    }

    impl Call {
        fn new(people: &[(&'static str, u8)]) -> Self {
            let mut call = Self { spare: Spare::default(), now: 0., room: 0., line: 0., voice: (25., 0.), people: people.iter().map(|(who, rank)| (*who, *rank, [0.; 4])).collect() };
            (0..5).for_each(|_| { call.goes(&[], &[]); });
            call
        }

        /// What is away, small and middling after a moment in which some sounds broke up and some pictures had trouble.
        fn goes(&mut self, broken: &[(&str, f64)], trouble: &[&str]) -> String {
            self.now += EVERY;
            self.line += self.room / 2.;
            self.voice.1 += self.voice.0;
            for (who, _, [missing, all, again, packets]) in &mut self.people {
                *all += 24_000.;
                *missing += broken.iter().find(|(id, _)| id == who).map_or(0., |(_, share)| (share * 24_000.).round());
                *packets += 100.;
                *again += if trouble.contains(who) { 10. } else { 0. };
            }
            let text: String = self.people.iter().map(|(who, rank, [missing, all, again, packets])| {
                format!("sound\t{who}\t{missing}\t{all}\t{}\npicture\t{who}\t{who}\t{rank}\t{again}\t{packets}\n", self.voice.1)
            }).collect();
            self.spare.read(self.now, &format!("line\t{}\n{text}", self.line)).replace('\t', " ").replace('\n', "/")
        }

        /// How long until something changes, in seconds, while all is well.
        fn waits(&mut self) -> (f64, String) {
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
        assert_eq!(call.waits(), (10., "/ann/".into()));
        // Too early, so it takes twice as long.
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        assert_eq!(call.waits(), (20., "/ann/".into()));
        assert_eq!(call.waits(), (20., "//ann".into()));
        // Too large, but small it was fine for long.
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        assert_eq!(call.waits(), (20., "/ann/".into()));
        assert_eq!(call.waits(), (40., "//ann".into()));
        // Now it fits, so the line got better.
        assert_eq!(call.waits(), (20., "//".into()));
        call.waits();
        // All was well for long, so this is something new.
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        assert_eq!(call.waits(), (10., "/ann/".into()));
    }

    #[test]
    fn what_fits_comes_back_soon() {
        // It broke up while 60 kB arrived in a second, of which the sound takes 8.
        let mut call = Call::new(&[("ann", 0)]);
        call.room = 60_000.;
        (0..5).for_each(|_| assert_eq!(call.goes(&[], &[]), "//"));
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        call.room = 8_000.;
        assert_eq!(call.waits(), (3., "/ann/".into()));
        call.room = 18_000.;
        assert_eq!(call.waits(), (3., "//ann".into()));
        call.room = 45_000.;
        assert_eq!(call.waits(), (20., "//".into()));
    }

    #[test]
    fn what_does_not_fit_goes_before_words_get_lost() {
        let mut call = Call::new(&[("ann", 0)]);
        call.room = 12_000.;
        (0..5).for_each(|_| assert_eq!(call.goes(&[], &[]), "//"));
        // Fewer packets say nothing while no picture just came back.
        call.voice.0 = 15.;
        assert_eq!(call.goes(&[], &[]), "//");
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann"]), "ann//");
        (call.voice.0, call.room) = (25., 7_000.);
        assert_eq!(call.waits(), (10., "/ann/".into()));
        call.voice.0 = 17.;
        assert_eq!(call.goes(&[], &[]), "ann//");
        call.voice.0 = 20.;
        assert_eq!(call.waits(), (20., "/ann/".into()));
        // This time it does. That a fifth gets lost all the time says nothing.
        (0..14).for_each(|_| assert_eq!(call.goes(&[], &[]), "/ann/"));
        call.voice.0 = 15.;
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
        assert_eq!(call.waits(), (10., "ann cat/ben/".into()));
        assert_eq!(call.waits(), (3., "/ann ben cat/".into()));
        assert_eq!(call.waits(), (20., "/ann cat/ben".into()));
        assert_eq!(call.waits(), (3., "//ann ben cat".into()));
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
        let mut say = |now: f64, lost: u32, all: u32| spare.read(now, &format!("sound\tus\t{lost}\t{all}\t0\npicture\tcamera\tus\t0\t0\t0"));
        assert_eq!(say(0., 0, 0), "\n\n");
        assert_eq!(say(500., 0, 1_000), "\n\n");
        assert_eq!(say(1_000., 850, 2_000), "camera\n\n");
    }

    #[test]
    fn who_left_is_forgotten() {
        let mut call = Call::new(&[("ann", 0), ("ben", 0)]);
        assert_eq!(call.goes(&[("ann", 0.5)], &["ann", "ben"]), "ann ben//");
        call.people.remove(0);
        assert_eq!(call.goes(&[], &[]), "ben//");
    }
}
