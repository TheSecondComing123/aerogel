//! Immutable, opt-in sender-side FlexFEC experiment. This does not request
//! subscriber FEC, change room settings, or alter the production path.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Preference {
    #[default]
    Disabled,
    Adaptive,
    FixedLow,
    FixedMedium,
    FixedHigh,
    MinimumLow,
}

const USAGE: &str =
    "--fec must be disabled, adaptive, fixed-low, fixed-medium, fixed-high, or minimum-low";

impl Preference {
    pub(super) fn parse(value: Option<&str>) -> Result<Self, &'static str> {
        match value {
            None | Some("disabled") => Ok(Self::Disabled),
            Some("adaptive") => Ok(Self::Adaptive),
            Some("fixed-low") => Ok(Self::FixedLow),
            Some("fixed-medium") => Ok(Self::FixedMedium),
            Some("fixed-high") => Ok(Self::FixedHigh),
            Some("minimum-low") => Ok(Self::MinimumLow),
            _ => Err(USAGE),
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Adaptive => "adaptive",
            Self::FixedLow => "fixed-low",
            Self::FixedMedium => "fixed-medium",
            Self::FixedHigh => "fixed-high",
            Self::MinimumLow => "minimum-low",
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn publish_fec(self) -> livekit::options::FecProtection {
        use livekit::options::{FecProtection, FecProtectionLevel as Level};
        match self {
            Self::Disabled => FecProtection::DISABLED,
            Self::Adaptive => FecProtection::adaptive(),
            Self::FixedLow => FecProtection::fixed(Level::Low),
            Self::FixedMedium => FecProtection::fixed(Level::Medium),
            Self::FixedHigh => FecProtection::fixed(Level::High),
            Self::MinimumLow => FecProtection::minimum(Level::Low),
        }
    }
}

/// Only a distinct FEC outbound stream's actual packet/byte stats qualify as
/// evidence of repairs leaving this sender. Capability, option, and codec
/// name alone do not. Missing/ambiguous stream must not be printed as zero.
fn unique_repair_stream(rows: impl IntoIterator<Item=(u64,u64)>) -> Option<(u64,u64)> {
    let mut rows = rows.into_iter();
    let first = rows.next()?;
    if rows.next().is_some() { return None; }
    Some(first)
}

#[cfg(target_os = "macos")]
pub(super) fn report_repair(
    generation: u64,
    preference: Preference,
    report: &[livekit::webrtc::stats::RtcStats],
    primary: &livekit::webrtc::stats::OutboundRtpStats,
) {
    use livekit::webrtc::stats::RtcStats;
    let stream = unique_repair_stream(report.iter().filter_map(|stat| {
        let RtcStats::OutboundRtp(out) = stat else { return None; };
        let info = report.iter().find_map(|stat| {
            let RtcStats::Codec(codec) = stat else { return None; };
            (!codec.rtc.id.is_empty() && codec.rtc.id == out.stream.codec_id)
                .then_some(&codec.codec)
        });
        info.is_some_and(|codec| codec.mime_type.eq_ignore_ascii_case("video/flexfec-03"))
            .then_some((out.sent.packets_sent, out.sent.bytes_sent))
    }));
    let fec = stream.map(|(packets, bytes)| format!("packets={packets} bytes={bytes} evidence={}",
        if packets > 0 && bytes > 0 { "positive_report" } else { "zero_or_unreported" }))
        .unwrap_or_else(|| "unknown (no unique reported FlexFEC stream)".into());
    // These vendor stats are default-filled; zero may mean unreported. Positive
    // counts establish only observed sender activity, not a successful repair.
    let o = &primary.outbound;
    eprintln!("repair generation={generation} requested_fec={} sdk_nack={} sdk_pli={} sdk_fir={} sdk_rtx_packets={} sdk_rtx_bytes={} fec_outbound=[{}]",
        preference.label(), o.nack_count, o.pli_count, o.fir_count, o.retransmitted_packets_sent,
        o.retransmitted_bytes_sent, fec);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opt_in_is_exact_and_defaults_disabled() {
        assert_eq!(Preference::parse(None), Ok(Preference::Disabled));
        for label in ["disabled", "adaptive", "fixed-low", "fixed-medium", "fixed-high", "minimum-low"] {
            assert_eq!(Preference::parse(Some(label)).unwrap().label(), label);
        }
        for invalid in ["", "auto", "true", "FIXED-LOW", "fixed-low ", "0.9", "minimum-high"] {
            assert!(Preference::parse(Some(invalid)).is_err());
        }
    }

    #[test]
    fn unavailable_or_ambiguous_fec_stream_is_not_zero() {
        assert_eq!(unique_repair_stream([]),None);
        assert_eq!(unique_repair_stream([(20,25000)]),Some((20,25000)));
        assert_eq!(unique_repair_stream([(0,0)]),Some((0,0))); // reported, not proof of repairs
        assert_eq!(unique_repair_stream([(20,25000),(30,35000)]),None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn policy_mapping_uses_existing_sdk_not_new_network_controls() {
        use livekit::options::{FecProtection, FecProtectionLevel as Level, FecProtectionMode as Mode};
        assert_eq!(FecProtection::DISABLED, FecProtection::default());
        for (value, mode, level) in [
            (Preference::Disabled, Mode::Disabled, Level::Low),
            (Preference::Adaptive, Mode::Adaptive, Level::Low),
            (Preference::FixedLow, Mode::Fixed, Level::Low),
            (Preference::FixedMedium, Mode::Fixed, Level::Medium),
            (Preference::FixedHigh, Mode::Fixed, Level::High),
            (Preference::MinimumLow, Mode::Minimum, Level::Low),
        ] {
            let actual = value.publish_fec();
            assert_eq!(actual.mode, mode);
            assert_eq!(actual.level, level);
        }
    }
}
