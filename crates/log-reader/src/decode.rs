//! File bytes to text, and text to lines.

/// How a log file's bytes are encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl Encoding {
    /// Reads the byte order mark at the start of a file. Returns the encoding and the length
    /// of the mark. Chat logs are UTF-16 with a mark (`FF FE` little endian, `FE FF` big
    /// endian); anything without one is UTF-8 (a UTF-8 mark `EF BB BF` is skipped).
    pub fn detect(bytes: &[u8]) -> (Encoding, usize) {
        match bytes {
            [0xFF, 0xFE, ..] => (Encoding::Utf16Le, 2),
            [0xFE, 0xFF, ..] => (Encoding::Utf16Be, 2),
            [0xEF, 0xBB, 0xBF, ..] => (Encoding::Utf8, 3),
            _ => (Encoding::Utf8, 0),
        }
    }

    /// Decodes bytes that follow the byte order mark. Bad bytes become U+FFFD instead of
    /// failing; for UTF-16 a trailing odd byte (half a unit) is ignored.
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Encoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Encoding::Utf16Le => utf16(bytes, u16::from_le_bytes),
            Encoding::Utf16Be => utf16(bytes, u16::from_be_bytes),
        }
    }

    /// Length of `bytes` up to and including the last `\n`, i.e. the part made of complete
    /// lines. `bytes` must start on a character boundary (for UTF-16: an even offset after
    /// the byte order mark). Returns 0 when there is no complete line yet.
    pub fn complete_len(self, bytes: &[u8]) -> usize {
        let newline = match self {
            Encoding::Utf8 => return bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1),
            Encoding::Utf16Le => [0x0A, 0x00],
            Encoding::Utf16Be => [0x00, 0x0A],
        };
        let units = bytes.as_chunks::<2>().0;
        units.iter().rposition(|&u| u == newline).map_or(0, |i| (i + 1) * 2)
    }
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&c| unit(c)).collect();
    String::from_utf16_lossy(&units)
}

/// Decodes a whole log file (see [`Encoding::detect`]).
pub fn decode(bytes: &[u8]) -> String {
    let (encoding, bom) = Encoding::detect(bytes);
    encoding.decode(&bytes[bom..])
}

/// Splits text into lines the same way Python's `str.splitlines()` does, so line counts match
/// the reference test (`tools/test_fixtures.py`): `\r\n`, `\r`, `\n` and the other Unicode line
/// breaks end a line; a final line break does not start an empty line.
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if is_line_break(c) {
            lines.push(&text[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' {
                if let Some(&(j, '\n')) = chars.peek() {
                    chars.next();
                    end = j + 1;
                }
            }
            start = end;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{1C}' | '\u{1D}' | '\u{1E}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16le_with_bom(s: &str) -> Vec<u8> {
        let mut out = vec![0xFF, 0xFE];
        for u in s.encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out
    }

    #[test]
    fn utf16_le_with_bom() {
        assert_eq!(decode(&utf16le_with_bom("Listener: A\r\n")), "Listener: A\r\n");
    }

    #[test]
    fn utf16_be_with_bom() {
        let mut bytes = vec![0xFE, 0xFF];
        for u in "Hi".encode_utf16() {
            bytes.extend_from_slice(&u.to_be_bytes());
        }
        assert_eq!(decode(&bytes), "Hi");
    }

    #[test]
    fn utf8_with_and_without_bom() {
        assert_eq!(decode(b"abc"), "abc");
        assert_eq!(decode(b"\xEF\xBB\xBFabc"), "abc");
    }

    #[test]
    fn complete_len_stops_after_last_newline() {
        assert_eq!(Encoding::Utf8.complete_len(b"a\r\nb\r\nc"), 6);
        assert_eq!(Encoding::Utf8.complete_len(b"abc"), 0);
        let le = &utf16le_with_bom("a\r\nb")[2..];
        assert_eq!(Encoding::Utf16Le.complete_len(le), 6);
        // U+0A00 (bytes 00 0A in LE) is not a newline.
        assert_eq!(Encoding::Utf16Le.complete_len(&[0x00, 0x0A, 0x41, 0x00]), 0);
        // A half unit at the end is not counted.
        assert_eq!(Encoding::Utf16Le.complete_len(&[0x0A, 0x00, 0x41]), 2);
    }

    #[test]
    fn split_like_python() {
        assert_eq!(split_lines("a\r\nb\rc\nd"), ["a", "b", "c", "d"]);
        assert_eq!(split_lines("a\r\n\r\nb\r\n"), ["a", "", "b"]);
        assert_eq!(split_lines(""), Vec::<&str>::new());
        assert_eq!(split_lines("a\u{2028}b"), ["a", "b"]);
    }
}
