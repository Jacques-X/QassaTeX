//! What a font file says about itself, read without a font library.

use qassatex_preview_protocol::drawing::FontFormat;

/// The names and kind of one face of a font file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct FontInfo {
    pub(crate) format: Option<FontFormat>,
    pub(crate) postscript_name: Option<String>,
    pub(crate) family: Option<String>,
}

const NAME_FAMILY: u16 = 1;
const NAME_POSTSCRIPT: u16 = 6;
const NAME_TYPOGRAPHIC_FAMILY: u16 = 16;

fn be16(bytes: &[u8], at: usize) -> Option<usize> {
    let pair: [u8; 2] = bytes.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(usize::from(u16::from_be_bytes(pair)))
}

fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    let quad: [u8; 4] = bytes.get(at..at.checked_add(4)?)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(quad)).ok()
}

/// Read `bytes` as an sfnt font or a Type 1 program, taking face `face_index` of a collection.
pub(crate) fn inspect(bytes: &[u8], face_index: u32) -> FontInfo {
    match bytes.get(..4) {
        Some(b"ttcf" | b"OTTO" | [0, 1, 0, 0] | b"true") => {
            sfnt(bytes, face_index).unwrap_or(FontInfo {
                format: Some(FontFormat::Unknown),
                ..FontInfo::default()
            })
        }
        _ if is_type1(bytes) => type1(bytes),
        _ => FontInfo {
            format: Some(FontFormat::Unknown),
            ..FontInfo::default()
        },
    }
}

fn is_type1(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x80, 0x01])
        || bytes.starts_with(b"%!PS-AdobeFont")
        || bytes.starts_with(b"%!FontType1")
}

fn sfnt(bytes: &[u8], face_index: u32) -> Option<FontInfo> {
    let start = if bytes.starts_with(b"ttcf") {
        let count = be32(bytes, 8)?;
        let face = usize::try_from(face_index).ok()?;
        if face >= count {
            return None;
        }
        be32(bytes, 12usize.checked_add(face.checked_mul(4)?)?)?
    } else {
        0
    };
    let format = if bytes.get(start..start + 4)? == b"OTTO" {
        FontFormat::OpenType
    } else {
        FontFormat::TrueType
    };
    let tables = be16(bytes, start + 4)?;
    let name_table = (0..tables).find_map(|table| {
        let record = start.checked_add(12)?.checked_add(table.checked_mul(16)?)?;
        (bytes.get(record..record + 4)? == b"name").then(|| be32(bytes, record + 8))?
    })?;
    let count = be16(bytes, name_table + 2)?;
    let strings = name_table.checked_add(be16(bytes, name_table + 4)?)?;
    // Windows English first, then any Unicode or Mac Roman record of the id.
    let find = |id: u16| {
        let mut best: Option<(u8, String)> = None;
        for record in 0..count {
            let at = name_table + 6 + record * 12;
            if be16(bytes, at + 6)? != usize::from(id) {
                continue;
            }
            let (platform, language) = (be16(bytes, at)?, be16(bytes, at + 4)?);
            let rank = match (platform, language) {
                (3, 0x409) => 0,
                (3, _) | (0, _) => 1,
                (1, _) => 2,
                _ => continue,
            };
            if best.as_ref().is_some_and(|(held, _)| *held <= rank) {
                continue;
            }
            let length = be16(bytes, at + 8)?;
            let offset = strings.checked_add(be16(bytes, at + 10)?)?;
            let raw = bytes.get(offset..offset.checked_add(length)?)?;
            let text = if platform == 1 {
                raw.iter().map(|&byte| char::from(byte)).collect()
            } else {
                let units: Vec<u16> = raw
                    .chunks_exact(2)
                    .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                    .collect();
                String::from_utf16(&units).ok()?
            };
            best = Some((rank, text));
        }
        best.map(|(_, text)| text)
    };
    Some(FontInfo {
        format: Some(format),
        postscript_name: find(NAME_POSTSCRIPT),
        family: find(NAME_TYPOGRAPHIC_FAMILY).or_else(|| find(NAME_FAMILY)),
    })
}

fn type1(bytes: &[u8]) -> FontInfo {
    let cleartext = if bytes.starts_with(&[0x80, 0x01]) {
        let length = bytes
            .get(2..6)
            .and_then(|raw| <[u8; 4]>::try_from(raw).ok());
        length
            .and_then(|raw| usize::try_from(u32::from_le_bytes(raw)).ok())
            .and_then(|length| bytes.get(6..6usize.saturating_add(length)))
            .unwrap_or(&[])
    } else {
        bytes
    };
    let text = String::from_utf8_lossy(cleartext);
    let after = |key: &str| text.find(key).map(|at| &text[at + key.len()..]);
    let postscript_name = after("/FontName")
        .and_then(|rest| rest.trim_start().strip_prefix('/'))
        .map(|rest| rest.split_whitespace().next().unwrap_or("").to_owned())
        .filter(|name| !name.is_empty());
    let family = after("/FamilyName")
        .and_then(|rest| rest.trim_start().strip_prefix('('))
        .and_then(|rest| rest.split_once(')'))
        .map(|(name, _)| name.to_owned())
        .filter(|name| !name.is_empty());
    FontInfo {
        format: Some(FontFormat::Type1),
        postscript_name,
        family,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An sfnt with a `name` table holding the given `(platform, language, id, text)` records.
    fn sfnt_with(tag: &[u8; 4], names: &[(u16, u16, u16, &[u8])]) -> Vec<u8> {
        let mut strings: Vec<u8> = Vec::new();
        let mut records = Vec::new();
        for &(platform, language, id, text) in names {
            for value in [
                platform,
                0,
                language,
                id,
                u16::try_from(text.len()).unwrap(),
                u16::try_from(strings.len()).unwrap(),
            ] {
                records.extend(value.to_be_bytes());
            }
            strings.extend(text);
        }
        let mut table = vec![0, 0];
        table.extend(u16::try_from(names.len()).unwrap().to_be_bytes());
        table.extend(u16::try_from(6 + records.len()).unwrap().to_be_bytes());
        table.extend(records);
        table.extend(strings);
        let mut font = tag.to_vec();
        font.extend(1u16.to_be_bytes());
        font.extend([0; 6]);
        font.extend(b"name");
        font.extend([0; 4]);
        font.extend(28u32.to_be_bytes());
        font.extend(u32::try_from(table.len()).unwrap().to_be_bytes());
        font.extend(table);
        font
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    #[test]
    fn an_opentype_font_gives_its_postscript_and_typographic_family_names() {
        let font = sfnt_with(
            b"OTTO",
            &[
                (3, 0x409, 1, &utf16("Latin Modern Roman 10")),
                (3, 0x409, 6, &utf16("LMRoman10-Regular")),
                (3, 0x409, 16, &utf16("Latin Modern Roman")),
            ],
        );
        assert_eq!(
            inspect(&font, 0),
            FontInfo {
                format: Some(FontFormat::OpenType),
                postscript_name: Some("LMRoman10-Regular".into()),
                family: Some("Latin Modern Roman".into()),
            }
        );
    }

    #[test]
    fn english_windows_names_win_over_other_records_and_mac_roman_is_read() {
        let font = sfnt_with(
            &[0, 1, 0, 0],
            &[
                (1, 0, 6, b"Mac-Name"),
                (3, 0x407, 6, &utf16("German-Name")),
                (3, 0x409, 6, &utf16("English-Name")),
                (1, 0, 1, b"Family"),
            ],
        );
        let info = inspect(&font, 0);
        assert_eq!(info.format, Some(FontFormat::TrueType));
        assert_eq!(info.postscript_name.as_deref(), Some("English-Name"));
        assert_eq!(info.family.as_deref(), Some("Family"));
    }

    #[test]
    fn a_face_of_a_collection_is_found_by_its_index() {
        let face = sfnt_with(b"OTTO", &[(3, 0x409, 6, &utf16("Second"))]);
        // The collection header points at the face, which is copied after it with its
        // table offset moved by the header's length.
        let mut collection = b"ttcf".to_vec();
        collection.extend([0, 1, 0, 0]);
        collection.extend(2u32.to_be_bytes());
        collection.extend(1u32.to_be_bytes());
        collection.extend(20u32.to_be_bytes());
        let mut moved = face.clone();
        let offset = u32::from_be_bytes(moved[20..24].try_into().unwrap()) + 20;
        moved[20..24].copy_from_slice(&offset.to_be_bytes());
        collection.extend(moved);
        assert_eq!(
            inspect(&collection, 1).postscript_name.as_deref(),
            Some("Second")
        );
        assert_eq!(inspect(&collection, 2).format, Some(FontFormat::Unknown));
    }

    #[test]
    fn a_type1_program_names_itself_in_its_cleartext() {
        let clear = b"%!PS-AdobeFont-1.0: CMR10\n/FontName /CMR10 def\n/FamilyName (Computer Modern) readonly def\n";
        let mut pfb = vec![0x80, 0x01];
        pfb.extend(u32::try_from(clear.len()).unwrap().to_le_bytes());
        pfb.extend(clear);
        let expected = FontInfo {
            format: Some(FontFormat::Type1),
            postscript_name: Some("CMR10".into()),
            family: Some("Computer Modern".into()),
        };
        assert_eq!(inspect(&pfb, 0), expected);
        assert_eq!(inspect(clear, 0), expected);
    }

    #[test]
    fn anything_else_is_unknown_and_truncated_fonts_do_not_panic() {
        let unknown = FontInfo {
            format: Some(FontFormat::Unknown),
            ..FontInfo::default()
        };
        assert_eq!(inspect(b"font-data", 0), unknown);
        assert_eq!(inspect(b"", 0), unknown);
        assert_eq!(inspect(b"OTTO\0\x01", 0), unknown);
        let font = sfnt_with(b"OTTO", &[(3, 0x409, 6, &utf16("Cut"))]);
        for length in 0..font.len() {
            inspect(&font[..length], 0);
        }
    }
}
