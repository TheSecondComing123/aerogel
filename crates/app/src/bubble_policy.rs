//! Selection and positioning without a window or a media connection.
use std::cmp::Reverse;
use std::time::{Duration, Instant};

/// Don't make a thumbnail swap back and forth when people interject.
const HOLD: Duration = Duration::from_millis(750);
pub(crate) const INSET: f32 = 16.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    Compact,
    #[default]
    Comfortable,
    Expanded,
}

impl Mode {
    pub(crate) fn count(self) -> usize {
        match self {
            Self::Compact => 1,
            Self::Comfortable => 2,
            Self::Expanded => 4,
        }
    }

    pub(crate) fn width(self) -> f32 {
        match self {
            Self::Compact => 192.,
            Self::Comfortable | Self::Expanded => 240.,
        }
    }
}

/// Keep enlarged 16:9 tiles when possible, but shrink on a short secondary display.
pub(crate) fn tile_width(mode: Mode, count: usize, gap: f32, footer: f32, room: Option<(f32, f32)>) -> f32 {
    let n = count.max(1) as f32;
    let want = mode.width();
    room.map_or(want, |(width, height)| {
        let by_height = (height - 2. * INSET - footer - gap * (n - 1.)) / n * 16. / 9.;
        want.min(width - 2. * INSET).min(by_height).max(160.)
    })
}

pub(crate) struct Person<'a> {
    pub id: &'a str,
    pub spoke: Option<Instant>,
    pub hand: Option<u64>,
    pub pinned: bool,
}

fn priority(person: &Person) -> (bool, bool, Reverse<Option<u64>>, Option<Instant>) {
    (person.pinned, person.hand.is_some(), Reverse(person.hand), person.spoke)
}

fn replaces(candidate: &Person, current: &Person) -> bool {
    if candidate.pinned != current.pinned {
        return candidate.pinned;
    }
    match (candidate.hand, current.hand) {
        (Some(a), Some(b)) => a < b,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => match (candidate.spoke, current.spoke) {
            (Some(_), None) => true,
            (Some(a), Some(b)) => a.saturating_duration_since(b) >= HOLD,
            _ => false,
        },
    }
}

/// Keep the old slots in place. A pinned guest stays, then hands get the first
/// turn; otherwise a new speaker needs a clear lead to displace a picture.
pub(crate) fn who(mut now: Vec<String>, people: &[Person], mode: Mode) -> Vec<String> {
    let most = mode.count();
    let person = |id: &str| people.iter().find(|p| p.id == id);
    now.retain(|id| person(id).is_some());
    now.truncate(most);
    let mut waiting: Vec<_> = people.iter().filter(|p| !now.iter().any(|id| id == p.id)).collect();
    waiting.sort_by_key(|p| Reverse(priority(p)));
    for candidate in waiting {
        if now.len() < most {
            now.push(candidate.id.into());
        } else if let Some(quietest) = now.iter_mut().min_by_key(|id| person(id).map(priority)) {
            if person(quietest).is_some_and(|p| replaces(candidate, p)) {
                *quietest = candidate.id.into();
            }
        }
    }
    now
}

/// Position the trailing edge without clipping at the leading edge. If the window
/// is larger than the display, at least keep its top/left accessible.
pub(crate) fn keep_axis(start: f32, end: f32, length: f32, at: f32) -> f32 {
    let first = start + length;
    let last = (end - INSET).max(first);
    at.clamp(first, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, spoke: Option<Instant>, hand: Option<u64>) -> Person<'_> {
        Person { id, spoke, hand, pinned: false }
    }

    fn ids(s: &str) -> Vec<String> {
        s.chars().map(|c| c.to_string()).collect()
    }

    #[test]
    fn newcomers_take_the_place_of_the_quietest() {
        let now = Instant::now();
        let at = |n| Some(now + Duration::from_secs(n));
        let quiet = [p("a", None, None), p("b", None, None), p("c", None, None), p("d", None, None), p("e", None, None)];
        assert_eq!(who(vec![], &quiet, Mode::Expanded), ids("abcd"));
        let talking = [p("a", at(3), None), p("b", at(1), None), p("c", at(2), None), p("d", at(4), None), p("e", at(5), None)];
        let visible = who(ids("abcd"), &talking, Mode::Expanded);
        assert_eq!(visible, ids("aecd"));
        assert_eq!(who(visible, &talking, Mode::Expanded), ids("aecd"));
        let fewer = [p("a", at(3), None), p("b", at(1), None), p("d", at(4), None), p("e", at(5), None)];
        assert_eq!(who(ids("aecd"), &fewer, Mode::Expanded), ids("aedb"));
    }

    #[test]
    fn interjections_do_not_churn_the_stack() {
        let start = Instant::now();
        let at = |ms| Some(start + Duration::from_millis(ms));
        let people = [p("a", at(1000), None), p("b", at(1100), None), p("c", at(1200), None), p("d", at(1300), None), p("e", at(1500), None)];
        assert_eq!(who(ids("abcd"), &people, Mode::Expanded), ids("abcd"));
        let active = [p("a", at(1000), None), p("b", at(1100), None), p("c", at(1200), None), p("d", at(1300), None), p("e", at(1800), None)];
        assert_eq!(who(ids("abcd"), &active, Mode::Expanded), ids("ebcd"));
    }

    #[test]
    fn hands_get_a_slot_even_without_a_camera_or_voice() {
        let start = Instant::now();
        let people = [p("a", Some(start), None), p("b", Some(start), None), p("c", Some(start), None), p("d", Some(start), None), p("e", None, Some(100))];
        let visible = who(ids("abcd"), &people, Mode::Expanded);
        assert_eq!(visible, ids("ebcd"));
        let later = [p("a", Some(start + Duration::from_secs(60)), None), p("b", Some(start), None), p("c", Some(start), None), p("d", Some(start), None), p("e", None, Some(100))];
        assert_eq!(who(visible, &later, Mode::Expanded), ids("eacd"));
    }

    #[test]
    fn earliest_four_raised_hands_keep_their_slots() {
        let people = [p("a", None, Some(40)), p("b", None, Some(10)), p("c", None, Some(30)), p("d", None, Some(20)), p("e", None, Some(50)), p("f", None, Some(5))];
        assert_eq!(who(ids("abcd"), &people, Mode::Expanded), ids("fbcd"));
    }

    #[test]
    fn changing_mode_and_pinning_preserve_the_guests_that_matter() {
        let now = Instant::now();
        let mut people = [p("a", None, None), p("b", Some(now), None), p("c", None, Some(10)), p("d", None, None)];
        people[3].pinned = true;
        // Even a pin in a discarded slot must survive switching to one picture.
        assert_eq!(who(ids("abcd"), &people, Mode::Compact), ids("d"));
        assert_eq!(who(ids("d"), &people, Mode::Comfortable), ids("dc"));
        people[3].pinned = false;
        assert_eq!(who(ids("dc"), &people, Mode::Compact), ids("c"));
    }

    #[test]
    fn larger_tiles_and_short_display_fit() {
        assert_eq!(Mode::default(), Mode::Comfortable);
        assert_eq!(Mode::default().width(), 240.);
        assert_eq!(Mode::default().count(), 2);
        assert_eq!(tile_width(Mode::Expanded, 4, 1., 36., Some((1280., 800.))), 240.);
        let small = tile_width(Mode::Expanded, 4, 1., 36., Some((1280., 500.)));
        assert!(small < 240.);
        assert!(small * 9. / 16. * 4. + 3. + 36. + 2. * INSET <= 500.01);
    }

    #[test]
    fn growing_stack_stays_on_screen() {
        for start in [-1440., 24., 800.] {
            for available in [440., 600., 1000.] {
                for height in [122., 212., 302., 410.] {
                    let end = start + available;
                    for at in [-3000., start - 16., start + 160., end - 16., end + 500.] {
                        let trailing = keep_axis(start, end, height, at);
                        assert!(trailing - height >= start);
                        assert!(trailing <= end);
                    }
                }
            }
        }
        assert_eq!(keep_axis(24., 624., 400., 160.), 424.);
        assert_eq!(keep_axis(-800., 0., 160., -30.), -30.);
        assert_eq!(keep_axis(24., 624., 122., 608.), 608.);
    }
}
