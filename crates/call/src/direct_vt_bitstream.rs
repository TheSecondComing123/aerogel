//! AVCC access units from VideoToolbox, converted for LiveKit H.264 passthrough.
pub(crate) const MAX_ACCESS_UNIT: usize = 16 * 1024 * 1024;
const START: &[u8] = &[0, 0, 0, 1];

/// Check the complete length-prefixed sample, identify actual IDR NALs (not
/// merely sync attachments), and prepend the format description's SPS/PPS on IDRs.
pub(crate) fn avcc_to_annex_b(
    input: &[u8],
    length_size: usize,
    params: &[&[u8]],
) -> Result<(Vec<u8>, bool), &'static str> {
    if !matches!(length_size, 1 | 2 | 4) || input.is_empty() || input.len() > MAX_ACCESS_UNIT {
        return Err("invalid AVCC sample");
    }
    let mut nals = Vec::new();
    let mut pos = 0;
    let mut idr = false;
    let mut delta = false;
    let mut total = 0usize;
    while pos < input.len() {
        if nals.len() >= 4096 {
            return Err("too many NAL units");
        }
        let size_bytes = input
            .get(pos..pos + length_size)
            .ok_or("short NAL length")?;
        let size = size_bytes
            .iter()
            .fold(0usize, |n, b| (n << 8) | usize::from(*b));
        pos += length_size;
        let end = pos.checked_add(size).ok_or("NAL length overflow")?;
        let nal = input.get(pos..end).ok_or("short NAL payload")?;
        let kind = nal_type(nal)?;
        if !matches!(kind, 1 | 5 | 6 | 7 | 8 | 9 | 12) {
            return Err("unsupported H.264 NAL type");
        }
        idr |= kind == 5;
        delta |= kind == 1;
        total = total.checked_add(4 + size).ok_or("access unit overflow")?;
        nals.push(nal);
        pos = end;
    }
    if idr == delta {
        return Err("expected exactly one VCL frame type");
    }
    let mut selected = Vec::new();
    if idr {
        let mut sps = false;
        let mut pps = false;
        for &param in params {
            if param.len() > 64 * 1024 {
                return Err("oversized parameter set");
            }
            match nal_type(param)? {
                7 => sps = true,
                8 => pps = true,
                _ => continue,
            }
            total = total
                .checked_add(4 + param.len())
                .ok_or("access unit overflow")?;
            selected.push(param);
        }
        if !sps || !pps {
            return Err("IDR without format description SPS/PPS");
        }
    }
    if total > MAX_ACCESS_UNIT {
        return Err("Annex B access unit too large");
    }
    let mut result = Vec::with_capacity(total);
    // An initial AUD, if present, should remain first. The remaining NALs
    // include the in-band bytes unchanged; extra in-band SPS/PPS may be valid.
    let first_is_aud = nals.first().is_some_and(|nal| nal[0] & 31 == 9);
    if first_is_aud {
        result.extend_from_slice(START);
        result.extend_from_slice(nals.remove(0));
    }
    for nal in selected.into_iter().chain(nals) {
        result.extend_from_slice(START);
        result.extend_from_slice(nal);
    }
    Ok((result, idr))
}

fn nal_type(nal: &[u8]) -> Result<u8, &'static str> {
    let header = *nal.first().ok_or("empty NAL")?;
    if header & 0x80 != 0 {
        return Err("invalid forbidden bit");
    }
    Ok(header & 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SPS: &[u8] = &[0x67, 0x42, 0xe0, 0x2a];
    const PPS: &[u8] = &[0x68, 0x80];
    #[test]
    fn idr_has_parameter_sets() {
        let (out, key) = avcc_to_annex_b(&[0, 0, 0, 2, 0x65, 0xff], 4, &[SPS, PPS]).unwrap();
        assert!(key);
        assert_eq!(out, [START, SPS, START, PPS, START, &[0x65, 0xff]].concat());
    }
    #[test]
    fn delta_preserves_slices() {
        let (out, key) = avcc_to_annex_b(&[0, 2, 0x41, 0x11, 0, 2, 0x41, 0x22], 2, &[]).unwrap();
        assert!(!key);
        assert_eq!(out, [START, &[0x41, 0x11], START, &[0x41, 0x22]].concat());
    }
    #[test]
    fn aud_remains_first() {
        let (out, key) = avcc_to_annex_b(&[2, 9, 0x10, 2, 0x65, 3], 1, &[SPS, PPS]).unwrap();
        assert!(key);
        assert_eq!(
            out,
            [START, &[9, 0x10], START, SPS, START, PPS, START, &[0x65, 3]].concat()
        );
    }
    #[test]
    fn reject_broken_units() {
        for bytes in [
            &[0, 0, 0, 0][..],
            &[0, 0, 0, 9, 0x65, 2],
            &[0, 0, 0],
            &[0, 0, 0, 2, 0x81, 1],
            &[0, 0, 0, 1, 0x06],
            &[0, 0, 0, 1, 0x65, 0, 0, 0, 1, 0x41],
        ] {
            assert!(avcc_to_annex_b(bytes, 4, &[SPS, PPS]).is_err());
        }
        assert!(avcc_to_annex_b(&[1, 0x65], 1, &[SPS]).is_err());
        assert!(avcc_to_annex_b(&[1, 0x65], 3, &[SPS, PPS]).is_err());
    }
}
