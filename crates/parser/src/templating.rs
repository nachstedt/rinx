//! Rendering a document's source as a Jinja template before parsing it.
//!
//! Real Sphinx projects template their `.rst` files with a `conf.py` hook on
//! the `source-read` event; this build cannot run one, so the same transform
//! is a declared, opt-in step instead — `rinx_template` performs it
//! and that crate's documentation explains why it exists and what it refuses.
//!
//! What lives here is the part that belongs to *parsing*: turning the crate's
//! per-line origins into a [`TemplateMap`] the parse can ask questions of, and
//! reporting a template that would not render as a diagnostic rather than a
//! failure. The parse then continues on the **unrendered** text, so a broken
//! template costs the page its expansion and nothing else — the same
//! error-resilience the rest of this crate is written for.

use std::cell::RefCell;
use std::rc::Rc;

use rinx_ast::{Diagnostic, DiagnosticCode, FileId, ModulePath, Span};
use rinx_template::{
    ColumnMap, LoadedTemplate, RenderedSource, TemplateError, TemplateErrorKind, TemplateLoader,
    named_templates, render_source,
};

use crate::context::{LoadedFile, ParseCtx};
use crate::diagnostics::Diagnostics;

/// Where one line of the text being parsed was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WrittenLine {
    /// The 1-based line within that file.
    pub(crate) line: u32,
    /// The file, or `None` for the document itself.
    pub(crate) file: Option<FileId>,
}

/// Where one character of the text being parsed was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WrittenPoint {
    /// The line, and the file it is in.
    pub(crate) line: WrittenLine,
    /// The 1-based column within that line.
    pub(crate) column: u32,
}

/// Where every line of a rendered document was written, and on it every
/// column.
///
/// A `Vec` indexed by the rendered line rather than a range map: a Jinja pass
/// can attribute consecutive rendered lines to arbitrarily distant source
/// lines, so there is nothing to compress, and the lookup is on the path of
/// every span the parse builds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TemplateMap {
    lines: Vec<(WrittenLine, ColumnMap)>,
}

impl TemplateMap {
    /// Where the 1-based `column` of the 1-based `rendered` line was written.
    ///
    /// A line past the end maps to itself in the document. That is
    /// unreachable for a position inside the text — the map has one entry per
    /// line of it — and is the honest answer for the one-past-the-end position
    /// a span at the very end of a document can name.
    pub(crate) fn written_at(&self, rendered: u32, column: u32) -> WrittenPoint {
        let index = usize::try_from(rendered)
            .unwrap_or(usize::MAX)
            .wrapping_sub(1);
        let Some((line, columns)) = self.lines.get(index) else {
            return WrittenPoint {
                line: WrittenLine {
                    line: rendered,
                    file: None,
                },
                column,
            };
        };
        WrittenPoint {
            line: *line,
            column: columns
                .written_column(column.saturating_sub(1))
                .saturating_add(1),
        }
    }
}

/// A document's source after the Jinja pass.
pub(crate) struct TemplatedSource {
    /// The rendered text, which is what gets parsed.
    pub(crate) text: String,
    /// Where each of its lines was written.
    pub(crate) map: TemplateMap,
}

/// The text a parse under `ctx` would actually see, or `None` when templating
/// is off or the render failed.
///
/// Exists for the `--dump-rendered` debugging flag, which is how somebody
/// looking at a surprising page sees the source the parser saw. It renders a
/// second time rather than handing the parse's own result back, because that
/// result is a parse-internal detail and the flag is never passed by a build.
#[must_use]
pub fn rendered_source(input: &str, ctx: &ParseCtx<'_>) -> Option<String> {
    let context = ctx.jinja?;
    render_source(input, &ParseFileTemplates::new(ctx), context)
        .ok()
        .map(|rendered| rendered.text)
}

/// Renders `input` as a Jinja template, if this parse was told to.
///
/// Returns `None` when templating is off, and also when it failed — the
/// diagnostic is recorded and the caller parses the original text.
pub(crate) fn apply_templating(
    input: &str,
    ctx: &ParseCtx<'_>,
    diagnostics: &mut Diagnostics,
) -> Option<TemplatedSource> {
    let context = ctx.jinja?;
    let loader = ParseFileTemplates::new(ctx);
    match render_source(input, &loader, context) {
        Ok(rendered) => Some(interned(rendered, diagnostics)),
        Err(error) => {
            loader.note_named(input);
            let file = diagnostics_file(&error, diagnostics);
            diagnostics.push(diagnose(&error, file));
            None
        }
    }
}

/// Interns each template the render read, so the map can name it by id.
fn interned(rendered: RenderedSource, diagnostics: &mut Diagnostics) -> TemplatedSource {
    let files: Vec<FileId> = rendered
        .templates
        .iter()
        .map(|id| diagnostics.intern_source_file(id))
        .collect();
    let lines = rendered
        .lines
        .into_iter()
        .map(|line| {
            let written = WrittenLine {
                line: line.line,
                file: line.template.and_then(|index| files.get(index).copied()),
            };
            (written, line.columns)
        })
        .collect();
    TemplatedSource {
        text: rendered.text,
        map: TemplateMap { lines },
    }
}

/// The id a failed render's file is known by, interning it if need be.
fn diagnostics_file(error: &TemplateError, diagnostics: &mut Diagnostics) -> Option<FileId> {
    error
        .template
        .as_deref()
        .map(|id| diagnostics.intern_source_file(id))
}

/// The diagnostic a failed render is reported as.
fn diagnose(error: &TemplateError, file: Option<FileId>) -> Diagnostic {
    let code = match error.kind {
        TemplateErrorKind::Syntax(_) => DiagnosticCode::JinjaSyntax,
        TemplateErrorKind::Undefined(_) => DiagnosticCode::JinjaUndefinedValue,
        TemplateErrorKind::Render(_) => DiagnosticCode::JinjaRenderError,
        TemplateErrorKind::NotFound { .. } => DiagnosticCode::JinjaTemplateNotFound,
        TemplateErrorKind::WhitespaceControl => DiagnosticCode::JinjaWhitespaceControl,
        TemplateErrorKind::DynamicName(_) => DiagnosticCode::JinjaDynamicTemplateName,
        TemplateErrorKind::RecursiveInclude(_) => DiagnosticCode::JinjaRecursiveInclude,
    };
    let message = error.to_string();
    match error.line.and_then(|line| u32::try_from(line).ok()) {
        // The span covers the line as a whole: the text it is measured against
        // is the *unrendered* template, which this function does not hold, and
        // no column within a line somebody is about to be pointed at means
        // anything anyway.
        Some(line) => Diagnostic::at(
            code,
            message,
            Some(Span::whole_line(line, "").with_file(file)),
        ),
        None => Diagnostic::without_span(code, message),
    }
}

/// Reads a Jinja template through the loader this parse was given.
///
/// The adapter is the whole reason `{% include %}` and `.. include::` cannot
/// disagree about *what* a file is: both resolve through the same
/// [`ParseFileLoader`](crate::ParseFileLoader), so a missing one is refused in
/// one voice — the loader's, which names the Bazel attribute it belongs in.
///
/// Where they differ is what a name is relative to, and that difference is
/// deliberate. A `.. include::` resolves against the file it is written in,
/// as docutils does. A template name resolves against the **source root**, as
/// a Jinja environment's loader does — the `FileSystemLoader` a `conf.py`
/// builds is rooted at the Sphinx source directory, so a project's shared
/// header is named the same way from every document, however deep. Prefixing
/// `/` is how that is said to the loader, whose leading-slash convention
/// already means exactly this. The root is that of the repository the including
/// template is in, as for every path.
struct ParseFileTemplates<'a, 'b> {
    ctx: &'a ParseCtx<'b>,
    /// The templates read so far.
    read: RefCell<Vec<Rc<LoadedFile>>>,
}

impl<'a, 'b> ParseFileTemplates<'a, 'b> {
    const fn new(ctx: &'a ParseCtx<'b>) -> Self {
        Self {
            ctx,
            read: RefCell::new(Vec::new()),
        }
    }

    /// Notes every template that `input`, whose rendering failed, and those
    /// read for it name as included. The render reads none behind its error.
    fn note_named(&self, input: &str) {
        let read = self.read.borrow();
        let files = read
            .iter()
            .map(|file| (file.text.as_str(), Some(&*file.id)));
        for (text, written_in) in std::iter::once((input, None)).chain(files) {
            for name in named_templates(text) {
                self.ctx.note_included(&from_root(&name), written_in);
            }
        }
    }
}

/// The template name `path` as the loader is told that it starts at the root, which
/// one in another module does already.
fn from_root(path: &str) -> String {
    if path.starts_with('/') || ModulePath::parse(path).is_some() {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

impl TemplateLoader for ParseFileTemplates<'_, '_> {
    fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedTemplate, String> {
        let path = from_root(path);
        self.ctx.note_included(&path, relative_to);
        let file = self.ctx.load_file(&path, relative_to)?;
        self.read.borrow_mut().push(Rc::clone(&file));
        Ok(LoadedTemplate {
            id: file.id.clone(),
            text: file.text.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use rinx_ast::{Document, Domain, InlineNode, Node};

    use super::*;
    use crate::{ParseFileLoader, parse};

    /// A loader resolving a source-root-relative path to itself, so these
    /// tests exercise templating rather than the worker's path arithmetic.
    struct FakeFiles(HashMap<String, String>);

    impl FakeFiles {
        fn with(files: &[(&str, &str)]) -> Self {
            Self(
                files
                    .iter()
                    .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
                    .collect(),
            )
        }
    }

    impl ParseFileLoader for FakeFiles {
        fn load(&self, path: &str, _relative_to: Option<&str>) -> Result<LoadedFile, String> {
            let path = path.strip_prefix('/').unwrap_or(path);
            self.0
                .get(path)
                .map(|text| LoadedFile {
                    id: path.to_string(),
                    text: text.clone(),
                })
                .ok_or_else(|| format!("cannot read '{path}': no such file"))
        }
    }

    /// Parses `rst` with the Jinja pass switched on.
    fn parse_templated(files: &[(&str, &str)], rst: &str) -> Document {
        let loader = FakeFiles::with(files);
        let context = [("release".to_string(), "3.14".to_string())];
        let ctx = ParseCtx::new(Domain::Py, &loader).with_jinja(&context);
        parse("guide.rst", rst, &ctx).document
    }

    #[test]
    fn test_from_root_leaves_a_path_in_another_module() {
        // When / Then
        assert_eq!(from_root("part.txt"), "/part.txt");
        assert_eq!(from_root("/part.txt"), "/part.txt");
        assert_eq!(from_root("extdocs:/part.txt"), "extdocs:/part.txt");
    }

    /// A loader keeping what it is told is included.
    struct NotingFiles(FakeFiles, RefCell<Vec<String>>);

    impl ParseFileLoader for NotingFiles {
        fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
            self.0.load(path, relative_to)
        }

        fn note_included(&self, path: &str, _relative_to: Option<&str>) {
            self.1.borrow_mut().push(path.to_string());
        }
    }

    #[test]
    fn test_the_loader_is_told_of_the_templates_a_failing_render_does_not_reach() {
        // Given
        let files = [("a.rst", "{{ x\n{% include \"b.rst\" %}\n")];
        let loader = NotingFiles(FakeFiles::with(&files), RefCell::default());
        let ctx = ParseCtx::new(Domain::Py, &loader).with_jinja(&[]);

        // When
        let parsed = parse(
            "guide.rst",
            "{% include \"a.rst\" %}\n{{ y\n{% include \"/c.rst\" %}\n",
            &ctx,
        );

        // Then — the one read, then those named in the page and in it
        assert_eq!(parsed.document.diagnostics.len(), 1);
        assert_eq!(*loader.1.borrow(), ["/a.rst", "/a.rst", "/c.rst", "/b.rst"]);
    }

    /// A loader keeping which file names each one it is asked for or told of.
    struct NamingFiles(FakeFiles, RefCell<Vec<(String, Option<String>)>>);

    impl ParseFileLoader for NamingFiles {
        fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
            self.note_included(path, relative_to);
            self.0.load(path, relative_to)
        }

        fn note_included(&self, path: &str, relative_to: Option<&str>) {
            let name = (path.to_string(), relative_to.map(str::to_string));
            self.1.borrow_mut().push(name);
        }
    }

    #[test]
    fn test_the_loader_is_told_which_template_names_another() {
        // Given — one that renders, and one whose error keeps its name from being read
        for (end, first_pass) in [("", 4), ("{{ x\n", 2)] {
            let text = format!("{{% include \"b.rst\" %}}\n{end}");
            let files = [("extdocs:/a.rst", text.as_str()), ("b.rst", "B\n")];
            let loader = NamingFiles(FakeFiles::with(&files), RefCell::default());
            let ctx = ParseCtx::new(Domain::Py, &loader).with_jinja(&[]);

            // When
            let _ = parse("guide.rst", "{% include \"extdocs:/a.rst\" %}\n", &ctx);

            // Then
            let named = loader.1.borrow();
            let page = ("extdocs:/a.rst".to_string(), None);
            let nested = ("/b.rst".to_string(), Some("extdocs:/a.rst".to_string()));
            assert!(named.len() >= first_pass, "{named:?}");
            assert!(
                named.contains(&page) && named.contains(&nested),
                "{named:?}"
            );
            let known = named.iter().all(|it| *it == page || *it == nested);
            assert!(known, "{named:?}");
        }
    }

    /// The text of every paragraph in `nodes`.
    fn paragraphs(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .filter_map(|node| match node {
                Node::Paragraph {
                    content: inline, ..
                } => Some(
                    inline
                        .iter()
                        .filter_map(|part| match part {
                            InlineNode::Text(text) => Some(text.clone()),
                            _ => None,
                        })
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_a_document_spelling_a_line_marker_itself_is_read() {
        // Given — the control characters the Jinja pass marks lines with, and
        // the largest numbers they can give
        let rst = "{{ release }}\n\n\u{1}0:4294967295:4294967295\u{2}*unclosed\n";

        // When
        let document = parse_templated(&[], rst);

        // Then
        assert_eq!(document.diagnostics.len(), 1);
        assert_eq!(
            document.diagnostics[0].code,
            DiagnosticCode::EmphasisUnclosed
        );
    }

    #[test]
    fn test_without_the_setting_a_jinja_line_stays_the_text_it_is() {
        // Given a document opening the way the sphinx-needs demo's do
        let rst = "{% set page=\"index.rst\" %}\n\nBody\n";
        let loader = FakeFiles::with(&[]);
        let ctx = ParseCtx::new(Domain::Py, &loader);

        // When
        let document = parse("guide.rst", rst, &ctx).document;

        // Then it is parsed as the prose it literally is, and nothing is read
        assert_eq!(
            paragraphs(&document.nodes),
            vec!["{% set page=”index.rst” %}".to_string(), "Body".to_string()]
        );
        assert!(document.diagnostics.is_empty());
    }

    #[test]
    fn test_an_include_splices_the_templates_prose_into_the_document() {
        // Given
        let rst = "{% set page=\"index.rst\" %}\n{% include \"header.rst\" %}\n\nBody\n";
        let header = "Source of {{ page }}, release {{ release }}.\n";

        // When
        let document = parse_templated(&[("header.rst", header)], rst);

        // Then
        assert_eq!(
            paragraphs(&document.nodes),
            vec![
                "Source of index.rst, release 3.14.".to_string(),
                "Body".to_string()
            ]
        );
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
    }

    #[test]
    fn test_a_diagnostic_below_an_include_names_the_documents_own_line() {
        // Given a header long enough that an unmapped position would be wrong
        let rst = "{% include \"header.rst\" %}\n\n.. noqa: not.a.code\n";
        let header = "one\n\ntwo\n\nthree\n";

        // When
        let document = parse_templated(&[("header.rst", header)], rst);

        // Then the directive is reported on line 3 of the document, not line 7
        let span = document.diagnostics[0].span.expect("positioned");
        assert_eq!(span.start.line, 3);
        assert_eq!(span.file, None);
    }

    #[test]
    fn test_a_diagnostic_right_of_a_substitution_names_the_column_it_was_written_at() {
        // Given a reference written after a `{{ }}` that renders shorter
        let rst = "{{ release }} see |missing|\n";

        // When
        let document = parse_templated(&[], rst);

        // Then it is reported at column 19 of the line as written, not at
        // column 10 of the rendered `3.14 see |missing|`
        let span = document.diagnostics[0].span.expect("positioned");
        assert_eq!(
            document.diagnostics[0].code,
            DiagnosticCode::SubstitutionUndefined
        );
        assert_eq!((span.start.line, span.start.column), (1, 19));
        assert_eq!((span.end.line, span.end.column), (1, 28));
    }

    #[test]
    fn test_a_diagnostic_inside_a_template_names_that_template() {
        // Given
        let rst = "{% include \"header.rst\" %}\n\nBody\n";
        let header = "one\n\n.. noqa: not.a.code\n";

        // When
        let document = parse_templated(&[("header.rst", header)], rst);

        // Then
        let span = document.diagnostics[0].span.expect("positioned");
        assert_eq!(span.start.line, 3, "line 3 of the header");
        assert_eq!(
            document.span_path(Some(span)),
            Some("header.rst"),
            "and the header is the file it is measured in"
        );
    }

    #[test]
    fn test_a_missing_template_is_reported_and_the_document_still_parses() {
        // Given
        let rst = "{% include \"header.rst\" %}\n\nBody\n";

        // When
        let document = parse_templated(&[], rst);

        // Then
        assert_eq!(
            document.diagnostics[0].code,
            DiagnosticCode::JinjaTemplateNotFound
        );
        assert!(
            document.diagnostics[0]
                .message
                .contains("cannot read 'header.rst'"),
            "the loader's own explanation is passed through: {}",
            document.diagnostics[0].message
        );
        assert!(
            paragraphs(&document.nodes).contains(&"Body".to_string()),
            "the page is still built from the unrendered text"
        );
    }

    #[test]
    fn test_a_refused_construct_is_reported_on_the_line_it_was_written_on() {
        // Given
        let rst = "Body\n\n{%- set page=\"index.rst\" %}\n";

        // When
        let document = parse_templated(&[], rst);

        // Then
        assert_eq!(
            document.diagnostics[0].code,
            DiagnosticCode::JinjaWhitespaceControl
        );
        assert_eq!(
            document.diagnostics[0].span.expect("positioned").start.line,
            3
        );
    }

    #[test]
    fn test_each_line_of_a_diagram_template_names_where_it_was_written() {
        // Given a diagram body an `{% include %}` renders a line into, so the
        // template's lines are no longer consecutive lines of one file
        let rst = ".. needuml::\n\n   A -> B\n{% include \"frag.puml\" %}\n   C -> D\n";
        let fragment = "   X -> Y\n   Y -> Z";

        // When
        let document = parse_templated(&[("frag.puml", fragment)], rst);

        // Then
        let Some(Node::Directive {
            directive: rinx_ast::Directive::Uml(uml),
            ..
        }) = document.nodes.first()
        else {
            panic!("a diagram: {:?}", document.nodes);
        };
        assert_eq!(uml.template, "A -> B\nX -> Y\nY -> Z\nC -> D");
        let written: Vec<_> = uml
            .template_line_spans
            .iter()
            .map(|span| {
                (
                    document.span_path(Some(*span)),
                    span.start.line,
                    span.start.column,
                    span.end.column,
                )
            })
            .collect();
        assert_eq!(
            written,
            vec![
                (Some("guide.rst"), 3, 4, 10),
                (Some("frag.puml"), 1, 4, 10),
                (Some("frag.puml"), 2, 4, 10),
                (Some("guide.rst"), 5, 4, 10),
            ]
        );
    }

    #[test]
    fn test_written_at_falls_back_to_the_point_itself_past_the_end() {
        // Given
        let written = WrittenLine {
            line: 9,
            file: None,
        };
        let map = TemplateMap {
            lines: vec![(written, ColumnMap::IDENTITY)],
        };

        // When / Then
        assert_eq!(
            map.written_at(1, 3),
            WrittenPoint {
                line: written,
                column: 3
            }
        );
        assert_eq!(
            map.written_at(4, 2),
            WrittenPoint {
                line: WrittenLine {
                    line: 4,
                    file: None
                },
                column: 2
            },
            "a position past the text maps to itself"
        );
    }

    #[test]
    fn test_written_at_maps_a_column_through_the_lines_column_map() {
        // Given a rendered map of `{{ name }} see |missing|` with `name` = `x`
        let loader = FakeFiles::with(&[]);
        let context = [("name".to_string(), "x".to_string())];
        let rendered = render_source(
            "{{ name }} see |missing|\n",
            &ParseFileTemplates::new(&ParseCtx::new(Domain::Py, &loader)),
            &context,
        )
        .expect("renders");
        let map = interned(rendered, &mut Diagnostics::default()).map;

        // When
        let point = map.written_at(1, 7);

        // Then
        assert_eq!(point.column, 16);
        assert_eq!(point.line.line, 1);
    }
}
