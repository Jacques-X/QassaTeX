//! The pixel size of a bitmap, read from its header.

/// Width and height of a PNG or JPEG, or `None` for any other bytes.
pub(crate) fn pixel_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let header = bytes.get(16..24)?;
        let width = u32::from_be_bytes(header[..4].try_into().ok()?);
        let height = u32::from_be_bytes(header[4..].try_into().ok()?);
        return Some((width, height));
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        return jpeg(bytes);
    }
    None
}

fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        while *bytes.get(at)? != 0xff {
            at += 1;
        }
        let marker = *bytes.get(at + 1)?;
        at += 2;
        match marker {
            0xff => at -= 1,
            // Fill bytes and markers without a length.
            0x00 | 0x01 | 0xd0..=0xd8 => {}
            0xd9 | 0xda => return None,
            // Start of frame, but not the DHT, JPG and DAC markers among them.
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                let frame = bytes.get(at + 3..at + 7)?;
                let height = u32::from(u16::from_be_bytes([frame[0], frame[1]]));
                let width = u32::from(u16::from_be_bytes([frame[2], frame[3]]));
                return Some((width, height));
            }
            _ => {
                let length =
                    usize::from(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
                at += length;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_header_gives_its_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(640u32.to_be_bytes());
        png.extend(480u32.to_be_bytes());
        assert_eq!(pixel_size(&png), Some((640, 480)));
        assert_eq!(pixel_size(&png[..20]), None);
    }

    #[test]
    fn a_jpeg_is_read_past_its_other_segments() {
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, b'J', b'F'];
        jpeg.extend([0xff, 0xc4, 0, 3, 0]);
        jpeg.extend([0xff, 0xc2, 0, 10, 8]);
        jpeg.extend(300u16.to_be_bytes());
        jpeg.extend(200u16.to_be_bytes());
        jpeg.extend([3, 0, 0]);
        assert_eq!(pixel_size(&jpeg), Some((200, 300)));
        assert_eq!(pixel_size(&jpeg[..14]), None);
    }

    #[test]
    fn other_bytes_have_no_size() {
        assert_eq!(pixel_size(b"image"), None);
        assert_eq!(pixel_size(&[0xff, 0xd8, 0xff, 0xd9]), None);
    }
}
