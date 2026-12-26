//! Looks at how much of the sound arrives, and which pictures to do without, or have small, for its sake. The rule is
//! crates/rules/src/spare.rs, which the site has too.
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::future::join_all;
use livekit::prelude::*;
use livekit::webrtc::stats::RtcStats;
use rules::spare::{EVERY, Picture, Plan, Sound, Spare};
use tokio::sync::mpsc::UnboundedSender;

enum Heard {
    Sound(Sound),
    Picture(Picture),
}

/// Says which when that changes, until nobody asks.
pub async fn watch(room: Arc<Room>, tell: UnboundedSender<Plan>) {
    let mut spare = Spare::default();
    let (start, mut talks, mut told) = (Instant::now(), String::new(), Plan::default());
    while !tell.is_closed() {
        tokio::time::sleep(Duration::from_millis(EVERY as u64)).await;
        let people: Vec<_> = room.remote_participants().into_values().collect();
        if let Some(person) = people.iter().find(|person| person.is_speaking()) {
            talks = person.identity().to_string();
        }
        let tracks = people.iter().flat_map(|person| {
            let who = person.identity().to_string();
            person.track_publications().into_values().map(move |publication| (who.clone(), publication))
        });
        let (mut sounds, mut pictures) = (vec![], vec![]);
        for heard in join_all(tracks.map(|(who, publication)| hear(who, publication, &talks))).await.into_iter().flatten() {
            match heard {
                Heard::Sound(sound) => sounds.push(sound),
                Heard::Picture(picture) => pictures.push(picture),
            }
        }
        let plan = spare.next(start.elapsed().as_millis() as f64, &sounds, &pictures);
        if plan != told {
            tell.send(plan.clone()).ok();
            told = plan;
        }
    }
}

async fn hear(who: String, publication: RemoteTrackPublication, talks: &str) -> Option<Heard> {
    let rank = match publication.source() {
        TrackSource::Microphone | TrackSource::Camera => (who == talks) as u8,
        TrackSource::Screenshare => 2,
        _ => return None,
    };
    let track = publication.track()?;
    let stats = track.get_stats().await.unwrap_or_default();
    let got = stats.iter().find_map(|stat| match stat {
        RtcStats::InboundRtp(got) => Some((&got.inbound, got.received.packets_received)),
        _ => None,
    });
    if publication.kind() == TrackKind::Audio {
        let (got, _) = got?;
        return Some(Heard::Sound(Sound {
            who,
            missing: got.concealed_samples.saturating_sub(got.silent_concealed_samples) as f64,
            all: got.total_samples_received as f64,
        }));
    }
    let (again, packets) = got.map_or((0, 0), |(got, packets)| (got.nack_count, packets));
    Some(Heard::Picture(Picture { id: publication.sid().to_string(), who, rank, again: again as f64, packets: packets as f64 }))
}
