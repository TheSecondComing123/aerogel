//! What gets lost on the way is sent again, but by then it has often been played past. For someone
//! whose sound has gaps we wait a little longer before playing what they send. web/src/lib/patience.ts does the same.
use std::time::{Duration, Instant};

use livekit::prelude::RemoteParticipant;
use livekit::track::{RemoteAudioTrack, RemoteTrack};
use livekit::webrtc::stats::RtcStats;

const EVERY: Duration = Duration::from_secs(4);
/// The share of a stretch of sound that may be missing.
const FINE: f64 = 0.01;
/// How long it lasts. Whoever lost some will lose more.
const HOLDS: Duration = Duration::from_secs(120);
/// With less, what is sent again still came too late, measured with 5% lost and 50 ms there and back.
const WAIT: f64 = 0.15;
/// Longer than this people talk over each other.
const MOST: f64 = 0.4;

#[derive(Default)]
struct Patience {
    /// Samples missing and in all, so far.
    before: Option<(u64, u64)>,
    until: Option<Instant>,
}

impl Patience {
    /// How long to wait, in seconds, or None for as long as WebRTC thinks best.
    fn next(&mut self, heard: (u64, u64), trip: f64, now: Instant) -> Option<f64> {
        let before = self.before.replace(heard).unwrap_or(heard);
        let (missing, all) = (heard.0.saturating_sub(before.0), heard.1.saturating_sub(before.1));
        if missing as f64 > all as f64 * FINE {
            self.until = Some(now + HOLDS);
        }
        self.until.filter(|until| now < *until).map(|_| (WAIT + trip).min(MOST))
    }
}

/// Goes on for as long as `track`, their microphone, does.
pub async fn wait(who: RemoteParticipant, track: RemoteAudioTrack) {
    let mut patience = Patience::default();
    loop {
        tokio::time::sleep(EVERY).await;
        let Ok(stats) = track.get_stats().await else { return };
        let (mut heard, mut trip) = ((0, 0), 0.);
        for stat in stats {
            match stat {
                RtcStats::InboundRtp(stat) => {
                    let got = stat.inbound;
                    heard = (got.concealed_samples.saturating_sub(got.silent_concealed_samples), got.total_samples_received);
                }
                RtcStats::CandidatePair(pair) if pair.candidate_pair.nominated => trip = pair.candidate_pair.current_round_trip_time,
                _ => {}
            }
        }
        let delay = patience.next(heard, trip, Instant::now());
        // Pictures too: they freeze less, and lips stay with the words.
        for publication in who.track_publications().values() {
            match publication.track() {
                Some(RemoteTrack::Audio(track)) => track.set_minimum_delay(delay),
                Some(RemoteTrack::Video(track)) => track.set_minimum_delay(delay),
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
