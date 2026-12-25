// Read only the leading, verified bytes of fast-start MP4/MOV files.
// A large moov box may extend beyond this prefix even when mvhd fits.
fn payload<'a>(mut bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    loop {
        let size = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        let name = bytes.get(4..8)?;
        if size < 8 {
            return None;
        }
        if name == kind {
            return bytes.get(8..size.min(bytes.len()));
        }
        bytes = bytes.get(size..)?;
    }
}

pub(super) fn average_rate(prefix: &[u8], length: u64) -> Option<u64> {
    let header = payload(payload(prefix, b"moov")?, b"mvhd")?;
    let (scale, ticks) = match *header.first()? {
        0 => {
            let duration = u32::from_be_bytes(header.get(16..20)?.try_into().ok()?);
            if duration == u32::MAX {
                return None;
            }
            (&header[12..16], u64::from(duration))
        }
        1 => {
            let duration = u64::from_be_bytes(header.get(24..32)?.try_into().ok()?);
            if duration == u64::MAX {
                return None;
            }
            (&header[20..24], duration)
        }
        _ => return None,
    };
    let scale = u32::from_be_bytes(scale.try_into().ok()?);
    let rate = (u128::from(length) * u128::from(scale)).checked_div(u128::from(ticks))?;
    (1024..=128 * 1024 * 1024)
        .contains(&rate)
        .then_some(rate as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_movie_header_versions_and_rejects_truncation() {
        for version in [0u8, 1] {
            let mut bytes = b"\0\0\0\x08ftyp\0\x01\0\0moov\0\0\0\x70mvhd".to_vec();
            bytes.push(version);
            bytes.extend(vec![0; if version == 0 { 11 } else { 19 }]);
            bytes.extend(1000u32.to_be_bytes());
            if version == 1 {
                bytes.extend([0; 4]);
            }
            bytes.extend(30000u32.to_be_bytes());
            assert_eq!(average_rate(&bytes, 3_000_000), Some(100_000));
            for i in 0..bytes.len() {
                assert_eq!(average_rate(&bytes[..i], 3_000_000), None);
            }
            bytes.extend([0; 4]);
            bytes[8..12].copy_from_slice(&0u32.to_be_bytes());
            assert_eq!(average_rate(&bytes, 3_000_000), None);
        }
    }
}
