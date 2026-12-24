//! Portable guard for a synthetic-only, pre-encoded H264 experiment.
#[derive(Debug, Default)]
pub struct Gate {
    last_timestamp: i64,
    awaiting_idr: bool,
    pub sps_profile: Option<[u8; 3]>,
    pub accepted: u64,
    pub accepted_idr: u64,
    pub rejected: u64,
    pub quarantined: u64,
}

impl Gate {
    pub fn new() -> Self {
        Self {
            awaiting_idr: true,
            ..Self::default()
        }
    }

    pub fn keyframe_needed(&self) -> bool {
        self.awaiting_idr
    }

    pub fn require_idr(&mut self) {
        self.awaiting_idr = true;
    }

    /// Every access unit must have one monotonically increasing timestamp and VCL data.
    /// Key frames must be true IDR, with SPS/PPS before the IDR; no AVCC or empty payloads.
    pub fn admit(&mut self, data: &[u8], timestamp: i64, key: bool) -> Result<bool, &'static str> {
        if timestamp <= self.last_timestamp {
            return Err("non-monotonic access-unit timestamp");
        }
        self.last_timestamp = timestamp;
        let mut found_sps = None;
        let mut pps = false;
        let mut idr = false;
        let mut delta = false;
        let mut nal = start_code(data, 0).ok_or("missing Annex B start code")?;
        if nal.0 != 0 {
            return Err("non-Annex B prefix");
        }
        loop {
            let next = start_code(data, nal.1);
            let bytes = &data[nal.1..next.map_or(data.len(), |p| p.0)];
            let header = *bytes.first().ok_or("empty NAL")?;
            if header & 0x80 != 0 {
                return Err("forbidden_zero_bit");
            }
            match header & 31 {
                7 => {
                    if idr || delta || bytes.len() < 4 {
                        return Err("invalid SPS");
                    }
                    let profile = [bytes[1], bytes[2], bytes[3]];
                    if profile[0] != 0x42 || profile[1] & 0x40 == 0 {
                        return Err("expected constrained baseline SPS");
                    }
                    found_sps = Some(profile);
                }
                8 => {
                    if idr || delta {
                        return Err("PPS after VCL");
                    }
                    pps = true;
                }
                5 => {
                    if found_sps.is_none() || !pps {
                        return Err("IDR missing SPS/PPS");
                    }
                    idr = true;
                }
                1 => delta = true,
                6 | 9 | 12 => {}
                _ => return Err("unsupported NAL"),
            }
            match next {
                Some(n) => nal = n,
                None => break,
            }
        }
        if idr == delta || key != idr {
            return Err("keyframe metadata/VCL mismatch");
        }
        if let Some(sps) = found_sps {
            self.sps_profile = Some(sps);
        }
        if self.awaiting_idr && !idr {
            self.quarantined += 1;
            return Ok(false);
        }
        Ok(true)
    }

    /// Source acceptance is not proof of delivery; a false return breaks the encoded chain.
    pub fn outcome(&mut self, key: bool, accepted: bool) {
        if accepted {
            self.accepted += 1;
            if key {
                self.accepted_idr += 1;
                self.awaiting_idr = false;
            }
        } else {
            self.rejected += 1;
            self.require_idr();
        }
    }
}

fn start_code(data: &[u8], start: usize) -> Option<(usize, usize)> {
    for i in start..data.len().saturating_sub(2) {
        if data[i..].starts_with(&[0, 0, 0, 1]) {
            return Some((i, i + 4));
        }
        if data[i..].starts_with(&[0, 0, 1]) {
            return Some((i, i + 3));
        }
    }
    None
}

pub fn loopback(url: &str) -> bool {
    url.strip_prefix("ws://127.0.0.1:").is_some_and(|p| {
        !p.is_empty()
            && p.bytes().all(|b| b.is_ascii_digit())
            && p.parse::<u16>().is_ok_and(|n| n >= 1024)
    })
}

/// Cap feedback at the experiment's initial ceiling, never exceed the requested FPS.
/// Stop on zero/invalid targets rather than treating pause as a high target.
pub fn target(bps: u64, fps: f64) -> Result<(u32, u32), &'static str> {
    if bps == 0 || !fps.is_finite() || fps < 1.0 {
        return Err("zero/invalid rate target: stop");
    }
    Ok((bps.min(8_000_000) as u32, fps.floor().min(60.0) as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    const IDR: &[u8] = &[
        0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x2a, 0, 0, 1, 0x68, 0x80, 0, 0, 0, 1, 0x65, 0x80,
    ];
    const DELTA: &[u8] = &[0, 0, 1, 0x41, 0x80];

    #[test]
    fn only_accepted_idr_opens_gate() {
        let mut g = Gate::new();
        assert!(!g.admit(DELTA, 1, false).unwrap());
        assert!(g.admit(IDR, 2, true).unwrap());
        g.outcome(true, false);
        assert!(!g.admit(DELTA, 3, false).unwrap());
        assert!(g.admit(IDR, 4, true).unwrap());
        g.outcome(true, true);
        assert!(g.admit(DELTA, 5, false).unwrap());
        g.outcome(false, false);
        assert!(g.keyframe_needed());
        assert!(!g.admit(DELTA, 6, false).unwrap());
        assert!(g.admit(IDR, 7, true).unwrap());
        g.outcome(true, true);
        assert_eq!(
            (g.accepted, g.accepted_idr, g.rejected, g.quarantined),
            (2, 2, 2, 3)
        );
    }
    #[test]
    fn pli_requarantines() {
        let mut g = Gate::new();
        assert!(g.admit(IDR, 1, true).unwrap());
        g.outcome(true, true);
        g.require_idr();
        assert!(!g.admit(DELTA, 2, false).unwrap());
    }
    #[test]
    fn invalid_au_fails_closed() {
        for (bytes, key) in [
            (DELTA, true),
            (IDR, false),
            (&[0, 0, 1, 0x65, 0x80][..], true),
            (&[0, 0, 0, 2, 0x65, 0x80][..], true),
            (&[][..], false),
            (&[0, 0, 1][..], false),
        ] {
            assert!(Gate::new().admit(bytes, 1, key).is_err());
        }
        let mut g = Gate::new();
        assert!(g.admit(IDR, 1, true).unwrap());
        assert!(g.admit(IDR, 1, true).is_err());
        let mut wrong = IDR.to_vec();
        wrong[5] = 0x64;
        assert!(Gate::new().admit(&wrong, 1, true).is_err());
    }
    #[test]
    fn no_remote_url() {
        assert!(loopback("ws://127.0.0.1:7880"));
        for url in [
            "ws://localhost:7880",
            "ws://127.0.0.1:7880/path",
            "ws://127.0.0.1:80",
            "ws://127.0.0.1:7880@remote",
            "wss://127.0.0.1:7880",
            "ws://127.0.0.1:+7880",
        ] {
            assert!(!loopback(url), "{url}");
        }
    }
    #[test]
    fn feedback_ceiling_and_pause() {
        assert_eq!(target(3_000_000, 29.9), Ok((3_000_000, 29)));
        assert_eq!(target(u64::MAX, 120.0), Ok((8_000_000, 60)));
        for (b, f) in [
            (0, 60.0),
            (1, 0.0),
            (1, f64::NAN),
            (1, f64::INFINITY),
            (1, 0.99),
        ] {
            assert!(target(b, f).is_err());
        }
    }
}
