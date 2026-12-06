//! A JSON object codec, as small as the host's protocol needs it.
//!
//! The workspace has no serialization dependency and this protocol is flat: one
//! object of string, number and boolean fields per line. Strings are escaped on
//! the way out and unescaped on the way in; anything that is not a flat object is
//! a decode failure rather than a best effort, so a malformed request is refused
//! by the transport instead of reaching the loader as nonsense.

/// A string value, quoted and escaped.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One object, from field name to its JSON text (a string's decoded value, or the
/// bare token for numbers, booleans and null).
pub fn parse_object(text: &str) -> Option<Vec<(String, String)>> {
    let bytes = text.as_bytes();
    let mut i = skip_space(bytes, 0);
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    i = skip_space(bytes, i + 1);
    let mut fields = Vec::new();
    if bytes.get(i) == Some(&b'}') {
        return Some(fields);
    }
    loop {
        let (key, next) = parse_string(bytes, i)?;
        i = skip_space(bytes, next);
        if bytes.get(i) != Some(&b':') {
            return None;
        }
        i = skip_space(bytes, i + 1);
        let (value, next) = match bytes.get(i)? {
            b'"' => {
                let (s, next) = parse_string(bytes, i)?;
                (s, next)
            }
            _ => {
                let start = i;
                while i < bytes.len() && bytes[i] != b',' && bytes[i] != b'}' {
                    i += 1;
                }
                let token = text[start..i].trim();
                if !matches!(token, "true" | "false" | "null") && token.parse::<f64>().is_err() {
                    return None;
                }
                (token.to_owned(), i)
            }
        };
        fields.push((key, value));
        i = skip_space(bytes, next);
        match bytes.get(i)? {
            b',' => i = skip_space(bytes, i + 1),
            b'}' => return Some(fields),
            _ => return None,
        }
    }
}

pub fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str())
}

fn skip_space(bytes: &[u8], mut i: usize) -> usize {
    while matches!(bytes.get(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        i += 1;
    }
    i
}

fn parse_string(bytes: &[u8], mut i: usize) -> Option<(String, usize)> {
    if bytes.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    let mut out = String::new();
    while let Some(&ch) = bytes.get(i) {
        match ch {
            b'"' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                match bytes.get(i)? {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(bytes.get(i + 1..i + 5)?).ok()?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        out.push(char::from_u32(code)?);
                        i += 4;
                    }
                    _ => return None,
                }
                i += 1;
            }
            _ => {
                // A multi-byte UTF-8 sequence is copied as is; the input is a
                // `&str`, so the bytes are valid UTF-8 by construction.
                let rest = std::str::from_utf8(&bytes[i..]).ok()?;
                let ch = rest.chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_object_round_trips() {
        let line = format!(
            "{{\"op\":\"expand\",\"name\":\"Greet\\\"ing\",\"input\":\"fn main() {{}}\",\"n\":3,\"ok\":true}}"
        );
        let fields = parse_object(&line).expect("parses");
        assert_eq!(field(&fields, "op"), Some("expand"));
        assert_eq!(field(&fields, "name"), Some("Greet\"ing"));
        assert_eq!(field(&fields, "input"), Some("fn main() {}"));
        assert_eq!(field(&fields, "n"), Some("3"));
        assert_eq!(field(&fields, "ok"), Some("true"));
    }

    #[test]
    fn a_string_round_trips_through_quote() {
        let text = "a \"quoted\" \\ path\n\twith ünïcode";
        let line = format!("{{\"k\":{}}}", quote(text));
        let fields = parse_object(&line).expect("parses");
        assert_eq!(field(&fields, "k"), Some(text));
    }

    #[test]
    fn a_non_object_is_refused() {
        assert!(parse_object("[1,2]").is_none());
        assert!(parse_object("{\"k\": }").is_none());
    }
}
