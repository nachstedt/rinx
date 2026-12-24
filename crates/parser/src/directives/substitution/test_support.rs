//! What the tests of a substitution definition's directives share.

use rinx_ast::{DiagnosticCode, Directive, Domain};

use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;

use crate::directives::rst_block::try_parse_substitution_definition;

/// The directive and diagnostics of `.. {name}:: {argument}` over `body`.
pub(in crate::directives) fn dispatch(
    name: &str,
    argument: &str,
    body: &[&str],
) -> (Directive, Diagnostics) {
    let marker = format!(".. {name}:: {argument}");
    let mut lines = vec![marker.as_str()];
    lines.extend(body);
    parsed(&lines)
}

/// The directive and diagnostics of the definition `lines` write.
pub(in crate::directives) fn parsed(lines: &[&str]) -> (Directive, Diagnostics) {
    let mut diagnostics = Diagnostics::default();
    let ctx = ParseCtx::with_domain(Domain::Py);
    let (consumed, directive) =
        try_parse_substitution_definition(lines, 0, &mut diagnostics, &ctx).unwrap();
    assert_eq!(consumed, lines.len());
    (directive, diagnostics)
}

/// The codes `diagnostics` holds.
pub(in crate::directives) fn codes(diagnostics: &Diagnostics) -> Vec<DiagnosticCode> {
    diagnostics.entries().iter().map(|d| d.code).collect()
}
