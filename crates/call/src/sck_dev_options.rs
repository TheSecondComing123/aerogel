//! Explicit, immutable per-run developer harness selectors.
use std::ffi::OsStr;

use super::{encoder, fec};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct RunOptions {
    pub encoder: encoder::Preference,
    pub fec: fec::Preference,
}

// The old invocation is still the default. Optional flags are allowlisted,
// at most one each and only after --dev-sck. Nothing reads an ambient SDK
// environment variable or changes a backend on an existing sender.
pub(super) fn parse_args<A: AsRef<OsStr>>(args: impl IntoIterator<Item=A>) -> Result<RunOptions, &'static str> {
    const USAGE: &str = "Explicit use only: sck-developer --dev-sck [--encoder=auto|videotoolbox|software] [--fec=disabled|adaptive|fixed-low|fixed-medium|fixed-high|minimum-low]";
    let mut args = args.into_iter();
    if !args.next().is_some_and(|a| a.as_ref() == OsStr::new("--dev-sck")) { return Err(USAGE); }
    let mut options = RunOptions::default();
    let mut encoder_seen = false;
    let mut fec_seen = false;
    for arg in args {
        let arg = arg.as_ref().to_str().ok_or(USAGE)?;
        if let Some(value) = arg.strip_prefix("--encoder=") {
            if encoder_seen { return Err(USAGE); }
            options.encoder = encoder::Preference::parse(value).ok_or(USAGE)?;
            encoder_seen = true;
        } else if let Some(value) = arg.strip_prefix("--fec=") {
            if fec_seen { return Err(USAGE); }
            options.fec = fec::Preference::parse(Some(value))?;
            fec_seen = true;
        } else { return Err(USAGE); }
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoder::Preference as Encoder;
    use fec::Preference as Fec;

    #[test]
    fn old_invocation_and_explicit_defaults_are_identical() {
        assert_eq!(parse_args(["--dev-sck"]), Ok(RunOptions { encoder:Encoder::Auto, fec:Fec::Disabled }));
        assert_eq!(parse_args(["--dev-sck","--encoder=auto","--fec=disabled"]), Ok(RunOptions::default()));
    }

    #[test]
    fn independent_options_are_allowlisted_and_order_independent() {
        for (encoder, backend) in [("auto", Encoder::Auto), ("videotoolbox", Encoder::VideoToolbox), ("software", Encoder::Software)] {
            for (fec, repair) in [
                ("disabled",Fec::Disabled), ("adaptive",Fec::Adaptive),
                ("fixed-low",Fec::FixedLow), ("fixed-medium",Fec::FixedMedium),
                ("fixed-high",Fec::FixedHigh), ("minimum-low",Fec::MinimumLow),
            ] {
                let a = format!("--encoder={encoder}");
                let b = format!("--fec={fec}");
                let expected = Ok(RunOptions { encoder:backend, fec:repair });
                assert_eq!(parse_args(["--dev-sck",&a,&b]), expected);
                assert_eq!(parse_args(["--dev-sck",&b,&a]), expected);
                assert_eq!(parse_args(["--dev-sck",&a]), Ok(RunOptions{encoder:backend,fec:Fec::Disabled}));
                assert_eq!(parse_args(["--dev-sck",&b]), Ok(RunOptions{encoder:Encoder::Auto,fec:repair}));
            }
        }
    }

    #[test]
    fn malformed_duplicate_or_nonexplicit_invocations_fail_closed() {
        for args in [
            vec![], vec!["--encoder=software"], vec!["--fec=adaptive"], vec!["--encoder=software","--dev-sck"],
            vec!["--dev-sck","--encoder=hardware"], vec!["--dev-sck","--encoder=preencoded"],
            vec!["--dev-sck","--encoder=Auto"], vec!["--dev-sck","--encoder=software","--encoder=auto"],
            vec!["--dev-sck","--fec=adaptive","--fec=disabled"], vec!["--dev-sck","--fec=unknown"],
            vec!["--dev-sck","--fec="], vec!["--dev-sck","--fec","adaptive"],
            vec!["--dev-sck","--dev-sck"], vec!["--dev-sck","--encoder="],
            vec!["--dev-sck","--encoder=software","--fec=adaptive","--extra"],
        ] { assert!(parse_args(args).is_err()); }
    }

    #[cfg(unix)]
    #[test]
    fn nonunicode_argument_rejected_without_echoing_contents() {
        use std::os::unix::ffi::OsStrExt;
        assert!(parse_args([OsStr::new("--dev-sck"), OsStr::from_bytes(&[0xff])]).is_err());
    }
}
