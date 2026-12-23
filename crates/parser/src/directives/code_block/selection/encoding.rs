//! Which `:encoding:` values name an encoding files are read in.

use rinx_ast::{Diagnostic, DiagnosticCode, Span};

use crate::diagnostics::Diagnostics;

/// Accepts only the encodings that are UTF-8 or a subset of it.
///
/// The same narrowing `.. csv-table::`'s `:encoding:` already makes, and for
/// the same reason: this build reads files as UTF-8, so claiming to honour
/// `latin-1` would mean silently mis-decoding it. Reported rather than
/// ignored, so an author who needs another encoding learns it here.
pub(in crate::directives) fn check_encoding(
    encoding: Option<&str>,
    directive: &str,
    diagnostics: &mut Diagnostics,
    span: Option<Span>,
) -> bool {
    let Some(encoding) = encoding else {
        return true;
    };
    let normalized = encoding.trim().to_ascii_lowercase().replace('_', "-");
    if matches!(normalized.as_str(), "utf-8" | "utf8" | "ascii" | "us-ascii") {
        return true;
    }
    diagnostics.push(Diagnostic::at(
        DiagnosticCode::IncludeEncodingUnsupported,
        format!("{directive}: :encoding: '{encoding}' is unsupported; files are read as UTF-8"),
        span,
    ));
    false
}

#[cfg(test)]
mod tests;
