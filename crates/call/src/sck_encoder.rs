//! Developer-only per-sender encoder preference and measured telemetry.
//! No runtime switching, global encoder settings, or raw stats/pixel logging.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Preference {
    #[default]
    Auto,
    VideoToolbox,
    Software,
}

impl Preference {
    pub(super) fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "videotoolbox" => Some(Self::VideoToolbox),
            "software" => Some(Self::Software),
            _ => None,
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::VideoToolbox => "videotoolbox",
            Self::Software => "software",
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn backend(self) -> livekit::options::VideoEncoderBackend {
        use livekit::options::VideoEncoderBackend;
        match self {
            Self::Auto => VideoEncoderBackend::Auto,
            Self::VideoToolbox => VideoEncoderBackend::VideoToolbox,
            Self::Software => VideoEncoderBackend::Software,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Counters {
    timestamp: i64,
    encoded: u32,
    sent: u32,
    bytes: u64,
    encode_seconds: f64,
}

#[derive(Debug, PartialEq)]
struct Rates {
    encoded_fps: f64,
    sent_fps: f64,
    rtp_bps: f64,
    mean_encode_ms: Option<f64>,
}

fn rates(previous: &Counters, current: &Counters, seconds: f64) -> Option<Rates> {
    if current.timestamp <= previous.timestamp || !seconds.is_finite() || seconds <= 0.
        || !previous.encode_seconds.is_finite() || !current.encode_seconds.is_finite()
        || previous.encode_seconds < 0. || current.encode_seconds < previous.encode_seconds
    {
        return None;
    }
    let encoded = current.encoded.checked_sub(previous.encoded)?;
    let sent = current.sent.checked_sub(previous.sent)?;
    let bytes = current.bytes.checked_sub(previous.bytes)?;
    let encode_time = current.encode_seconds - previous.encode_seconds;
    Some(Rates {
        encoded_fps: f64::from(encoded) / seconds,
        sent_fps: f64::from(sent) / seconds,
        rtp_bps: bytes as f64 * 8. / seconds,
        // A default-filled zero may mean the SDK did not report encode time.
        mean_encode_ms: (encoded > 0 && encode_time > 0.)
            .then(|| 1000. * encode_time / f64::from(encoded)),
    })
}

fn primary_codec(mime: &str) -> Option<&'static str> {
    ["video/H264", "video/VP8", "video/VP9", "video/AV1", "video/H265"]
        .into_iter().find(|codec| codec.eq_ignore_ascii_case(mime))
}

fn h264_profile(fmtp: &str) -> Option<&str> {
    fmtp.split(';').filter_map(|part| part.trim().split_once('=')).find_map(|(k,v)| {
        (k == "profile-level-id" && v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .then_some(v)
    })
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use super::super::fec;
    use livekit::prelude::LocalVideoTrack;
    use livekit::webrtc::{rtp_sender::VideoEncoderBackend, stats::{RtcStats, QualityLimitationReason}};
    use std::time::{Duration, Instant};
    use tokio::task::JoinHandle;

    // This owner is dropped on explicit revoke, room leave or host destruction.
    // The poller contains only a local SDK track clone and a weak gate check.
    // It never enters the capture callback, frame mailbox, or lease state.
    pub(in super::super) struct Probe(JoinHandle<()>);
    impl Drop for Probe {
        fn drop(&mut self) { self.0.abort(); }
    }

    struct Sample {
        at: Instant,
        stream: String, // private continuity check, never logged
        codec: String,  // private continuity check, never logged
        implementation: String,
        counters: Counters,
    }

    pub(in super::super) fn start(
        runtime: &tokio::runtime::Handle,
        track: LocalVideoTrack,
        generation: u64,
        preference: Preference,
        repair: fec::Preference,
        active: impl Fn() -> bool + Send + 'static,
    ) -> Probe {
        Probe(runtime.spawn(async move {
            if !active() { return; }
            eprintln!("encoder generation={generation} requested=H264 requested_backend={} requested_fec={} available={:?}",
                preference.label(), repair.label(), VideoEncoderBackend::list_available().into_iter().collect::<Vec<_>>());
            let mut previous: Option<Sample> = None;
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !active() { return; }
                let stats = tokio::time::timeout(Duration::from_secs(2), track.get_stats()).await;
                if !active() { return; }
                let report = match stats {
                    Ok(Ok(report)) => report,
                    Ok(Err(_)) => {
                        previous = None;
                        eprintln!("encoder generation={generation} requested_backend={} requested_fec={} status=unavailable", preference.label(), repair.label());
                        continue;
                    }
                    // Do not accumulate native requests if the SDK stops responding.
                    Err(_) => {
                        eprintln!("encoder generation={generation} requested_backend={} requested_fec={} status=timeout; telemetry stopped", preference.label(), repair.label());
                        return;
                    }
                };
                let at = Instant::now();
                let mut primary = report.iter().filter_map(|stat| {
                    let RtcStats::OutboundRtp(out) = stat else { return None; };
                    if out.stream.kind != "video" { return None; }
                    let info = report.iter().find_map(|stat| {
                        let RtcStats::Codec(codec) = stat else { return None; };
                        (codec.rtc.id == out.stream.codec_id && !codec.rtc.id.is_empty())
                            .then_some(&codec.codec)
                    });
                    let format = info.and_then(|codec| primary_codec(&codec.mime_type));
                    // Ignore auxiliary RTX/FEC rows. An unresolved codec ID with
                    // real encoded frames is still useful as an unknown codec sample.
                    if format.is_none() && (info.is_some() || out.outbound.frames_encoded == 0) {
                        return None;
                    }
                    let profile = info.and_then(|codec| if format == Some("video/H264") {
                        h264_profile(&codec.sdp_fmtp_line)
                    } else { None });
                    Some((out, format, profile))
                });
                let Some((out, format, profile)) = primary.next() else {
                    previous = None;
                    eprintln!("encoder generation={generation} requested_backend={} requested_fec={} status=no_primary_video_stats", preference.label(), repair.label());
                    continue;
                };
                if primary.next().is_some() {
                    // Harness is configured single encoding; never sum multiple
                    // representations into a misleading FPS or bitrate number.
                    previous = None;
                    eprintln!("encoder generation={generation} requested_backend={} requested_fec={} status=ambiguous_primary_stream", preference.label(), repair.label());
                    continue;
                }
                let o = &out.outbound;
                let sample = Sample {
                    at,
                    stream: out.rtc.id.clone(),
                    codec: out.stream.codec_id.clone(),
                    implementation: o.encoder_implementation.clone(),
                    counters: Counters { timestamp: out.rtc.timestamp, encoded: o.frames_encoded,
                        sent: o.frames_sent, bytes: out.sent.bytes_sent, encode_seconds: o.total_encode_time },
                };
                let measured = previous.as_ref().and_then(|p| {
                    (!sample.stream.is_empty() && p.stream == sample.stream && p.codec == sample.codec
                        && p.implementation == sample.implementation)
                        .then(|| rates(&p.counters, &sample.counters, sample.at.duration_since(p.at).as_secs_f64()))
                        .flatten()
                });
                let power = if o.power_efficient_encoder { "reported_true" } else { "false_or_unreported" };
                let limitation = match o.quality_limitation_reason {
                    QualityLimitationReason::None => "none_or_unreported",
                    QualityLimitationReason::Cpu => "cpu",
                    QualityLimitationReason::Bandwidth => "bandwidth",
                    QualityLimitationReason::Other => "other",
                };
                // Only allowlisted codec and profile values; no raw fmtp or session IDs.
                // Debug formatting escapes encoder implementation control characters.
                eprintln!("encoder generation={generation} requested_backend={} requested_fec={} codec={} profile={} implementation={:?} power_efficient={} dimensions={}x{} sdk_reported_fps={:.2} target_bps={:.0} frames_encoded={} frames_sent={} rtp_bytes={} keyframes={} limitation={} resolution_changes={} rates={:?}",
                    preference.label(), repair.label(), format.unwrap_or("unknown"), profile.unwrap_or("unreported"),
                    if o.encoder_implementation.is_empty() { "unreported" } else { &o.encoder_implementation },
                    power, o.frame_width, o.frame_height, o.frames_per_second, o.target_bitrate,
                    o.frames_encoded, o.frames_sent, out.sent.bytes_sent, o.key_frames_encoded,
                    limitation, o.quality_limitation_resolution_changes, measured);
                fec::report_repair(generation, repair, &report, out);
                previous = Some(sample);
            }
        }))
    }
}

#[cfg(target_os = "macos")]
pub(super) use native::{Probe, start};

#[cfg(test)]
mod tests {
    use super::*;

    fn counters() -> Counters {
        Counters { timestamp: 10, encoded: 120, sent: 115, bytes: 1_000_000, encode_seconds: 0.4 }
    }

    #[test]
    fn measures_deltas_rather_than_lifetime_averages() {
        let a = counters();
        let b = Counters { timestamp: 20, encoded: 240, sent: 233,
            bytes: 3_000_000, encode_seconds: 1.0 };
        let r = rates(&a, &b, 2.).unwrap();
        assert_eq!((r.encoded_fps,r.sent_fps,r.rtp_bps),(60.,59.,8_000_000.));
        assert!((r.mean_encode_ms.unwrap()-5.).abs() < 1e-10);
    }

    #[test]
    fn stale_reset_and_missing_counters_do_not_manufacture_rates() {
        let a = counters();
        let mut b = a.clone();
        assert!(rates(&a,&b,2.).is_none());
        b.timestamp += 1;
        b.encoded -= 1;
        assert!(rates(&a,&b,2.).is_none());
        b.encoded = a.encoded + 1;
        b.encode_seconds = f64::NAN;
        assert!(rates(&a,&b,2.).is_none());
        b.encode_seconds = a.encode_seconds;
        assert!(rates(&a,&b,0.).is_none());
        assert_eq!(rates(&a,&b,2.).unwrap().mean_encode_ms,None);
        b.timestamp += 1;
        b.encoded = a.encoded;
        assert_eq!(rates(&a,&b,2.).unwrap().encoded_fps,0.);
    }

    #[test]
    fn only_primary_video_and_safe_h264_profile_values() {
        assert_eq!(primary_codec("Video/H264"),Some("video/H264"));
        assert_eq!(primary_codec("video/VP8"),Some("video/VP8"));
        assert_eq!(primary_codec("video/rtx"),None);
        assert_eq!(primary_codec("video/flexfec-03"),None);
        assert_eq!(primary_codec("audio/opus"),None);
        assert_eq!(h264_profile("level-asymmetry-allowed=1; profile-level-id=42e01f;packetization-mode=1"),Some("42e01f"));
        assert_eq!(h264_profile("profile-level-id=nothex"),None);
    }
}
