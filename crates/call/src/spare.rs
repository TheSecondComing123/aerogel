//! Looks at how much of the sound arrives, and which pictures to do without, or have small, for its sake: others' when
//! it's what we hear, ours when it's what they hear of us. The rule is crates/rules/src/spare.rs, which the site has too.
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use livekit::prelude::*;
use livekit::webrtc::stats::{InboundRtpStats, RtcStats};
use rules::spare::{EVERY, Picture, Plan, Sound, Spare};
use tokio::sync::mpsc::UnboundedSender;

/// How long nothing of a camera comes before it has stopped, in ms. It may be held back over there. As on the site.
const STOPPED: f64 = 2_000.;
/// WebRTC asks the server every 2.5 s whether it is still there. When nothing has come for this long, in ms, not even
/// the answer, the way is gone. It says so itself only after twice as long. As on the site.
const SILENT: f64 = 3_000.;
/// Something comes all the time if it does this often, in ms.
const STEADY: f64 = 1_200.;

/// Tells once when nothing comes from the server anymore.
#[derive(Default)]
struct Quiet {
    much: u64,
    since: Option<f64>,
    /// How many times in a row something came soon after the last.
    steady: u32,
}

impl Quiet {
    fn lost(&mut self, now: f64, much: u64) -> bool {
        if much != self.much {
            let soon = self.since.is_some_and(|since| now - since < STEADY);
            *self = Quiet { much, since: Some(now), steady: if soon { self.steady + 1 } else { 0 } };
        }
        // With nothing but those answers, one may get lost.
        let patience = if self.steady > 4 { SILENT } else { 2. * SILENT };
        let lost = much > 0 && self.since.is_some_and(|since| now - since > patience);
        if lost {
            self.since = None;
        }
        lost
    }
}

/// Says which, and which cameras stopped, when that changes, until nobody asks.
pub async fn watch(room: Arc<Room>, tell: UnboundedSender<(Plan, Vec<String>)>) {
    let (mut spare, mut ours) = (Spare::default(), Ours::default());
    let (start, mut talks, mut told) = (Instant::now(), String::new(), <(Plan, Vec<String>)>::default());
    // How much of each camera has come, and when that last grew.
    let mut came = HashMap::<String, (u64, f64)>::new();
    let mut quiet = Quiet::default();
    while !tell.is_closed() {
        tokio::time::sleep(Duration::from_millis(EVERY as u64)).await;
        let Ok(stats) = room.get_stats().await else { continue };
        let now = start.elapsed().as_millis() as f64;
        let much = stats.subscriber_stats.iter().map(|stat| match stat {
            RtcStats::CandidatePair(pair) => pair.candidate_pair.bytes_received + pair.candidate_pair.responses_received,
            _ => 0,
        }).sum();
        if quiet.lost(now, much) {
            room.lost();
        }
        let got: HashMap<_, _> = stats.subscriber_stats.iter().filter_map(|stat| match stat {
            RtcStats::InboundRtp(got) => Some((got.inbound.track_identifier.as_str(), got)),
            _ => None,
        }).collect();
        let people: Vec<_> = room.remote_participants().into_values().collect();
        if let Some(person) = people.iter().find(|person| person.is_speaking()) {
            talks = person.identity().to_string();
        }
        let (mut sounds, mut pictures) = (vec![], vec![]);
        let mut stopped = vec![];
        for person in people {
            let who = person.identity().to_string();
            for publication in person.track_publications().into_values() {
                let Some(track) = publication.track() else { continue };
                let got = got.get(track.rtc_track().id().as_str()).copied();
                match publication.source() {
                    TrackSource::Microphone => sounds.extend(got.map(|got| sound(who.clone(), got))),
                    TrackSource::Camera => {
                        pictures.push(picture(&publication, who.clone(), (who == talks) as u8, got));
                        let (id, frames) = (publication.sid().to_string(), got.map_or(0, |got| got.inbound.frames_received));
                        // One we don't ask for as it isn't on show hasn't stopped.
                        let hidden = publication.is_muted() || !publication.is_enabled() && !told.0.away.contains(&id);
                        let last = came.entry(id.clone()).or_insert((frames, now));
                        if hidden || frames == 0 || frames != last.0 {
                            *last = (frames, now);
                        } else if now - last.1 >= STOPPED {
                            stopped.push(id);
                        }
                    }
                    TrackSource::Screenshare => pictures.push(picture(&publication, who.clone(), 2, got)),
                    _ => {}
                }
            }
        }
        let line = got.values().map(|got| got.inbound.bytes_received + got.inbound.header_bytes_received).sum::<u64>();
        let mut plan = spare.next(now, Some(line as f64), &sounds, &pictures);
        plan.away.extend(ours.hold(now, &room, &stats.publisher_stats));
        // They come in any order.
        stopped.sort();
        let news = (plan, stopped);
        if news != told {
            tell.send(news.clone()).ok();
            told = news;
        }
    }
}

fn sound(who: String, got: &InboundRtpStats) -> Sound {
    let missing = got.inbound.concealed_samples.saturating_sub(got.inbound.silent_concealed_samples) as f64;
    // 20 ms in each.
    let arrived = got.received.packets_received as f64 * 960.;
    Sound { who, missing, all: got.inbound.total_samples_received as f64, sign: (arrived, got.inbound.jitter_buffer_emitted_count as f64) }
}

fn picture(publication: &RemoteTrackPublication, who: String, rank: u8, got: Option<&InboundRtpStats>) -> Picture {
    let (again, packets, frames) = got.map_or((0, 0, 0), |got| (got.inbound.nack_count, got.received.packets_received, got.inbound.frames_decoded));
    Picture { id: publication.sid().to_string(), who, rank, again: again as f64, packets: packets as f64, frames: frames as f64, slow: false }
}

/// Holds our own pictures back while our voice breaks up on its way out.
#[derive(Default)]
struct Ours {
    spare: Spare,
    held: bool,
    /// When we last heard how each arrives, and how much of all of it was lost.
    reports: HashMap<String, i64>,
    lost: f64,
    all: f64,
}

impl Ours {
    /// Which of them don't go out at all.
    fn hold(&mut self, now: f64, room: &Room, stats: &[RtcStats]) -> Vec<String> {
        let sign = stats.iter().find_map(|stat| match stat {
            RtcStats::OutboundRtp(stat) if stat.stream.kind == "audio" => {
                let again = stat.outbound.retransmitted_packets_sent;
                Some((again as f64, stat.sent.packets_sent.saturating_sub(again) as f64))
            }
            _ => None,
        }).unwrap_or_default();
        for stat in stats {
            let RtcStats::RemoteInboundRtp(stat) = stat else { continue };
            if self.reports.insert(stat.rtc.id.clone(), stat.rtc.timestamp) == Some(stat.rtc.timestamp) {
                continue;
            }
            // The large sizes of our camera get lost first, and are heard of the soonest. Held back they only tell what
            // was before.
            if !self.held || stat.stream.kind == "audio" {
                (self.lost, self.all) = (self.lost + stat.remote_inbound.fraction_lost, self.all + 1.);
            }
        }
        let tracks: Vec<_> = room.local_participant().track_publications().into_values()
            .filter_map(|publication| match publication.track()? {
                LocalTrack::Video(track) => Some((publication.sid().to_string(), publication.source(), track)),
                _ => None,
            })
            .collect();
        let pictures: Vec<_> = tracks.iter().map(|(id, source, _)| Picture {
            id: id.clone(), who: "us".into(), rank: (*source == TrackSource::Screenshare) as u8, again: 0., packets: 0., frames: 0., slow: false,
        }).collect();
        let plan = self.spare.next(now, None, &[Sound { who: "us".into(), missing: self.lost, all: self.all, sign }], &pictures);
        self.held = plan != Plan::default();
        for (id, _, track) in tracks {
            let most = [&plan.away, &plan.small, &plan.middle].iter().position(|ids| ids.contains(&id));
            if let Err(e) = track.set_most(most.map_or(i32::MAX, |most| most as i32)) {
                eprintln!("hold back our picture: {e}");
            }
        }
        plan.away
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_line_is_lost_once_until_something_comes_again() {
        let mut quiet = Quiet::default();
        assert!(!quiet.lost(0., 0) && !quiet.lost(9_000., 0), "nothing has come yet");
        assert!(!quiet.lost(10_000., 5));
        assert!(!quiet.lost(15_900., 5), "with only an answer now and then, one may get lost");
        assert!(quiet.lost(16_100., 5));
        assert!(!quiet.lost(23_000., 5), "it is already being looked for");
        for tick in 0..8 {
            assert!(!quiet.lost(24_000. + tick as f64 * 500., 6 + tick));
        }
        assert!(!quiet.lost(30_400., 13));
        assert!(quiet.lost(30_600., 13));
    }
}
