//! When someone's sound breaks up, pictures stop, so that the sound has the line to itself.
use std::collections::BTreeMap;

/// How often to ask, in ms like every time here.
pub const EVERY: f64 = 2_000.;
/// The share of a stretch of sound that is missing when words get lost.
const BREAKS: f64 = 0.15;
/// Of a picture's packets, the share asked for again when its line has trouble too.
const TROUBLE: f64 = 0.02;
/// How long pictures stay away. Twice as long each time they come back too early.
const REST: f64 = 6_000.;
const LONGEST: f64 = 96_000.;
/// Back too large they'd break up the sound at once, so they are small for this long. Four times as long each
/// time that growing was too early.
const SMALL: f64 = 30_000.;
const SMALL_MOST: f64 = 480_000.;
/// If the sound breaks up this soon after pictures came back or grew, it was them.
const EARLY: f64 = 60_000.;
/// How long the first of them have before the next come back.
const SETTLES: f64 = 6_000.;
/// If it didn't help, pictures stay for this long whatever happens.
const LEAVES: f64 = 120_000.;
/// What was already on its way when some went still breaks up the sound for about this long.
const CLEARS: f64 = 4_000.;

/// What was heard of someone's microphone so far, in samples.
pub struct Sound {
    pub who: String,
    pub missing: f64,
    pub all: f64,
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

/// The pictures to do without, and those to ask for in their smallest size.
#[derive(Clone, Default, PartialEq)]
pub struct Plan {
    pub away: Vec<String>,
    pub small: Vec<String>,
}

#[derive(Default)]
pub struct Spare {
    before: BTreeMap<String, (f64, f64)>,
    /// The pictures that are away, and until when at least.
    away: BTreeMap<String, f64>,
    /// Those that came back small, and until when.
    small: BTreeMap<String, f64>,
    rest: f64,
    /// How long they are small.
    calm: f64,
    /// The last change was that they grew.
    grew: bool,
    went: f64,
    /// When some last came back, or grew.
    back: Option<f64>,
    /// How much was missing when the first went.
    was: f64,
    /// How often it broke up since, with nothing left to stop.
    tries: u32,
    leave: f64,
}

impl Spare {
    pub fn next(&mut self, now: f64, sounds: &[Sound], pictures: &[Picture]) -> Plan {
        self.look(now, sounds, pictures);
        Plan { away: self.away.keys().cloned().collect(), small: self.small.keys().cloned().collect() }
    }

    fn look(&mut self, now: f64, sounds: &[Sound], pictures: &[Picture]) {
        let mut seen = BTreeMap::new();
        let mut share = |key: String, bad: f64, all: f64| {
            let (bad_before, all_before) = self.before.get(&key).copied().unwrap_or((bad, all));
            seen.insert(key, (bad, all));
            // Counters start again with a new track.
            if all > all_before && bad > bad_before { (bad - bad_before) / (all - all_before) } else { 0. }
        };
        let broken: BTreeMap<&str, f64> = sounds.iter()
            .map(|sound| (sound.who.as_str(), share(format!("s{}", sound.who), sound.missing, sound.all)))
            .filter(|(_, missing)| *missing > BREAKS)
            .collect();
        // If only one person's sound breaks up it may be their line. If other pictures have trouble too it is ours.
        let ours = pictures.iter().fold(false, |ours, picture| {
            let trouble = share(format!("p{}", picture.id), picture.again, picture.packets) > TROUBLE;
            ours || trouble && !broken.contains_key(picture.who.as_str())
        });
        self.before = seen;
        self.small.retain(|id, _| pictures.iter().any(|picture| picture.id == *id));
        self.away.retain(|id, _| pictures.iter().any(|picture| picture.id == *id));

        let worst = broken.values().copied().fold(0., f64::max);
        if worst > 0. {
            if now < self.leave || !self.away.is_empty() && now - self.went < CLEARS {
                return;
            }
            let on: Vec<_> = pictures.iter()
                .filter(|picture| !self.away.contains_key(&picture.id) && (ours || broken.contains_key(picture.who.as_str())))
                .collect();
            if let Some(rank) = on.iter().map(|picture| picture.rank).min() {
                let early = self.back.take_if(|back| now - *back < EARLY).is_some();
                if early && !self.grew {
                    self.rest = (self.rest * 2.).min(LONGEST);
                } else if self.away.is_empty() {
                    self.rest = REST;
                }
                if early && self.grew {
                    self.calm = (self.calm * 4.).min(SMALL_MOST);
                } else if self.away.is_empty() && self.small.is_empty() {
                    self.calm = SMALL;
                }
                if self.away.is_empty() {
                    self.was = worst;
                }
                (self.tries, self.went) = (0, now);
                self.away.extend(on.iter().filter(|picture| picture.rank == rank).map(|picture| (picture.id.clone(), 0.)));
                self.away.values_mut().for_each(|until| *until = now + self.rest);
            } else if !self.away.is_empty() {
                self.tries += 1;
                if self.tries > 1 && worst > self.was * 0.6 {
                    self.away.clear();
                    self.small.clear();
                    self.leave = now + LEAVES;
                }
            }
        } else if self.back.is_none_or(|back| now - back >= SETTLES) {
            let rested = |picture: &&Picture| self.away.get(&picture.id).is_some_and(|until| now >= *until);
            if let Some(rank) = pictures.iter().filter(rested).map(|picture| picture.rank).max() {
                for picture in pictures.iter().filter(|picture| picture.rank == rank) {
                    if self.away.remove(&picture.id).is_some() {
                        self.small.insert(picture.id.clone(), now + self.calm);
                    }
                }
                (self.back, self.grew) = (Some(now), false);
            } else if self.away.is_empty() && self.small.values().any(|until| now >= *until) {
                self.small.clear();
                (self.back, self.grew) = (Some(now), true);
            }
        }
    }

    /// The same in text, a line for each sound and picture, for the site. The answer has a line for each kind.
    pub fn read(&mut self, now: f64, text: &str) -> String {
        let (mut sounds, mut pictures) = (vec![], vec![]);
        // Whole numbers, as reading others would make the site's copy twice as large.
        let number = |text: &str| text.parse::<u64>().unwrap_or(0) as f64;
        for line in text.lines() {
            match line.split('\t').collect::<Vec<_>>()[..] {
                ["sound", who, missing, all] => sounds.push(Sound {
                    who: who.into(),
                    missing: number(missing),
                    all: number(all),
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
        let plan = self.next(now, &sounds, &pictures);
        [plan.away.join("\t"), plan.small.join("\t")].join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A call that goes on, two seconds at a time.
    struct Call {
        spare: Spare,
        now: f64,
        people: Vec<(&'static str, u8, [f64; 4])>,
    }

    impl Call {
        fn new(people: &[(&'static str, u8)]) -> Self {
            let mut call = Self { spare: Spare::default(), now: 0., people: people.iter().map(|(who, rank)| (*who, *rank, [0.; 4])).collect() };
            call.goes(&[], &[]);
            call
        }

        /// What is away after two seconds in which some sounds broke up and some pictures had trouble.
        fn goes(&mut self, broken: &[(&str, f64)], trouble: &[&str]) -> String {
            self.now += EVERY;
            for (who, _, [missing, all, again, packets]) in &mut self.people {
                *all += 96_000.;
                *missing += broken.iter().find(|(id, _)| id == who).map_or(0., |(_, share)| (share * 96_000.).round());
                *packets += 100.;
                *again += if trouble.contains(who) { 10. } else { 0. };
            }
            let text: String = self.people.iter().map(|(who, rank, [missing, all, again, packets])| {
                format!("sound\t{who}\t{missing}\t{all}\npicture\t{who}\t{who}\t{rank}\t{again}\t{packets}\n")
            }).collect();
            self.spare.read(self.now, &text).replace('\t', " ").replace('\n', "/")
        }

        /// How long until something changes, in seconds, while all is well.
        fn waits(&mut self) -> (f64, String) {
            let (from, before) = (self.now, self.goes(&[], &[]));
            loop {
                let away = self.goes(&[], &[]);
                if away != before || self.now - from > 300_000. {
                    return ((self.now - from) / 1000., away);
                }
            }
        }
    }

    #[test]
    fn a_picture_goes_when_its_sound_breaks_up_and_comes_back_small() {
        let mut call = Call::new(&[("ann", 0)]);
        // As it is with a tenth of the packets lost, when nothing is gained without the picture.
        assert_eq!(call.goes(&[("ann", 0.14)], &["ann"]), "/");
        assert_eq!(call.goes(&[("ann", 0.3)], &["ann"]), "ann/");
        assert_eq!(call.waits(), (6., "/ann".into()));
        // Too early, so it takes twice as long.
        assert_eq!(call.goes(&[("ann", 0.3)], &["ann"]), "ann/ann");
        assert_eq!(call.waits(), (12., "/ann".into()));
        assert_eq!(call.waits(), (30., "/".into()));
        // It was too large then, but small it fits.
        assert_eq!(call.goes(&[("ann", 0.3)], &["ann"]), "ann/");
        assert_eq!(call.waits(), (6., "/ann".into()));
        assert_eq!(call.waits(), (120., "/".into()));
        // It was fine for long.
        call.waits();
        assert_eq!(call.goes(&[("ann", 0.3)], &["ann"]), "ann/");
        assert_eq!(call.waits(), (6., "/ann".into()));
    }

    #[test]
    fn whoever_talks_is_seen_the_longest_and_comes_back_first() {
        let mut call = Call::new(&[("ann", 1), ("ben", 0), ("cat", 0)]);
        for away in ["ben cat/", "ben cat/", "ann ben cat/"] {
            assert_eq!(call.goes(&[("ann", 0.3)], &["ann", "ben"]), away);
        }
        assert_eq!(call.waits(), (6., "ben cat/ann".into()));
        assert_eq!(call.waits(), (6., "/ann ben cat".into()));
    }

    #[test]
    fn someone_elses_bad_line_costs_only_their_picture() {
        let mut call = Call::new(&[("ann", 1), ("ben", 0), ("cat", 0)]);
        assert_eq!(call.goes(&[("ann", 0.3)], &["ann"]), "ann/");
    }

    #[test]
    fn pictures_stay_if_it_does_not_help() {
        let mut call = Call::new(&[("ann", 0)]);
        for away in ["ann/", "ann/", "ann/", "/", "/"] {
            assert_eq!(call.goes(&[("ann", 0.3)], &[]), away);
        }
        // But if it helped, though not all the way, they stay away.
        let mut call = Call::new(&[("ann", 0)]);
        call.goes(&[("ann", 0.6)], &[]);
        for _ in 0..5 {
            assert_eq!(call.goes(&[("ann", 0.2)], &[]), "ann/");
        }
    }

    #[test]
    fn a_new_track_and_nonsense_are_no_loss() {
        let mut spare = Spare::default();
        assert_eq!(spare.read(0., "sound\tann\t900\t1000\npicture\tp\tann\t0\t0\t0"), "\n");
        assert_eq!(spare.read(2_000., "sound\tann\t50\t100\npicture\tp\tann\t0\t0\t0"), "\n");
        assert_eq!(spare.read(4_000., "sound\tann\nhello\n\npicture"), "\n");
    }
}
