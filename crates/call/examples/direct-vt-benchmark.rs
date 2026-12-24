//! Opt-in synthetic encoder-stage benchmark. No capture, network, or app launch.
//! cargo run --locked -p call --features direct-vt --release --example direct-vt-benchmark -- motion
#[cfg(not(all(target_os = "macos", feature = "direct-vt")))]
fn main() {
    eprintln!("direct-vt-benchmark requires macOS and --features direct-vt");
    std::process::exit(77);
}

#[cfg(all(target_os = "macos", feature = "direct-vt"))]
#[path = "direct_vt_fixture/mod.rs"]
mod fixture;

#[cfg(all(target_os = "macos", feature = "direct-vt"))]
mod bench {
    use super::fixture::{self, BITRATE, FPS, HEIGHT, Pattern, WIDTH};
    use call::direct_vt::{AccessUnit, Config, Encoder, Error};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    const FRAMES: u32 = 600;
    const GOP: u32 = 120;
    const BASELINE: &str = "986566f73aa4883dc726d61c9e8469c49bb113c4";

    struct Input {
        index: u32,
        submit: Instant,
        scheduled: Instant,
        forced_idr: bool,
    }
    fn ms(duration: Duration) -> f64 {
        duration.as_secs_f64() * 1000.0
    }
    /// Annex-B payload inspection only, not a decoded-picture quality test.
    fn nals(unit: &[u8]) -> Vec<&[u8]> {
        let mut cuts = Vec::new();
        let mut i = 0;
        while i + 3 <= unit.len() {
            let len = if unit[i..].starts_with(&[0, 0, 0, 1]) {
                4
            } else if unit[i..].starts_with(&[0, 0, 1]) {
                3
            } else {
                i += 1;
                continue;
            };
            cuts.push((i, i + len));
            i += len;
        }
        cuts.iter()
            .enumerate()
            .filter_map(|(i, &(_, start))| {
                let end = cuts.get(i + 1).map_or(unit.len(), |v| v.0);
                (start < end).then(|| &unit[start..end])
            })
            .collect()
    }
    fn record(
        au: AccessUnit,
        pending: &mut BTreeMap<i64, Input>,
        rows: &mut Vec<Value>,
    ) -> Result<(), String> {
        let input = pending
            .remove(&au.timestamp_us)
            .ok_or("duplicate or unknown output timestamp")?;
        let delay = au
            .completed_at
            .checked_duration_since(input.submit)
            .ok_or("callback precedes submission")?;
        let parts = nals(&au.annex_b);
        let types: Vec<_> = parts.iter().map(|p| p[0] & 31).collect();
        let sps = parts
            .iter()
            .find(|p| p[0] & 31 == 7 && p.len() >= 4)
            .map(|p| [p[1], p[2], p[3]]);
        rows.push(json!({
            "type":"frame","index":input.index,"timestamp_us":au.timestamp_us,
            "schedule_lag_ms":ms(input.submit-input.scheduled),
            "encode_callback_ms":ms(delay),"encoded_bytes":au.annex_b.len(),
            "forced_idr":input.forced_idr,"keyframe":au.keyframe,
            "nal_types":types,"sps_profile_level":sps
        }));
        Ok(())
    }
    fn run(kind: Pattern, encoder: &mut Encoder) -> Result<Vec<Value>, String> {
        let mut pending = BTreeMap::new();
        let mut rows = Vec::with_capacity(FRAMES as usize + 2);
        let start = Instant::now() + Duration::from_millis(150);
        for index in 0..FRAMES {
            // Generate next surface ahead of its deadline. Any late/catch-up frames are
            // explicitly measured and disqualify the run if pacing is not sustained.
            let frame = fixture::frame(kind, index)?;
            let scheduled = fixture::deadline(start, index);
            if let Some(remaining) = scheduled.checked_duration_since(Instant::now()) {
                std::thread::sleep(remaining);
            }
            // Completed callbacks can arrive while sleeping for the next frame.
            // Reclaim their credits before admitting another frame at its deadline.
            while let Some(au) = encoder.try_recv().map_err(|e| format!("{e:?}"))? {
                record(au, &mut pending, &mut rows)?;
            }
            let submit = Instant::now();
            let timestamp_us = 1 + i64::from(index) * 1_000_000 / i64::from(FPS);
            let force = index % GOP == 0;
            pending.insert(
                timestamp_us,
                Input {
                    index,
                    scheduled,
                    submit,
                    forced_idr: force,
                },
            );
            if let Err(error) = encoder.encode(&frame, timestamp_us, force) {
                let stats = encoder.stats();
                return Err(format!(
                    "{error:?} at frame {index}: submitted={}, output={}, in_flight={}, dropped={}, errors={}, hardware={:?}",
                    stats.submitted,
                    stats.output,
                    stats.in_flight,
                    stats.dropped,
                    stats.errors,
                    encoder.is_hardware()
                ));
            }
            while let Some(au) = encoder.try_recv().map_err(|e| format!("{e:?}"))? {
                record(au, &mut pending, &mut rows)?;
            }
        }
        encoder.finish().map_err(|e| format!("{e:?}"))?;
        while let Some(au) = encoder.try_recv().map_err(|e| format!("{e:?}"))? {
            record(au, &mut pending, &mut rows)?;
        }
        let stats = encoder.stats();
        rows.push(json!({"type":"summary","hardware":encoder.is_hardware().map_err(|e|format!("{e:?}"))?,
            "submitted":stats.submitted,"output":stats.output,"dropped":stats.dropped,"errors":stats.errors,
            "in_flight":stats.in_flight,"unmatched":pending.len()}));
        if !pending.is_empty() {
            return Err(format!("{} submissions lacked output", pending.len()));
        }
        Ok(rows)
    }
    pub fn main() -> i32 {
        let kind = match std::env::args().nth(1).as_deref() {
            Some("motion") => Pattern::Motion,
            Some("full_change") => Pattern::FullChange,
            _ => {
                eprintln!("pass motion or full_change");
                return 2;
            }
        };
        println!(
            "{}",
            json!({"type":"header","schema":1,"source":"nv12-iosurface-crc4","baseline":BASELINE,
            "arm":"direct_vt","codec":"H264","pattern":kind.name(),"width":WIDTH,
            "height":HEIGHT,"fps":FPS,"frames":FRAMES,"bitrate_bps":BITRATE,"keyframe_every":GOP,
            "timing_scope":"submit_to_native_callback","physical_capture":false})
        );
        let mut encoder = match Encoder::new(Config {
            width: WIDTH as u32,
            height: HEIGHT as u32,
            fps: FPS,
            bitrate_bps: BITRATE,
        }) {
            Ok(v) => v,
            Err(e) => {
                // Only explicit VT codec unavailable errors indicate absent hardware.
                // Other initialization errors can be actual bugs, never hide them.
                let unavailable = matches!(
                    e,
                    Error::Status("VTCompressionSessionCreate", -12908 | -12915)
                );
                println!(
                    "{}",
                    json!({"type":"error","status":if unavailable {"unavailable"} else {"failed"},"phase":"hardware_encoder_initialization","reason":format!("{e:?}")})
                );
                return if unavailable { 77 } else { 1 };
            }
        };
        match run(kind, &mut encoder) {
            Ok(rows) => {
                if rows.last().and_then(|r| r["hardware"].as_bool()) != Some(true) {
                    println!(
                        "{}",
                        json!({"type":"error","status":"unavailable","phase":"hardware_encoder_verification","reason":"actual hardware property false"})
                    );
                    return 77;
                }
                for row in rows {
                    println!("{row}");
                }
                0
            }
            Err(error) => {
                println!(
                    "{}",
                    json!({"type":"error","status":"failed","phase":"run","reason":error})
                );
                1
            }
        }
    }
}

#[cfg(all(target_os = "macos", feature = "direct-vt"))]
fn main() {
    std::process::exit(bench::main());
}
