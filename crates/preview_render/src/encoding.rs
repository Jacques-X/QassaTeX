//! Type1 built-in encoding extraction for fonts without an external `.enc`.

use crate::{RenderError, Resource};

pub(crate) fn type1_builtin(bytes: &[u8]) -> Option<Resource> {
    let cleartext = if bytes.len() >= 6 && bytes[..2] == [0x80, 0x01] {
        let length = u32::from_le_bytes(bytes[2..6].try_into().ok()?) as usize;
        bytes.get(6..6 + length)?
    } else {
        bytes
    };
    let text = String::from_utf8_lossy(cleartext);
    let body = text.get(text.find("/Encoding")?..)?;
    let body = &body[..body.find(" def").unwrap_or(body.len())];
    if body.contains("StandardEncoding") {
        return None;
    }
    let mut names = vec![".notdef".to_owned(); 256];
    let mut found = false;
    // A `/` starts a name even when glued on, as in hfbright's `dup 0/Gamma put`.
    let body = body.replace('/', " /");
    let mut tokens = body.split_whitespace();
    while let Some(token) = tokens.next() {
        if token != "dup" {
            continue;
        }
        let (Some(code), Some(name), Some(put)) = (tokens.next(), tokens.next(), tokens.next())
        else {
            break;
        };
        let (Ok(code), Some(name)) = (code.parse::<usize>(), name.strip_prefix('/')) else {
            continue;
        };
        if code < names.len() && put == "put" {
            names[code] = name.to_owned();
            found = true;
        }
    }
    found.then(|| Resource::from_bytes(format!("[ /{} ]", names.join(" /")).into_bytes()))
}

pub(crate) fn parse_encoding(bytes: &[u8]) -> Result<Vec<String>, RenderError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| RenderError::Backend("font encoding is not UTF-8/ASCII".into()))?;
    // Comments may hold names, as in cm-super-t1.enc's "/germandbls % or /germandbls.alt".
    let text = text
        .lines()
        .map(|line| line.split('%').next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let start = text
        .find('[')
        .ok_or_else(|| RenderError::Backend("font encoding has no vector".into()))?;
    let end = text[start + 1..]
        .find(']')
        .map(|offset| start + 1 + offset)
        .ok_or_else(|| RenderError::Backend("font encoding vector is unterminated".into()))?;
    let mut names: Vec<String> = text[start + 1..end]
        .split_whitespace()
        .filter_map(|token| token.strip_prefix('/'))
        .map(str::to_owned)
        .collect();
    if names.is_empty() || names.len() > 256 {
        return Err(RenderError::Backend(
            "font encoding vector has invalid length".into(),
        ));
    }
    names.resize(256, ".notdef".into());
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_vector_with_glued_name_tokens() {
        let resource = type1_builtin(
            b"/Encoding 256 array\n 0 1 255 { 1 index exch /.notdef put} for\ndup 0/Gamma put\ndup 1/Delta put\nreadonly def",
        )
        .unwrap();
        let text = std::str::from_utf8(&resource.bytes).unwrap();
        assert_eq!(text.split_whitespace().nth(1), Some("/Gamma"));
        assert_eq!(text.split_whitespace().nth(2), Some("/Delta"));
    }

    #[test]
    fn extracts_custom_type1_vector() {
        let resource = type1_builtin(
            b"/Encoding 256 array\ndup 15 /bullet put\ndup 3 /asteriskmath put\nreadonly def",
        )
        .unwrap();
        let text = std::str::from_utf8(&resource.bytes).unwrap();
        assert_eq!(text.split_whitespace().nth(4), Some("/asteriskmath"));
        assert_eq!(text.split_whitespace().nth(16), Some("/bullet"));
    }

    #[test]
    fn encoding_comments_hide_names_and_brackets() {
        let names = parse_encoding(
            b"% header with a stray ] bracket\n\
              /T1Encoding [\n\
              % 0x00\n\
              /grave\n\
              /germandbls % or /germandbls.alt\n\
              ] def\n",
        )
        .unwrap();
        assert_eq!(names[0], "grave");
        assert_eq!(names[1], "germandbls");
        assert_eq!(names[2], ".notdef");
        assert_eq!(names.len(), 256);
    }
}
