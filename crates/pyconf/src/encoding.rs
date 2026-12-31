//! The text of a module's bytes, decoded as Python decodes a source file: by
//! its byte order mark, else by the coding cookie in its first or second line
//! (PEP 263), else as UTF-8.

use std::fmt;

/// Why the bytes of a module are no text this crate can read, and the line,
/// counted from one, that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub kind: DecodeErrorKind,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeErrorKind {
    /// The cookie names an encoding that is not one of UTF-8, ASCII, Latin-1
    /// and Windows-1252. Python may well know it.
    UnknownEncoding(String),
    /// A cookie naming something else than UTF-8 after a UTF-8 byte order
    /// mark, which Python refuses.
    ConflictsWithBom(String),
    /// A byte that the encoding does not define.
    InvalidBytes(&'static str),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let line = self.line;
        match &self.kind {
            DecodeErrorKind::UnknownEncoding(name) => write!(
                f,
                "line {line} declares the encoding `{name}`, which rinx does not read (it reads \
                 UTF-8, ASCII, Latin-1 and Windows-1252)"
            ),
            DecodeErrorKind::ConflictsWithBom(name) => write!(
                f,
                "line {line} declares the encoding `{name}`, but the file starts with a UTF-8 \
                 byte order mark"
            ),
            DecodeErrorKind::InvalidBytes(encoding) => write!(
                f,
                "line {line} holds bytes that are not valid {encoding}; save the file as UTF-8, or \
                 declare its encoding in the first line, as `# coding: latin-1`"
            ),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Encoding {
    Utf8,
    Ascii,
    Latin1,
    Windows1252,
}

const UTF8_BOM: &[u8] = b"\xef\xbb\xbf";

/// The text of the module `bytes` holds, without a byte order mark.
///
/// # Errors
///
/// When the module declares an encoding this crate does not read, or one that
/// contradicts its byte order mark, or holds bytes its encoding does not have.
pub fn decode_source(bytes: &[u8]) -> Result<String, DecodeError> {
    let (has_bom, bytes) = match bytes.strip_prefix(UTF8_BOM) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let encoding = match find_coding_cookie(bytes) {
        None => Encoding::Utf8,
        Some((name, line)) => match find_encoding(name) {
            // Python wants the mark's own name here, so not even `utf8`.
            _ if has_bom && normalize_as_tokenizer(name) != "utf-8" => {
                return Err(DecodeError {
                    kind: DecodeErrorKind::ConflictsWithBom(name.to_string()),
                    line,
                });
            }
            Some(encoding) => encoding,
            None => {
                return Err(DecodeError {
                    kind: DecodeErrorKind::UnknownEncoding(name.to_string()),
                    line,
                });
            }
        },
    };
    decode_as(bytes, encoding)
}

/// The encoding the cookie of `bytes` names, and the line it is on: the first
/// line, or the second if the first is blank or a comment.
fn find_coding_cookie(bytes: &[u8]) -> Option<(&str, u32)> {
    let mut lines = bytes.split(|byte| *byte == b'\n');
    let first = lines.next()?;
    if let Some(name) = read_coding_cookie(first) {
        return Some((name, 1));
    }
    matches!(trim_indentation(first).first(), None | Some(b'#' | b'\r'))
        .then(|| lines.next().and_then(read_coding_cookie))
        .flatten()
        .map(|name| (name, 2))
}

/// The name in `line` if it is a comment matching `coding[:=][ \t]*name`.
fn read_coding_cookie(line: &[u8]) -> Option<&str> {
    let comment = trim_indentation(line).strip_prefix(b"#")?;
    (0..comment.len()).find_map(|at| {
        let rest = comment[at..].strip_prefix(b"coding")?;
        let rest = rest
            .strip_prefix(b":")
            .or_else(|| rest.strip_prefix(b"="))?;
        let name = trim_indentation(rest);
        let length = name
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(byte))
            .count();
        std::str::from_utf8(&name[..length])
            .ok()
            .filter(|name| !name.is_empty())
    })
}

fn trim_indentation(line: &[u8]) -> &[u8] {
    let start = line
        .iter()
        .position(|byte| !b" \t\x0c".contains(byte))
        .unwrap_or(line.len());
    &line[start..]
}

/// `name` as Python's tokenizer rewrites it before looking it up, which gives
/// the spellings of UTF-8 and Latin-1 with any suffix (`latin-1-unix`) one
/// name each.
fn normalize_as_tokenizer(name: &str) -> String {
    let start: String = name
        .chars()
        .take(12)
        .map(|c| {
            if c == '_' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let is = |base: &str| {
        start
            .strip_prefix(base)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    };
    if is("utf-8") {
        "utf-8".to_string()
    } else if ["latin-1", "iso-8859-1", "iso-latin-1"].into_iter().any(is) {
        "iso-8859-1".to_string()
    } else {
        name.to_string()
    }
}

/// The encoding `name` stands for, by the aliases of Python's codecs, which
/// ignore case and take any punctuation but `.` for the same.
fn find_encoding(name: &str) -> Option<Encoding> {
    let key = normalize_as_tokenizer(name)
        .to_ascii_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    match key.as_str() {
        "utf_8" | "utf8" | "u8" | "utf" | "cp65001" => Some(Encoding::Utf8),
        "ascii" | "us_ascii" | "us" | "646" | "ansi_x3.4_1968" => Some(Encoding::Ascii),
        "iso_8859_1" | "iso8859_1" | "iso8859" | "8859" | "latin_1" | "latin1" | "latin" | "l1"
        | "cp819" => Some(Encoding::Latin1),
        "cp1252" | "windows_1252" | "1252" => Some(Encoding::Windows1252),
        _ => None,
    }
}

fn decode_as(bytes: &[u8], encoding: Encoding) -> Result<String, DecodeError> {
    let invalid = |name: &'static str, valid: usize| DecodeError {
        kind: DecodeErrorKind::InvalidBytes(name),
        line: line_of_offset(bytes, valid),
    };
    match encoding {
        Encoding::Utf8 => std::str::from_utf8(bytes)
            .map(str::to_string)
            .map_err(|error| invalid("UTF-8", error.valid_up_to())),
        Encoding::Ascii => match bytes.iter().position(|byte| !byte.is_ascii()) {
            Some(at) => Err(invalid("ASCII", at)),
            None => Ok(bytes.iter().copied().map(char::from).collect()),
        },
        Encoding::Latin1 => Ok(bytes.iter().copied().map(char::from).collect()),
        Encoding::Windows1252 => bytes
            .iter()
            .enumerate()
            .map(|(at, byte)| decode_windows_1252(*byte).ok_or_else(|| invalid("Windows-1252", at)))
            .collect(),
    }
}

/// The character `byte` is in Windows-1252, which is Latin-1 but for the
/// range 0x80–0x9F, five bytes of which stand for nothing.
fn decode_windows_1252(byte: u8) -> Option<char> {
    const HIGH: [char; 32] = [
        '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0',
        '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => Some(HIGH[usize::from(byte - 0x80)]).filter(|c| *c != '\0'),
        _ => Some(char::from(byte)),
    }
}

fn line_of_offset(bytes: &[u8], offset: usize) -> u32 {
    let breaks = bytes
        .iter()
        .take(offset)
        .filter(|byte| **byte == b'\n')
        .count();
    u32::try_from(breaks + 1).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_source_without_a_cookie_reads_utf_8() {
        // Given / When / Then
        assert_eq!(
            decode_source("x = 'é'\n".as_bytes()),
            Ok("x = 'é'\n".into())
        );
    }

    #[test]
    fn test_decode_source_leaves_out_a_byte_order_mark() {
        // Given — with and without a cookie naming UTF-8
        for rest in ["x = 'é'\n", "# coding: UTF_8\nx = 'é'\n"] {
            let bytes = [UTF8_BOM, rest.as_bytes()].concat();

            // When / Then
            assert_eq!(decode_source(&bytes), Ok(rest.to_string()));
        }
    }

    #[test]
    fn test_decode_source_follows_each_spelling_of_latin_1() {
        for name in [
            "latin-1",
            "Latin_1",
            "latin1",
            "l1",
            "iso-8859-1",
            "ISO8859-1",
            "iso-latin-1-unix",
            "cp819",
        ] {
            // Given
            let bytes = [
                format!("# -*- coding: {name} -*-\n").as_bytes(),
                b"x = '\xe9'\n",
            ]
            .concat();

            // When
            let text = decode_source(&bytes);

            // Then
            assert!(text.is_ok_and(|text| text.ends_with("x = 'é'\n")), "{name}");
        }
    }

    #[test]
    fn test_decode_source_reads_a_cookie_in_the_second_line() {
        // Given — after a shebang, and after a blank line
        for first in ["#!/usr/bin/env python", "", "  \r"] {
            let bytes = [
                first.as_bytes(),
                b"\n# vim: set fileencoding=latin-1 :\n\xe9",
            ]
            .concat();

            // When / Then
            assert!(
                decode_source(&bytes).is_ok_and(|text| text.ends_with('é')),
                "{first:?}"
            );
        }
    }

    #[test]
    fn test_decode_source_ignores_a_cookie_after_code_or_below_the_second_line() {
        for bytes in [
            &b"y = 1\n# coding: latin-1\nx = '\xe9'\n"[..],
            b"#\n#\n# coding: latin-1\nx = '\xe9'\n",
        ] {
            // When / Then
            assert_eq!(
                decode_source(bytes).map_err(|error| error.kind),
                Err(DecodeErrorKind::InvalidBytes("UTF-8"))
            );
        }
    }

    #[test]
    fn test_decode_source_reads_windows_1252() {
        // Given / When / Then
        assert_eq!(
            decode_source(b"# coding: windows-1252\n\x80\x96\xe9"),
            Ok("# coding: windows-1252\n€–é".into())
        );
    }

    #[test]
    fn test_decode_source_refuses_an_unknown_encoding() {
        // Given / When / Then
        assert_eq!(
            decode_source(b"#!python\n# coding: shift_jis\n"),
            Err(DecodeError {
                kind: DecodeErrorKind::UnknownEncoding("shift_jis".into()),
                line: 2
            })
        );
    }

    #[test]
    fn test_decode_source_refuses_a_cookie_contradicting_the_byte_order_mark() {
        for name in ["latin-1", "utf8"] {
            // Given
            let bytes = [UTF8_BOM, format!("# coding: {name}\n").as_bytes()].concat();

            // When / Then
            assert_eq!(
                decode_source(&bytes).map_err(|error| error.kind),
                Err(DecodeErrorKind::ConflictsWithBom(name.into()))
            );
        }
    }

    #[test]
    fn test_decode_error_says_how_to_fix_invalid_bytes() {
        // Given
        let error = decode_source(b"x = '\xe9'\n").expect_err("no UTF-8");

        // When
        let message = error.to_string();

        // Then
        assert!(message.contains("save the file as UTF-8"), "{message}");
        assert!(message.contains("`# coding: latin-1`"), "{message}");
    }

    #[test]
    fn test_decode_source_names_the_line_of_bytes_its_encoding_lacks() {
        for (bytes, encoding) in [
            (&b"x = 1\ny = '\xe9'\n"[..], "UTF-8"),
            (b"# coding: ascii\ny = '\xe9'\n", "ASCII"),
            (b"# coding: cp1252\ny = '\x81'\n", "Windows-1252"),
        ] {
            // When / Then
            assert_eq!(
                decode_source(bytes),
                Err(DecodeError {
                    kind: DecodeErrorKind::InvalidBytes(encoding),
                    line: 2
                })
            );
        }
    }
}
