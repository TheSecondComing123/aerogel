//! What gets lost on the way is sent again, but by then it has often been played past. For someone
//! whose sound has gaps we wait a little longer before playing what they send. web/src/lib/patience.ts does the same.
use std::time::{Duration, Instant};

#[path = "patience_owner.rs"]
mod owner;
use owner::{Mic, Override, Slots};
use tokio::sync::mpsc;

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

fn set_delay(track: RemoteTrack, delay: Option<f64>) {
    match track {
        RemoteTrack::Audio(track) => track.set_minimum_delay(delay),
        RemoteTrack::Video(track) => track.set_minimum_delay(delay),
    }
}

fn set_all(who: &RemoteParticipant, delay: Option<f64>, departing: Option<&Mic>) {
    for publication in who.track_publications().values() {
        if delay.is_some() && !publication.is_desired() { continue; }
        if let Some(track) = publication.track() {
            // The SDK emits Unsubscribed before clearing its publication.
            // Restore surviving tracks, not the departing microphone.
            if let (Some(departing),RemoteTrack::Audio(audio))=(departing,&track) {
                if &key(audio)==departing { continue; }
            }
            set_delay(track, delay);
        }
    }
}

fn key(track: &RemoteAudioTrack) -> Mic {
    Mic { publication: track.sid().to_string(), rtc: track.rtc_track().id() }
}

fn still_subscribed(who: &RemoteParticipant, mic: &Mic) -> bool {
    who.track_publications().values().any(|publication| {
        publication.is_desired() &&
            matches!(publication.track(),Some(RemoteTrack::Audio(track)) if &key(&track)==mic)
    })
}

struct Owner {
    who: RemoteParticipant,
    override_state: Override,
    task: tokio::task::AbortHandle,
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.task.abort();
        // Media setters run only in the call event loop. Queued updates
        // from a stopped task cannot race this default restore.
        self.override_state.restore(|delay|set_all(&self.who,delay,None));
    }
}

enum Report {
    Delay(Option<f64>),
    Ended,
}

pub struct Update {
    participant: String,
    generation: u64,
    report: Report,
}

pub struct Sessions {
    owners: Slots<Owner>,
    tx: mpsc::UnboundedSender<Update>,
    rx: mpsc::UnboundedReceiver<Update>,
}

impl Default for Sessions {
    fn default() -> Self {
        let (tx,rx)=mpsc::unbounded_channel();
        Self { owners:Slots::default(), tx, rx }
    }
}

impl Sessions {
    pub fn start(&mut self, who: RemoteParticipant, track: RemoteAudioTrack) {
        let participant=who.sid().to_string();
        let mic=key(&track);
        if !still_subscribed(&who,&mic) { return; }
        if self.owners.is_mic(&participant,&mic) {
            self.subscribed(&who,RemoteTrack::Audio(track));
            return;
        }
        let report_for=participant.clone();
        let tx=self.tx.clone();
        self.owners.replace(participant,mic,|generation| {
            // A reused SDK receiver may carry a previous track's floor.
            track.set_minimum_delay(None);
            let task=tokio::spawn(wait(track,report_for,generation,tx)).abort_handle();
            Owner { who,override_state:Override::default(),task }
        });
    }

    pub fn subscribed(&self, who: &RemoteParticipant, track: RemoteTrack) {
        // A queued Subscribed event could refer to an already removed or
        // replaced publication. Do not write to its old stream.
        if !who.track_publications().values().any(|publication|
            publication.is_desired() && publication.track().is_some_and(|current|
                current.sid()==track.sid() && current.rtc_track().id()==track.rtc_track().id())) {
            return;
        }
        // On resubscription apply the current participant's floor, or default.
        // No detached receiver is retained for later asynchronous reset.
        let delay=self.owners.get(who.sid().as_str()).and_then(|owner|owner.override_state.delay());
        set_delay(track,delay);
    }

    pub fn stop_mic(&mut self, who: &RemoteParticipant, track: &RemoteAudioTrack) {
        let departing=key(track);
        if let Some(mut owner)=self.owners.take_mic(who.sid().as_str(),&departing) {
            owner.override_state.restore(|delay|set_all(&owner.who,delay,Some(&departing)));
            // Drop cancels stats; it cannot restore twice.
        }
    }

    pub fn left(&mut self, who: &RemoteParticipant) {
        self.owners.stop_participant(who.sid().as_str());
    }

    pub fn clear(&mut self) { self.owners.clear(); }

    pub async fn next_report(&mut self) -> Option<Update> {
        self.rx.recv().await
    }

    pub fn apply(&mut self, update: Update) {
        let Update { participant,generation,report }=update;
        match report {
            Report::Delay(delay) => {
                if let Some((mic,owner))=self.owners.get_current(&participant,generation) {
                    // The SDK can already have cleared a publication while
                    // its Unsubscribed event is queued. Never apply that
                    // microphone's result to the surviving tracks in that case.
                    if still_subscribed(&owner.who,mic) {
                        owner.override_state.update(delay,|delay|set_all(&owner.who,delay,None));
                    } else {
                        self.owners.stop_generation(&participant,generation);
                    }
                }
            }
            Report::Ended => self.owners.stop_generation(&participant,generation),
        }
    }
}

/// Statistics only: this task never changes playout delay directly or retains
/// the participant. The call loop accepts results only for the current owner.
async fn wait(track: RemoteAudioTrack, participant: String, generation: u64, tx: mpsc::UnboundedSender<Update>) {
    let mut patience = Patience::default();
    loop {
        tokio::time::sleep(EVERY).await;
        let Ok(stats) = track.get_stats().await else {
            tx.send(Update { participant,generation,report:Report::Ended }).ok();
            return;
        };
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
        if tx.send(Update { participant:participant.clone(),generation,report:Report::Delay(delay) }).is_err() { return; }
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
