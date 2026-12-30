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
    /// only stands for the file: bytes that are no UTF-8 are replaced in it, so
    /// no setting is to be read from it.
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
                    DiagnosticCode::ConfUnreadableFile,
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
                text: String::from_utf8_lossy(&bytes).into_owned(),
                fault: Some(Diagnostic::new(
                    DiagnosticCode::ConfUnreadableFile,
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
    fn test_read_conf_source_reports_a_file_it_cannot_open() {
        // Given
        let root = temp_directory("conf_source_missing");

        // When
        let source = read_conf_source(&root.join("conf.py"));

        // Then
        let fault = source.fault.expect("a fault");
        assert_eq!(fault.code, DiagnosticCode::ConfUnreadableFile);
        assert_eq!(fault.span, None);
    }
}
