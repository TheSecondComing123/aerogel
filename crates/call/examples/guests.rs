// Headless fake guests for tile tests: each joins the room and publishes a moving test
// pattern over H.264. With --talk they also take turns talking for 1 s, more or less; run whatever
// listens with AEROGEL_NO_AUDIO=1 or it is audible. --talk=4000 makes it 4 s.
// With --words each also sends what it "said" as text when its turn ends, as a Mac that writes it down would.
// --key=<key> encrypts everything, for calls with a browser in them.
// Usage: cargo run -p call --release --example guests -- <count> [width height] [room] [prefix] [--talk[=ms]] [--words] [--key=<key>] [--hand] [--draw] [--yes[=ms]]
// With --draw they draw something that stays on every screen that is shared.
// With --yes they all let themselves be recorded, or take it back after that many ms.
// Identities are <prefix>-<i>, guest by default; a second process needs another prefix.
// AEROGEL_FAKE_PEOPLE=<folder of .y4m clips> shows those instead of the pattern, one per guest by name order, at their own size.
// Width 0 joins with no camera and prints when others publish, mute or unmute a track.
// Guests never open an audio device, so nothing here makes sound.
// With the default prefix, names come from a fixed list so labels look like a real call;
// otherwise the name is the identity.
// Ctrl-C (SIGINT) leaves the room properly, so the others see the guests go at once.
use std::time::Duration;

use livekit::data_stream::api::StreamReader;
use livekit::e2ee::key_provider::{KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::options::{TrackPublishOptions, VideoCodec};
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
use livekit::webrtc::video_frame::{I420Buffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::{RtcVideoSource, VideoResolution};
use livekit_api::access_token::{AccessToken, VideoGrants};

#[path = "../src/vowel.rs"]
mod vowel;

const NAMES: [&str; 9] = [
    "Maya", "Theo", "Priya", "Jonas", "Ines", "Kofi", "Lena", "Noor", "Robin",
];

/// As `call::Phrase` goes over the wire.
const SAID: [&str; 4] = [
    r#"{"text":"we cut the picture too often, four seconds feels calmer."}"#,
    r#"{"text":"can you send me the link again?"}"#,
    r#"{"text":"let's move the review to thursday so korea can make it.","unsure":[7]}"#,
    r#"{"text":"the server only knows how many people are waiting, never their names."}"#,
];

#[tokio::main]
async fn main() {
    let (flags, args): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|arg| arg.starts_with("--"));
    let talk = flags.iter().find_map(|flag| flag.strip_prefix("--talk"));
    let words = flags.iter().any(|flag| flag == "--words");
    let key = flags.iter().find_map(|flag| flag.strip_prefix("--key=")).map(str::to_string);
    let hand = flags.iter().any(|flag| flag == "--hand");
    let draw = flags.iter().any(|flag| flag == "--draw");
    let yes = flags.iter().find_map(|flag| flag.strip_prefix("--yes")).map(|ms| ms.strip_prefix('=').map(|ms| ms.parse().unwrap()));
    let turn = talk.map(|ms| ms.strip_prefix('=').map_or(1000, |ms| ms.parse().unwrap()));
    let count: usize = args.first().map_or(1, |n| n.parse().unwrap());
    let width: u32 = args.get(1).map_or(640, |n| n.parse().unwrap());
    let height: u32 = args.get(2).map_or(360, |n| n.parse().unwrap());
    let room = args.get(3).cloned().unwrap_or_else(|| "spike".into());
    let prefix = args.get(4).map_or("guest", String::as_str);

    let (quit, quitting) = tokio::sync::watch::channel(());
    let mut guests = Vec::new();
    for i in 0..count {
        guests.push(tokio::spawn(guest(
            format!("{prefix}-{i}"),
            room.clone(),
            width,
            height,
            i,
            quitting.clone(),
            turn.map(|turn| (count, turn, words)),
            key.clone(),
            hand,
            draw,
            yes,
        )));
    }
    tokio::spawn(async move {
        tokio::signal::ctrl_c().await.ok();
        quit.send(()).ok();
    });
    for guest in guests {
        guest.await.unwrap();
    }
}

async fn guest(
    identity: String,
    room: String,
    width: u32,
    height: u32,
    seed: usize,
    mut quit: tokio::sync::watch::Receiver<()>,
    talkers: Option<(usize, usize, bool)>,
    key: Option<String>,
    hand: bool,
    draw: bool,
    yes: Option<Option<u64>>,
) {
    let token = AccessToken::with_api_key("devkey", "secret")
        .with_identity(&identity)
        .with_name(if identity.starts_with("guest-") {
            NAMES[seed % NAMES.len()]
        } else {
            &identity
        })
        .with_grants(VideoGrants {
            room_join: true,
            room,
            ..Default::default()
        })
        .to_jwt()
        .unwrap();
    let url = std::env::var("AEROGEL_URL").unwrap_or_else(|_| "ws://localhost:7880".into());
    let mut options = RoomOptions::default();
    options.encryption = key.map(|key| E2eeOptions {
        encryption_type: EncryptionType::Gcm,
        key_provider: KeyProvider::with_shared_key(KeyProviderOptions::default(), key.into_bytes()),
    });
    let (room, mut events) = Room::connect(&url, &token, options)
        .await
        .expect("connect");
    if hand {
        let us = room.local_participant();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1000 + 700 * seed as u64)).await;
            let up = format!("up {}", std::time::UNIX_EPOCH.elapsed().unwrap().as_millis());
            // For whoever comes later. Real ones wait to be asked.
            loop {
                us.send_text(&up, livekit::data_stream::api::SendTextOptions::new_with_topic("sign")).await.ok();
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
    if draw {
        let us = room.local_participant();
        let mut events = room.subscribe();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                let RoomEvent::TrackPublished { participant, publication } = event else { continue };
                if publication.source() != TrackSource::Screenshare {
                    continue;
                }
                tokio::time::sleep(Duration::from_secs(4)).await;
                let y = 3000 + 2500 * seed;
                let (tool, points) = [("arrow", format!("2000,{y} 6000,{}", y + 900)), ("pen", format!("2000,{y} 3000,{} 4000,{y} 5000,{} 6000,{y}", y + 900, y + 900))][seed % 2].clone();
                let what = [("on", participant.identity().to_string()), ("line", "1".into()), ("tool", tool.into()), ("color", seed.to_string()), ("thick", "1".into()), ("keep", "1".into())];
                let options = livekit::data_stream::api::SendTextOptions::new_with_topic("draw").with_attributes(what.map(|(name, value)| (name.to_string(), value)).into());
                us.send_text(&points, options).await.ok();
            }
        });
    }
    if let Some(until) = yes {
        let us = room.local_participant();
        let mut events = room.subscribe();
        tokio::spawn(async move {
            let mut since = None;
            while let Some(event) = events.recv().await {
                let RoomEvent::TextStreamOpened { reader, topic, .. } = event else { continue };
                if topic != "rec" {
                    continue;
                }
                let Some(reader) = reader.take() else { continue };
                let text = reader.read_all().await.unwrap_or_default();
                let Some(n) = text.strip_prefix("ask ").and_then(|ask| ask.split(' ').next()) else {
                    println!("{} hears {text}", us.identity());
                    continue;
                };
                let since = *since.get_or_insert_with(std::time::Instant::now);
                let yes = until.is_none_or(|until| since.elapsed() < Duration::from_millis(until));
                let answer = format!("{} {n} {}", if yes { "yes" } else { "no" }, us.identity());
                us.send_text(&answer, livekit::data_stream::api::SendTextOptions::new_with_topic("rec")).await.ok();
            }
        });
    }
    if width == 0 {
        loop {
            tokio::select! {
                Some(event) = events.recv() => match event {
                    RoomEvent::TrackPublished { participant, publication } => println!(
                        "{} {:?} published muted {}",
                        participant.identity(), publication.source(), publication.is_muted()
                    ),
                    RoomEvent::TrackMuted { participant, publication } => {
                        println!("{} {:?} muted", participant.identity(), publication.source())
                    }
                    RoomEvent::TrackUnmuted { participant, publication } => {
                        println!("{} {:?} unmuted", participant.identity(), publication.source())
                    }
                    RoomEvent::ParticipantDisconnected(participant) => {
                        println!("{} left", participant.identity())
                    }
                    _ => {}
                },
                _ = quit.changed() => break,
            }
        }
        room.close().await.ok();
        return;
    }
    let clip = std::env::var_os("AEROGEL_FAKE_PEOPLE").map(|folder| {
        let mut clips: Vec<_> = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()).collect();
        clips.sort();
        std::fs::read(&clips[seed % clips.len()]).unwrap()
    });
    let head = clip.as_ref().map(|clip| clip.iter().position(|&byte| byte == b'\n').unwrap());
    let (width, height) = match (&clip, head) {
        (Some(clip), Some(head)) => {
            let size = |letter| std::str::from_utf8(&clip[..head]).unwrap().split(' ').find_map(|part| part.strip_prefix(letter)).unwrap().parse().unwrap();
            (size('W'), size('H'))
        }
        _ => (width, height),
    };
    let source = NativeVideoSource::new(VideoResolution { width, height }, false);
    let track =
        LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(source.clone()));
    let options = TrackPublishOptions {
        source: TrackSource::Camera,
        video_codec: VideoCodec::H264,
        simulcast: false,
        ..Default::default()
    };
    room.local_participant()
        .publish_track(LocalTrack::Video(track), options)
        .await
        .expect("publish");

    if let Some((count, turn, words)) = talkers {
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48000, 1, 100);
        let track =
            LocalAudioTrack::create_audio_track("mic", RtcAudioSource::Native(source.clone()));
        let options = TrackPublishOptions {
            source: TrackSource::Microphone,
            ..Default::default()
        };
        room.local_participant()
            .publish_track(LocalTrack::Audio(track), options)
            .await
            .expect("publish mic");
        tokio::spawn(talk(identity, source, seed, count, turn, words.then(|| room.local_participant())));
    }

    let mut frame = VideoFrame::new(
        VideoRotation::VideoRotation0,
        I420Buffer::new(width, height),
    );
    let mut tick = tokio::time::interval(Duration::from_millis(33));
    for n in 0usize.. {
        tokio::select! {
            _ = tick.tick() => {}
            _ = quit.changed() => {
                room.close().await.ok();
                return;
            }
        }
        let (stride_y, stride_u, stride_v) = frame.buffer.strides();
        let (y, u, v) = frame.buffer.data_mut();
        if let (Some(clip), Some(head)) = (&clip, head) {
            let (w, h) = (width as usize, height as usize);
            let mut frames = clip[head + 1..].chunks_exact("FRAME\n".len() + w * h * 3 / 2);
            let mut rest = &frames.nth(n % frames.len()).unwrap()["FRAME\n".len()..];
            for (to, stride, w, h) in [(y, stride_y, w, h), (u, stride_u, w / 2, h / 2), (v, stride_v, w / 2, h / 2)] {
                for row in to.chunks_mut(stride as usize).take(h) {
                    let line;
                    (line, rest) = rest.split_at(w);
                    row[..w].copy_from_slice(line);
                }
            }
            source.capture_frame(&frame);
            continue;
        }
        y.fill(40);
        u.fill(128 + (seed * 20 % 128) as u8);
        v.fill(128);
        // A bright bar that moves, so every frame differs and the encoder does real work.
        let bar = (n * 6 + seed * 50) % width as usize;
        for row in 0..height as usize {
            let start = row * stride_y as usize + bar;
            let end = (start + 40).min(row * stride_y as usize + width as usize);
            y[start..end].fill(230);
        }
        source.capture_frame(&frame);
    }
}

/// Guests take turns: `turn` ms of a vowel, then 1.5 s of quiet before the next one. Each later guest
/// is 8 dB quieter, so their steps differ.
async fn talk(identity: String, source: NativeAudioSource, seed: usize, count: usize, turn: usize, words: Option<LocalParticipant>) {
    const FRAME: usize = 480;
    let amplitude = 0.9 * 10f64.powf(-0.4 * (seed % 4) as f64);
    let mut voice = vowel::vowel(48000).into_iter().cycle();
    let start = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as usize;
    let mut was_talking = false;
    for n in 0usize.. {
        let at = (start + n * 10) % (count * (turn + 1500));
        let talking = (0..turn).contains(&at.wrapping_sub(seed * (turn + 1500)));
        if talking != was_talking {
            let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis();
            println!("{now} {identity} {}", if talking { "talks" } else { "stops" });
            was_talking = talking;
            if let Some(us) = words.as_ref().filter(|_| !talking) {
                let phrase = SAID[(n / 7 + seed) % SAID.len()];
                us.send_text(phrase, livekit::data_stream::api::SendTextOptions::new_with_topic("words")).await.ok();
            }
        }
        let mut frame = AudioFrame::new(48000, 1, FRAME as u32);
        if talking {
            for (sample, x) in frame.data.to_mut().iter_mut().zip(&mut voice) {
                *sample = (x * amplitude * 32767.) as i16;
            }
        }
        // Waits when the source's queue is full, which paces the loop.
        if source.capture_frame(&frame).await.is_err() {
            return;
        }
    }
}
