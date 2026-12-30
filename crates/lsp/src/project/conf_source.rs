//! The text of a `conf.py`, decoded as Python decodes it — what the editor and
//! a migration both read.

use std::fs;
use std::path::Path;

use rinx_ast::{Diagnostic, DiagnosticCode, Position, Span};
use rinx_pyconf::decode_source;

/// The text of a `conf.py`.
#[derive(Debug)]
pub(crate) struct ConfSource {
    /// The file's text, what positions in it count in. Where `fault` is set it
    /// only stands for the file: each byte is the Latin-1 character of its
    /// value, which keeps files differing in any byte apart, as telling whether
    /// a run of `conf.py` is current needs. No setting is to be read from it.
    pub(crate) text: String,
    /// Why the file could not be read, to report on it.
    pub(crate) fault: Option<Diagnostic>,
}

/// Reads the `conf.py` at `path`.
pub(crate) fn read_conf_source(path: &Path) -> ConfSource {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return ConfSource {
                text: String::new(),
                fault: Some(Diagnostic::without_span(
                    DiagnosticCode::ConfFileUnreadable,
                    unreadable_message(&error.to_string()),
                )),
            };
        }
    };
    match decode_source(&bytes) {
        Ok(text) => ConfSource { text, fault: None },
        Err(error) => {
            let line = Position::new(error.line, 1);
            ConfSource {
                text: bytes.iter().copied().map(char::from).collect(),
                fault: Some(Diagnostic::new(
                    DiagnosticCode::ConfFileUnreadable,
                    unreadable_message(&error.to_string()),
                    Span::new(line, line),
                )),
            }
        }
    }
}

fn unreadable_message(reason: &str) -> String {
    format!("rinx cannot read `conf.py`, so every setting keeps its default: {reason}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory under the system's temporary one.
    fn temp_directory(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("rinx_lsp_{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("mkdir");
        root
    }

    #[test]
    fn test_read_conf_source_decodes_the_file() {
        // Given
        let root = temp_directory("conf_source_decodes");
        let path = root.join("conf.py");
        fs::write(&path, b"# coding: latin-1\nauthor = '\xe9'\n").expect("conf.py");

        // When
        let source = read_conf_source(&path);

        // Then
        assert_eq!(source.text, "# coding: latin-1\nauthor = 'é'\n");
        assert_eq!(source.fault, None);
    }

    #[test]
    fn test_read_conf_source_keeps_the_bytes_of_a_file_it_cannot_decode_apart() {
        // Given — two files differing in one non-ASCII byte, in an encoding
        // rinx does not read
        let root = temp_directory("conf_source_apart");
        let path = root.join("conf.py");
        let read = |conf: &[u8]| {
            fs::write(&path, conf).expect("conf.py");
            read_conf_source(&path).text
        };

        // When
        let euro = read(b"# coding: iso-8859-15\nsign = '\xa4'\n");
        let yen = read(b"# coding: iso-8859-15\nsign = '\xa5'\n");

        // Then — so a run of the one is not taken for a run of the other
        assert_ne!(euro, yen);
    }

    #[test]
    fn test_read_conf_source_reports_a_file_it_cannot_open() {
        // Given
        let root = temp_directory("conf_source_missing");

        // When
        let source = read_conf_source(&root.join("conf.py"));

        // Then
        let fault = source.fault.expect("a fault");
        assert_eq!(fault.code, DiagnosticCode::ConfFileUnreadable);
        assert_eq!(fault.span, None);
    }
}
