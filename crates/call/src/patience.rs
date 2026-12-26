//! What gets lost on the way is sent again, but by then it has often been played past. For someone
//! whose sound has gaps we wait a little longer before playing what they send. web/src/lib/patience.ts does the same.
use std::time::{Duration, Instant};

use livekit::prelude::RemoteParticipant;
use livekit::track::{RemoteAudioTrack, RemoteTrack};
use livekit::webrtc::stats::RtcStats;

const EVERY: Duration = Duration::from_secs(2);
/// The share of a stretch of sound that may be missing.
const FINE: f64 = 0.01;
/// How long it lasts. Whoever lost some will lose more.
const HOLDS: Duration = Duration::from_secs(120);
/// With less, what is sent again still came too late, measured with 5% lost and 50 ms there and back.
const WAIT: f64 = 0.15;
/// For each further try. The bad line may be theirs, whose trip we can't know.
const AGAIN: f64 = 0.1;
/// Longer than this people talk over each other.
const MOST: f64 = 0.4;

#[derive(Default)]
struct Patience {
    /// Samples missing and in all, so far.
    before: Option<(u64, u64)>,
    until: Option<Instant>,
    /// How often what is lost may be sent again.
    tries: u32,
    delay: f64,
}

impl Patience {
    /// How long to wait, in seconds, or None for as long as WebRTC thinks best.
    fn next(&mut self, heard: (u64, u64), trip: f64, now: Instant) -> Option<f64> {
        let before = self.before.replace(heard).unwrap_or(heard);
        let (missing, all) = if heard.0 >= before.0 && heard.1 >= before.1 {
            (heard.0 - before.0, heard.1 - before.1)
        } else {
            (0, 0)
        };
        if all > 0 && missing as f64 > all as f64 * FINE {
            // If we waited already it takes another try.
            self.tries = if self.until.is_some_and(|until| now < until) { self.tries + 1 } else { 1 };
            self.until = Some(now + HOLDS);
        }
        self.delay = (WAIT + trip + AGAIN * self.tries.saturating_sub(1) as f64).min(MOST);
        self.until.filter(|until| now < *until).map(|_| self.delay)
    }

    /// A failed stats read is neither silence nor a network symptom. Let the hold still expire.
    fn gap(&mut self, now: Instant) -> Option<f64> {
        self.before = None;
        self.until.filter(|until| now < *until).map(|_| self.delay)
    }
}

/// Goes on for as long as `track`, their microphone, does.
pub async fn wait(who: RemoteParticipant, track: RemoteAudioTrack) {
    let mut patience = Patience::default();
    let mut id = String::new();
    loop {
        tokio::time::sleep(EVERY).await;
        let now = Instant::now();
        let stats = track.get_stats().await.unwrap_or_default();
        let audio = stats.iter().find_map(|stat| match stat {
            RtcStats::InboundRtp(audio) if audio.stream.kind == "audio" => Some(audio),
            _ => None,
        });
        let delay = if let Some(audio) = audio {
            if id != audio.rtc.id {
                id.clone_from(&audio.rtc.id);
                patience.before = None;
            }
            let selected = stats.iter().find_map(|stat| match stat {
                RtcStats::Transport(t) if t.rtc.id == audio.stream.transport_id => Some(&t.transport.selected_candidate_pair_id),
                _ => None,
            });
            let trip = stats.iter().find_map(|stat| match stat {
                RtcStats::CandidatePair(pair) if Some(&pair.rtc.id) == selected => Some(pair.candidate_pair.current_round_trip_time),
                _ => None,
            }).unwrap_or(0.);
            let got = &audio.inbound;
            let heard = (got.concealed_samples.saturating_sub(got.silent_concealed_samples), got.total_samples_received);
            patience.next(heard, trip, now)
        } else {
            patience.gap(now)
        };
        set(&who, delay);
    }
}

/// Pictures too: they freeze less, and lips stay with the words.
pub fn set(who: &RemoteParticipant, delay: Option<f64>) {
    for publication in who.track_publications().values() {
        match publication.track() {
            Some(RemoteTrack::Audio(track)) => track.set_minimum_delay(delay),
            Some(RemoteTrack::Video(track)) => track.set_minimum_delay(delay),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_read_expires_the_hold_and_counter_resets_are_not_loss() {
        let mut patience = Patience::default();
        let start = Instant::now();
        assert_eq!(patience.next((300, 10_000), 0.05, start), None);
        assert_eq!(patience.next((400, 100), 0.05, start), None);
        assert_eq!(patience.next((5_000, 48_000), 0.05, start), Some(0.2));
        assert_eq!(patience.gap(start + Duration::from_secs(4)), Some(0.2));
        assert_eq!(patience.gap(start + HOLDS), None);
    }

    #[test]
    fn sound_with_gaps_is_waited_for() {
        let cases: Vec<Vec<(u64, u64, u64, u64, Option<u64>)>> = serde_json::from_value(
            serde_json::from_str::<serde_json::Value>(include_str!("../../../contracts/call.json")).unwrap()["patience"].clone(),
        ).unwrap();
        for run in cases {
            let mut patience = Patience::default();
            let start = Instant::now();
            for (missing, all, trip, ms, want) in run {
                let got = patience.next((missing, all), trip as f64 / 1000., start + Duration::from_millis(ms));
                assert_eq!(got.map(|delay| (delay * 1000.).round() as u64), want, "{missing} {all} {trip} {ms}");
            }
        }
    }
}
