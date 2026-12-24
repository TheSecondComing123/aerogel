use call::direct_vt::{Config, Encoder};
use futures_util::StreamExt;
use livekit::webrtc::{
    native::frame_cryptor::EncryptionState,
    stats::RtcStats,
    video_frame::{
        EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame, VideoBuffer, VideoFrame,
        VideoRotation, native::NativeBuffer,
    },
    video_source::{RtcVideoSource, VideoResolution, native::NativeVideoSource},
    video_stream::native::NativeVideoStream,
};
use livekit::{
    e2ee::{
        E2eeOptions, EncryptionType,
        key_provider::{KeyProvider, KeyProviderOptions},
    },
    options::{TrackPublishOptions, VideoCodec, VideoEncoderBackend, VideoEncoding},
    prelude::*,
};
use livekit_api::access_token::{AccessToken, VideoGrants};
use objc2_core_foundation::CFRetained;
use serde_json::{Value, json};
use std::{
    io::{BufRead, Read, Write},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;
#[path = "contract.rs"]
mod contract;
#[path = "../direct_vt_fixture/mod.rs"]
mod fixture;

type Result<T> = std::result::Result<T, String>;
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const FPS: u32 = 60;
const BPS: u32 = 8_000_000;

fn err<T>(_: T) -> String {
    "local experiment operation failed".into()
}
fn encrypted(room: &Room) -> bool {
    room.e2ee_manager().enabled() && room.e2ee_manager().encryption_type() == EncryptionType::Gcm
}
fn line(text: &str) {
    println!("{text}");
    let _ = std::io::stdout().flush();
}
fn sealed(room: &Room, track: &LocalVideoTrack, peer: &str) -> bool {
    let peers = room.remote_participants();
    room.connection_state() == ConnectionState::Connected
        && peers.len() == 1
        && peers.keys().any(|id| id.to_string() == peer)
        && encrypted(room)
        && room
            .local_participant()
            .track_publications()
            .get(&track.sid())
            .is_some_and(|p| p.encryption_type() == EncryptionType::Gcm)
        && room
            .e2ee_manager()
            .frame_cryptors()
            .get(&(room.local_participant().identity(), track.sid()))
            .is_some_and(|c| c.enabled())
}
fn mute(track: &LocalVideoTrack) {
    track.mute();
    track.disable();
}
fn stopped_event(event: &RoomEvent) -> bool {
    matches!(
        event,
        RoomEvent::Disconnected { .. }
            | RoomEvent::Reconnecting
            | RoomEvent::Reconnected
            | RoomEvent::LocalTrackRepublished { .. }
            | RoomEvent::ParticipantDisconnected(_)
            | RoomEvent::Moved { .. }
    )
}
fn events_ok(events: &mut mpsc::UnboundedReceiver<RoomEvent>) -> bool {
    loop {
        match events.try_recv() {
            Ok(e) if stopped_event(&e) => return false,
            Ok(RoomEvent::E2eeStateChanged {
                state:
                    EncryptionState::EncryptionFailed
                    | EncryptionState::InternalError
                    | EncryptionState::MissingKey,
                ..
            }) => return false,
            Ok(_) => {}
            Err(mpsc::error::TryRecvError::Empty) => return true,
            Err(mpsc::error::TryRecvError::Disconnected) => return false,
        }
    }
}
fn options(key: Vec<u8>) -> RoomOptions {
    let mut opts = RoomOptions::default();
    opts.encryption = Some(E2eeOptions {
        encryption_type: EncryptionType::Gcm,
        key_provider: KeyProvider::with_shared_key(KeyProviderOptions::default(), key),
    });
    opts.auto_subscribe = false;
    opts.dynacast = false;
    opts
}

async fn connect(
    url: &str,
    token: &str,
    key: Vec<u8>,
    name: &str,
) -> Result<(Room, mpsc::UnboundedReceiver<RoomEvent>)> {
    if !contract::loopback(url) || token.is_empty() || key.len() < 16 || name.is_empty() {
        return Err("invalid local room arguments".into());
    }
    let (room, events) = Room::connect(url, token, options(key)).await.map_err(err)?;
    if !encrypted(&room) || room.name() != name {
        let _ = room.close().await;
        return Err("wrong room or encryption unavailable".into());
    }
    Ok((room, events))
}
fn dev_token(room: &str, identity: &str, _publish: bool) -> Result<String> {
    AccessToken::with_api_key("devkey", "secret")
        .with_identity(identity)
        .with_grants(VideoGrants {
            room_join: true,
            room: room.into(),
            ..Default::default()
        })
        .to_jwt()
        .map_err(err)
}
fn local_nonce() -> Result<[u8; 32]> {
    let mut bytes = [0; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(err)?;
    Ok(bytes)
}

struct Control(Option<mpsc::UnboundedReceiver<String>>, bool);
impl Control {
    fn external() -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let sig = tx.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                let _ = sig.send("stop".into());
            }
        });
        std::thread::spawn(move || {
            for value in std::io::stdin().lock().lines() {
                let Ok(value) = value else { break };
                let stop = value == "stop" || value == "leave";
                if tx.send(value).is_err() || stop {
                    return;
                }
            }
            let _ = tx.send("stop".into());
        });
        Self(Some(rx), true)
    }
    fn internal() -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                let _ = tx.send("stop".into());
            }
        });
        Self(Some(rx), false)
    }
    fn stop(&mut self) -> bool {
        if let Some(rx) = self.0.as_mut() {
            match rx.try_recv() {
                Ok(_) | Err(mpsc::error::TryRecvError::Disconnected) => true,
                Err(mpsc::error::TryRecvError::Empty) => false,
            }
        } else {
            false
        }
    }
    async fn start(&mut self) -> bool {
        if !self.1 {
            return true;
        }
        let Some(rx) = self.0.as_mut() else {
            return true;
        };
        matches!(tokio::time::timeout(Duration::from_secs(30),rx.recv()).await, Ok(Some(cmd)) if cmd=="start")
    }
}

async fn sender(
    room: &Room,
    mut events: mpsc::UnboundedReceiver<RoomEvent>,
    peer: &str,
    control: &mut Control,
    pattern: fixture::Pattern,
    seconds: u64,
    baseline: bool,
) -> Result<Value> {
    let res = VideoResolution {
        width: WIDTH,
        height: HEIGHT,
    };
    let source = if baseline {
        // SDK baseline may create a synthetic black keepalive before grant. It has
        // no physical capture attached and remains muted; generated test content
        // is submitted only after the exact GCM gate below.
        NativeVideoSource::new(res.clone(), true)
    } else {
        NativeVideoSource::new_encoded(res.clone())
    };
    let track = LocalVideoTrack::create_video_track(
        "synthetic-direct-vt",
        RtcVideoSource::Native(source.clone()),
    );
    mute(&track);
    let opts = TrackPublishOptions {
        source: TrackSource::Screenshare,
        video_codec: VideoCodec::H264,
        video_encoder: if baseline {
            VideoEncoderBackend::Auto
        } else {
            VideoEncoderBackend::PreEncoded
        },
        simulcast: false,
        video_encoding: Some(VideoEncoding {
            max_bitrate: BPS as u64,
            max_framerate: FPS as f64,
        }),
        ..Default::default()
    };
    // The SDK attaches the sender cryptor synchronously during complete_publish.
    // The encoded source injects no raw keepalive. No AU exists until exact authorization.
    let publication = room
        .local_participant()
        .publish_track(LocalTrack::Video(track.clone()), opts)
        .await;
    mute(&track);
    let outcome = match publication {
        Ok(publi)
            if publi.encryption_type() == EncryptionType::Gcm && sealed(room, &track, peer) =>
        {
            line("DIRECT_VT_READY");
            if !control.start().await || !events_ok(&mut events) || !sealed(room, &track, peer) {
                Err("start denied or peer/encryption changed".into())
            } else if baseline {
                track.unmute();
                if !track.is_enabled() || track.is_muted() || !sealed(room, &track, peer) {
                    Err("baseline track not authorized".into())
                } else {
                    line("DIRECT_VT_STARTED");
                    send_raw(
                        room,
                        &track,
                        &source,
                        &mut events,
                        peer,
                        control,
                        pattern,
                        seconds,
                    )
                    .await
                }
            } else {
                match Encoder::new(Config {
                    width: WIDTH,
                    height: HEIGHT,
                    fps: FPS,
                    bitrate_bps: BPS,
                }) {
                    Ok(mut encoder) => {
                        track.unmute();
                        if !track.is_enabled() || track.is_muted() || !sealed(room, &track, peer) {
                            Err("track not authorized".into())
                        } else {
                            line("DIRECT_VT_STARTED");
                            let result = send_frames(
                                room,
                                &track,
                                &source,
                                &mut events,
                                peer,
                                control,
                                pattern,
                                seconds,
                                &mut encoder,
                                res,
                            )
                            .await;
                            // Revoke before waiting for encoder completion. No late callback publishes.
                            mute(&track);
                            let finished = encoder.finish().map_err(err);
                            result.and_then(|v| finished.map(|_| v))
                        }
                    }
                    _ => Err(
                        "required VideoToolbox hardware encoder unavailable; no fallback".into(),
                    ),
                }
            }
        }
        _ => Err("GCM publish authorization failed".into()),
    };
    // Even failed publish may have allocated a server-side track. Close the entire room
    // in main on every return; no reconnect/regrant or automatic plaintext fallback.
    mute(&track);
    let removed = room
        .local_participant()
        .unpublish_track(&track.sid())
        .await
        .is_ok();
    if !removed {
        return Err("unpublish not acknowledged; closing room".into());
    }
    outcome
}

async fn send_frames(
    room: &Room,
    track: &LocalVideoTrack,
    source: &NativeVideoSource,
    events: &mut mpsc::UnboundedReceiver<RoomEvent>,
    peer: &str,
    control: &mut Control,
    pattern: fixture::Pattern,
    seconds: u64,
    encoder: &mut Encoder,
    res: VideoResolution,
) -> Result<Value> {
    let mut gate = contract::Gate::new();
    let begin = Instant::now();
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_micros() as i64;
    let mut next = begin;
    let mut rate = (BPS, FPS);
    let mut submissions = 0u64;
    let mut source_bytes = 0u64;
    let mut feedback = 0u64;
    let mut hardware_verified = false;
    let mut max_schedule_lag_ms = 0.0f64;
    let mut callback_ms = Vec::new();
    let mut schedule_ms = Vec::new();
    let mut skipped_deadlines = 0u64;
    'sending: while begin.elapsed() < Duration::from_secs(seconds) {
        if control.stop() {
            break;
        }
        if !sealed(room, track, peer) || !events_ok(events) {
            return Err("revoked: no further access units".into());
        }
        if source.take_keyframe_request() {
            gate.require_idr();
        }
        if let Some(f) = source.take_rate_control_request() {
            let n =
                contract::target(f.target_bitrate_bps, f.framerate_fps).map_err(str::to_owned)?;
            if n != rate {
                encoder.set_rate(n.0, n.1).map_err(err)?;
                rate = n;
                next = Instant::now();
            }
            feedback += 1;
        }
        // One encoded AU in flight for this first proof, so force-IDR requests cannot be
        // overtaken by arbitrary queued deltas. Never burst to catch up missed deadlines.
        let pixel = fixture::frame(pattern, submissions as u32).map_err(err)?;
        tokio::time::sleep_until(next.into()).await;
        if control.stop() {
            break;
        }
        if !sealed(room, track, peer) || !events_ok(events) {
            return Err("revoked before submission".into());
        }
        let submitted_at = Instant::now();
        let lag = submitted_at.saturating_duration_since(next).as_secs_f64() * 1000.0;
        schedule_ms.push(lag);
        max_schedule_lag_ms = max_schedule_lag_ms.max(lag);
        let ts = epoch + begin.elapsed().as_micros() as i64;
        encoder
            .encode(&pixel, ts, gate.keyframe_needed())
            .map_err(err)?;
        submissions += 1;
        let wait = Instant::now() + Duration::from_millis(500);
        let au = loop {
            if control.stop() {
                break 'sending;
            }
            if !sealed(room, track, peer) || !events_ok(events) {
                return Err("revoked while encoder callback pending".into());
            }
            if let Some(au) = encoder.try_recv().map_err(err)? {
                break au;
            }
            if Instant::now() >= wait {
                return Err("encoder callback timed out".into());
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        };
        if !hardware_verified {
            if !encoder.is_hardware().map_err(err)? {
                return Err(
                    "actual VideoToolbox encoder is not hardware accelerated; no fallback".into(),
                );
            }
            hardware_verified = true;
        }
        callback_ms.push(
            au.completed_at
                .saturating_duration_since(submitted_at)
                .as_secs_f64()
                * 1000.0,
        );
        if source.take_keyframe_request() {
            gate.require_idr();
        }
        if gate
            .admit(&au.annex_b, au.timestamp_us, au.keyframe)
            .map_err(str::to_owned)?
        {
            if !sealed(room, track, peer) || !events_ok(events) {
                return Err("revoked before AU injection".into());
            }
            let accepted = source.capture_encoded_frame(&EncodedVideoFrame {
                codec: EncodedVideoCodec::H264,
                payload: &au.annex_b,
                timestamp_us: au.timestamp_us,
                frame_type: if au.keyframe {
                    EncodedFrameType::Key
                } else {
                    EncodedFrameType::Delta
                },
                resolution: res.clone(),
                frame_metadata: None,
            });
            gate.outcome(au.keyframe, accepted);
            if accepted {
                source_bytes += au.annex_b.len() as u64;
            }
        }
        let interval = Duration::from_secs_f64(1.0 / rate.1 as f64);
        next = next + interval;
        while next <= Instant::now() {
            next += interval;
            skipped_deadlines += 1;
        }
    }
    let elapsed = begin.elapsed().as_secs_f64();
    // Stats collection never extends capture authorization; stop media immediately.
    mute(track);
    let (streams, codec_fmtp, negotiated_ok) = sender_stats(track).await;
    let negotiated_ok = negotiated_ok && gate.sps_profile.is_some_and(|p| p[2] >= 42);
    callback_ms.sort_by(f64::total_cmp);
    let p95 = callback_ms
        .get((callback_ms.len() * 95 / 100).min(callback_ms.len().saturating_sub(1)))
        .copied();
    schedule_ms.sort_by(f64::total_cmp);
    let schedule_p95 = schedule_ms
        .get((schedule_ms.len() * 95 / 100).min(schedule_ms.len().saturating_sub(1)))
        .copied();
    let es = encoder.stats();
    let result = json!({"mode":"direct-vt","submissions":submissions,"hardware_verified":hardware_verified,
        "callback_p95_ms":p95,"max_schedule_lag_ms":max_schedule_lag_ms,"schedule_p95_ms":schedule_p95,"skipped_deadlines":skipped_deadlines,
        "encoder_submitted":es.submitted,"encoder_output":es.output,"encoder_dropped":es.dropped,
        "encoder_errors":es.errors,"encoder_in_flight":es.in_flight,"accepted_source_aus":gate.accepted,
        "accepted_source_idrs":gate.accepted_idr,"source_bytes":source_bytes,"rejected":gate.rejected,
        "quarantined":gate.quarantined,"elapsed_s":elapsed,"feedback_updates":feedback,
        "final_bps":rate.0,"final_fps":rate.1,"sps_profile":gate.sps_profile,
        "outbound":streams,"h264_fmtp":codec_fmtp,"negotiated_1080p60_level":negotiated_ok});
    if gate.accepted_idr == 0 {
        return Err("no accepted IDR".into());
    }
    Ok(result)
}

async fn sender_stats(track: &LocalVideoTrack) -> (Vec<Value>, Vec<Value>, bool) {
    let stats = tokio::time::timeout(Duration::from_secs(2), track.get_stats())
        .await
        .ok()
        .and_then(|x| x.ok())
        .unwrap_or_default();
    let mut streams = Vec::new();
    let mut codec_fmtp = Vec::new();
    for s in &stats {
        if let RtcStats::OutboundRtp(s) = s {
            if s.stream.kind == "video" {
                streams.push(json!({"codec_id":s.stream.codec_id,"frames_sent":s.outbound.frames_sent,
                    "bytes_sent":s.sent.bytes_sent,"encoder_implementation":s.outbound.encoder_implementation,
                    "frame_width":s.outbound.frame_width,"frame_height":s.outbound.frame_height,
                    "frames_encoded":s.outbound.frames_encoded,"key_frames_encoded":s.outbound.key_frames_encoded,
                    "total_encode_time_s":s.outbound.total_encode_time,"power_efficient_encoder":s.outbound.power_efficient_encoder}));
            }
        }
        if let RtcStats::Codec(s) = s {
            if s.codec.mime_type.eq_ignore_ascii_case("video/H264") {
                codec_fmtp.push(json!({"id":s.rtc.id,"fmtp":s.codec.sdp_fmtp_line}));
            }
        }
    }
    let negotiated_ok = streams.iter().any(|stream| {
        codec_fmtp.iter().any(|codec| {
            codec["id"] == stream["codec_id"]
                && codec["fmtp"].as_str().is_some_and(|fmtp| {
                    fmtp.split(';')
                        .map(str::trim)
                        .find_map(|part| part.strip_prefix("profile-level-id="))
                        .is_some_and(|profile| {
                            profile.len() == 6
                                && profile.bytes().all(|x| x.is_ascii_hexdigit())
                                && u8::from_str_radix(&profile[4..], 16)
                                    .is_ok_and(|level| level >= 42)
                        })
                })
        })
    });

    (streams, codec_fmtp, negotiated_ok)
}

async fn send_raw(
    room: &Room,
    track: &LocalVideoTrack,
    source: &NativeVideoSource,
    events: &mut mpsc::UnboundedReceiver<RoomEvent>,
    peer: &str,
    control: &mut Control,
    pattern: fixture::Pattern,
    seconds: u64,
) -> Result<Value> {
    let begin = Instant::now();
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_micros() as i64;
    let mut next = begin;
    let mut submitted = 0u64;
    let mut accepted = 0u64;
    let mut lag = 0.0f64;
    let mut schedule_ms = Vec::new();
    let mut skipped_deadlines = 0u64;
    while begin.elapsed() < Duration::from_secs(seconds) {
        if control.stop() {
            break;
        }
        if !sealed(room, track, peer) || !events_ok(events) {
            return Err("baseline revoked".into());
        }
        let pixel = fixture::frame(pattern, submitted as u32).map_err(err)?;
        tokio::time::sleep_until(next.into()).await;
        if control.stop() {
            break;
        }
        if !sealed(room, track, peer) || !events_ok(events) {
            return Err("baseline revoked before submission".into());
        }
        // Transfer the single retained CVPixelBuffer exactly as the existing
        // pinned SCK path does; the SDK constructor does not bump the refcount.
        let ptr = CFRetained::into_raw(pixel).as_ptr().cast();
        let buffer = unsafe { NativeBuffer::from_cv_pixel_buffer(ptr) };
        if buffer.get_cv_pixel_buffer() != ptr
            || buffer.width() != WIDTH
            || buffer.height() != HEIGHT
        {
            return Err("baseline NV12 native buffer mismatch".into());
        }
        let submitted_at = Instant::now();
        schedule_ms.push(submitted_at.saturating_duration_since(next).as_secs_f64() * 1000.0);
        lag = lag.max(submitted_at.saturating_duration_since(next).as_secs_f64() * 1000.0);
        let timestamp_us = epoch + begin.elapsed().as_micros() as i64;
        if !sealed(room, track, peer) || !events_ok(events) {
            return Err("baseline revoked before frame".into());
        }
        let frame = VideoFrame {
            rotation: VideoRotation::VideoRotation0,
            timestamp_us,
            frame_metadata: None,
            buffer,
        };
        if source.capture_frame(&frame) {
            accepted += 1;
        }
        submitted += 1;
        let interval = Duration::from_secs_f64(1.0 / FPS as f64);
        next = next + interval;
        while next <= Instant::now() {
            next += interval;
            skipped_deadlines += 1;
        }
    }
    let elapsed = begin.elapsed().as_secs_f64();
    schedule_ms.sort_by(f64::total_cmp);
    let schedule_p95 = schedule_ms
        .get((schedule_ms.len() * 95 / 100).min(schedule_ms.len().saturating_sub(1)))
        .copied();
    mute(track);
    let (streams, codec_fmtp, negotiated_ok) = sender_stats(track).await;
    if accepted == 0 {
        return Err("no accepted SDK source frames".into());
    }
    Ok(
        json!({"mode":"sdk-auto","submissions":submitted,"accepted_source_raw_frames":accepted,
        "elapsed_s":elapsed,"max_schedule_lag_ms":lag,"schedule_p95_ms":schedule_p95,"skipped_deadlines":skipped_deadlines,"outbound":streams,
        "h264_fmtp":codec_fmtp,"negotiated_1080p60_level":negotiated_ok,
        "hardware_verified":null,"sps_profile":null,"callback_p95_ms":null}),
    )
}
async fn receiver(
    room: &Room,
    mut events: mpsc::UnboundedReceiver<RoomEvent>,
    seconds: u64,
    sender_id: &str,
) -> Result<Value> {
    let until = Instant::now() + Duration::from_secs(seconds + 30);
    let track = loop {
        let event = tokio::time::timeout_at(until.into(), events.recv())
            .await
            .map_err(err)?
            .ok_or("receiver event stream closed")?;
        match event {
            RoomEvent::TrackPublished {
                participant,
                publication,
            } if participant.identity().to_string() == sender_id
                && publication.source() == TrackSource::Screenshare
                && publication.encryption_type() == EncryptionType::Gcm =>
            {
                publication.set_subscribed(true)
            }
            RoomEvent::TrackSubscribed {
                track: RemoteTrack::Video(track),
                publication,
                participant,
            } if participant.identity().to_string() == sender_id
                && encrypted(room)
                && publication.encryption_type() == EncryptionType::Gcm
                && room
                    .e2ee_manager()
                    .frame_cryptors()
                    .get(&(participant.identity(), publication.sid()))
                    .is_some_and(|c| c.enabled()) =>
            {
                break track;
            }
            e if stopped_event(&e) => return Err("receiver disconnected or changed".into()),
            _ => {}
        }
    };
    let mut stream = NativeVideoStream::new(track.rtc_track());
    let mut frames = 0u64;
    let mut inbound = Value::Null;
    let start = Instant::now();
    let mut last_stats = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds + 10) {
        tokio::select! {
            frame=stream.next()=>{ if frame.is_some(){frames+=1;}else{break} }
            event=events.recv()=> {
                if event.as_ref().is_none_or(stopped_event){break;}
            }
            _=tokio::time::sleep(Duration::from_millis(100))=>{}
        }
        if last_stats.elapsed() > Duration::from_millis(500) {
            let stats = tokio::time::timeout(Duration::from_millis(300), track.get_stats()).await;
            if let Ok(Ok(stats)) = stats {
                for s in stats {
                    if let RtcStats::InboundRtp(s) = s {
                        if s.stream.kind == "video" {
                            inbound = json!({"packets_received":s.received.packets_received,"frames_decoded":s.inbound.frames_decoded,
                                "key_frames_decoded":s.inbound.key_frames_decoded,"bytes_received":s.inbound.bytes_received});
                        }
                    }
                }
            }
            last_stats = Instant::now();
        }
    }
    stream.close();
    Ok(json!({"delivered_native_sink_frames":frames,"inbound":inbound}))
}

pub async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let baseline = args == ["--sdk-loopback"]
        || args == ["--sdk-loopback-external"]
        || args == ["--sdk-loopback-wrong-key"];
    let external = args == ["--direct-vt-loopback-external"] || args == ["--sdk-loopback-external"];
    let wrong = args == ["--direct-vt-loopback-wrong-key"] || args == ["--sdk-loopback-wrong-key"];
    if !baseline && !external && !wrong && args != ["--direct-vt-loopback"] {
        return Err("explicit synthetic loopback mode required".into());
    }
    let url = std::env::var("AEROGEL_URL").unwrap_or_else(|_| "ws://127.0.0.1:7880".into());
    if !contract::loopback(&url) {
        return Err("literal loopback URL required".into());
    }
    let seconds = std::env::var("AEROGEL_DURATION_S")
        .ok()
        .map(|s| s.parse::<u64>())
        .transpose()
        .map_err(err)?
        .unwrap_or(10);
    if !(1..=60).contains(&seconds) {
        return Err("duration must be 1..60 seconds".into());
    }
    let pattern = match std::env::var("AEROGEL_PATTERN").as_deref() {
        Ok("full_change") => fixture::Pattern::FullChange,
        Ok("motion") | Err(_) => fixture::Pattern::Motion,
        _ => return Err("unknown synthetic pattern".into()),
    };
    if external {
        let token = std::env::var("AEROGEL_TOKEN").map_err(err)?;
        let name = std::env::var("AEROGEL_ROOM").map_err(err)?;
        let peer = std::env::var("AEROGEL_PEER").map_err(err)?;
        let key = std::env::var("AEROGEL_KEY").map_err(err)?.into_bytes();
        let (room, events) = connect(&url, &token, key, &name).await?;
        let mut control = Control::external();
        let result = sender(
            &room,
            events,
            &peer,
            &mut control,
            pattern,
            seconds,
            baseline,
        )
        .await;
        room.close().await.map_err(err)?;
        let result = result?;
        line(&format!("DIRECT_VT_RESULT {result}"));
        if result["negotiated_1080p60_level"] != true {
            return Err("1080p60 negotiated H264 level not proven; experiment invalid".into());
        }
        return Ok(());
    }
    let key = local_nonce()?.to_vec();
    let mut recv_key = key.clone();
    if wrong {
        recv_key[0] ^= 0xff;
    }
    let nonce = local_nonce()?
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect::<String>();
    let name = format!("direct-vt-{nonce}");
    let recv_id = "synthetic-receiver";
    let send_id = "synthetic-sender";
    let (recv, recv_events) =
        connect(&url, &dev_token(&name, recv_id, false)?, recv_key, &name).await?;
    let (send, send_events) =
        match connect(&url, &dev_token(&name, send_id, true)?, key, &name).await {
            Ok(room) => room,
            Err(e) => {
                let _ = recv.close().await;
                return Err(e);
            }
        };
    let mut control = Control::internal();
    let send_fut = async {
        let result = sender(
            &send,
            send_events,
            recv_id,
            &mut control,
            pattern,
            seconds,
            baseline,
        )
        .await;
        let closed = send.close().await.map_err(err);
        result.and_then(|v| closed.map(|_| v))
    };
    let recv_fut = async {
        let result = receiver(&recv, recv_events, seconds, send_id).await;
        let closed = recv.close().await.map_err(err);
        result.and_then(|v| closed.map(|_| v))
    };
    let (s, r) = tokio::join!(send_fut, recv_fut);
    let (s, r) = (s?, r?);
    let decoded = r["inbound"]["frames_decoded"].as_u64().unwrap_or(0);
    let packets = r["inbound"]["packets_received"].as_u64().unwrap_or(0);
    let sink = r["delivered_native_sink_frames"].as_u64().unwrap_or(0);
    let e2ee_test = packets > 0
        && if wrong {
            decoded == 0 && sink == 0
        } else {
            decoded > 0 && sink > 0
        };
    line(&format!(
        "DIRECT_VT_RESULT {}",
        json!({"sender":s,"receiver":r,"wrong_key":wrong,"e2ee_test":e2ee_test})
    ));
    if !e2ee_test {
        return Err("receiver encryption proof inconclusive or failed".into());
    }
    if s["negotiated_1080p60_level"] != true {
        return Err("1080p60 negotiated H264 level not proven; experiment invalid".into());
    }
    Ok(())
}
