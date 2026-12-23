//! Fixtures the selection test modules share: a five-line file and the
//! helpers that apply a line selection to it.

use rinx_ast::{DiagnosticCode, Position, Span};

use super::LineSelection;
use super::lines::SelectedLines;
use crate::diagnostics::Diagnostics;

pub(super) const FILE: &str = "one\ntwo\nthree\nfour\nfive";

pub(super) fn a_span() -> Span {
    Span::new(Position::new(1, 1), Position::new(1, 20))
}

/// Applies `selection` to [`FILE`], returning the text and the collector.
pub(super) fn select(selection: &LineSelection) -> (Option<SelectedLines>, Diagnostics) {
    let mut diagnostics = Diagnostics::default();
    let selected = selection.apply(FILE, "literalinclude", &mut diagnostics, Some(a_span()));
    (selected, diagnostics)
}

pub(super) fn codes(diagnostics: &Diagnostics) -> Vec<DiagnosticCode> {
    diagnostics.iter().map(|d| d.code).collect()
}
