//! `{{ name }}`: a value of the settings, or what an expression makes of them,
//! read as Markdown in its place (`render_substitution` of MyST-Parser).
//!
//! What it stands for is written elsewhere, if anywhere. All that is reported
//! about it is therefore reported where the substitution is.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use rinx_ast::{
    Diagnostic, DiagnosticCode, InlineNode, MAX_INLINE_NESTING, Node, SourceFormat, Span,
    TokenKind, TokenModifiers,
};
use rinx_markdown::{Block, Inline, InlineKind, Inlines, Slice, Text, ZeroBasedSpan};
use rinx_template::{EvaluatedExpression, ExpressionEvaluator, PageFacts, TemplateErrorKind};

use super::blocks::{Lowering, parse_markdown_blocks};
use super::inlines::{InlineText, lower_nested, read_markup};
use super::places::span;
use crate::context::ParseCtx;
use crate::document_head::DocumentHead;
use crate::expansion_budget::ExpansionBudget;
use crate::inline::shown_nodes;
use crate::nesting::MAX_NESTING;

/// What each substitution counts for besides its text, in bytes: about what the
/// node of it takes in the `.ast`. A value may be empty.
const COST: usize = 64;

/// What each class set on a further part of a paragraph counts for besides its
/// text, in bytes: about what a string takes in memory.
const COST_OF_CLASS: usize = 32;

/// What each expression that is evaluated counts for besides its text, and what
/// one without a value does: it may have taken all the work that is allowed
/// before it gave little or nothing.
const COST_OF_EVALUATION: usize = 4 * 1024;
const COST_OF_FAILURE: usize = 64 * 1024;

/// The substitutions being replaced where a text stands, the innermost first.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OpenSubstitution<'a> {
    /// The values it uses.
    names: &'a BTreeSet<String>,
    outer: Option<&'a Self>,
}

impl<'a> OpenSubstitution<'a> {
    /// One that uses `names` and stands in `outer`, if in any.
    pub(crate) const fn new(names: &'a BTreeSet<String>, outer: Option<&'a Self>) -> Self {
        Self { names, outer }
    }

    /// The first of `names` that this one or one around it uses.
    fn first_used<'n>(&self, names: &'n BTreeSet<String>) -> Option<&'n str> {
        let is_used = |name: &&String| {
            let mut open = std::iter::successors(Some(self), |open| open.outer);
            open.any(|open| open.names.contains(*name))
        };
        names.iter().find(is_used).map(String::as_str)
    }
}

/// What the substitutions of one document have in common.
#[derive(Debug, Default)]
pub(super) struct Substitutions {
    /// By the settings of the page itself.
    by_page: Evaluations,
    /// By those of the library alone: Markdown in reStructuredText has these.
    by_library: Evaluations,
    /// The fields of the front matter, once they are read.
    metadata: RefCell<BTreeMap<String, String>>,
    /// What the expressions kept as known add up to.
    known: RefCell<ExpansionBudget>,
    /// Whether one more was too much: from then on nothing is evaluated, since
    /// each expression may go through a long value again.
    is_exhausted: Cell<bool>,
    /// What is put into the document.
    budget: RefCell<ExpansionBudget>,
}

/// The expressions evaluated with the same values.
#[derive(Debug, Default)]
struct Evaluations {
    /// Made when the first one is read.
    evaluator: RefCell<Option<Rc<ExpressionEvaluator>>>,
    /// What each expression gave: most pages use a few of them many times, and
    /// each is asked for more than once where it stands.
    known: RefCell<HashMap<String, Evaluated>>,
}

/// What an expression gave.
type Evaluated = Result<Rc<EvaluatedExpression>, Refused>;

/// Why a substitution is shown as written.
#[derive(Debug, Clone)]
enum Refused {
    /// Something is wrong, which is reported.
    Reported {
        code: DiagnosticCode,
        message: String,
    },
    /// It uses a value that the settings have and rinx could not read
    /// ([`MystConfig::unread_substitutions`](crate::MystConfig)), so nothing is
    /// known to be wrong with the page.
    Unread,
}

impl Refused {
    fn new(code: DiagnosticCode, reason: &str) -> Self {
        Self::Reported {
            code,
            message: format!("{reason}; the substitution is shown as written"),
        }
    }

    /// The refusal of an expression without a value because of `error`.
    fn invalid(error: TemplateErrorKind) -> Self {
        let invalid = DiagnosticCode::SubstitutionInvalidExpression;
        let (code, message) = match error {
            TemplateErrorKind::Undefined(message) => {
                (DiagnosticCode::SubstitutionUndefined, message)
            }
            TemplateErrorKind::Syntax(message) | TemplateErrorKind::Render(message) => {
                (invalid, message)
            }
            // Those of a template: an expression can neither include nor trim.
            error => (invalid, format!("{error:?}")),
        };
        Self::new(code, &message)
    }
}

impl Substitutions {
    /// Takes `fields` for what is known of the page from here on.
    pub(super) fn set_metadata(&self, fields: &BTreeMap<String, String>) {
        self.metadata.replace(fields.clone());
        for evaluations in [&self.by_page, &self.by_library] {
            evaluations.evaluator.take();
            evaluations.known.take();
        }
    }

    /// What `expression` gives on the page of `ctx`.
    fn evaluate(&self, expression: &str, ctx: &ParseCtx<'_>) -> Evaluated {
        let evaluations = if ctx.has_page_myst() {
            &self.by_page
        } else {
            &self.by_library
        };
        if let Some(known) = evaluations.known.borrow().get(expression) {
            return known.clone();
        }
        if self.is_exhausted.get() {
            return Err(too_much());
        }
        let evaluator = Rc::clone(evaluations.evaluator.borrow_mut().get_or_insert_with(|| {
            let page = PageFacts {
                docname: SourceFormat::docname(ctx.doc_path).to_string(),
                metadata: self.metadata.borrow().clone(),
            };
            let evaluator = ExpressionEvaluator::new(&ctx.myst_config().substitutions, &page);
            Rc::new(evaluator)
        }));
        let evaluated = evaluator.evaluate(expression).map(Rc::new);
        let evaluated = evaluated.map_err(|error| {
            let config = ctx.myst_config();
            let unread = config.unread_substitutions.iter().map(String::as_str);
            let unread = unread
                .filter(|name| !config.substitutions.contains_key(*name))
                .collect();
            if evaluator.uses_any(expression, &unread) {
                Refused::Unread
            } else {
                Refused::invalid(error)
            }
        });
        let cost = evaluated.as_ref().map_or(COST_OF_FAILURE, |evaluated| {
            evaluated.text.len() + COST_OF_EVALUATION
        });
        if !self.known.borrow_mut().spend(cost) {
            self.is_exhausted.set(true);
            return Err(too_much());
        }
        let mut known = evaluations.known.borrow_mut();
        known.insert(expression.to_string(), evaluated.clone());
        evaluated
    }

    /// The same, unless `expression` uses a value that it stands in itself.
    fn evaluate_once(&self, expression: &str, ctx: &ParseCtx<'_>) -> Evaluated {
        let evaluated = self.evaluate(expression, ctx)?;
        let open = ctx.open_substitution();
        if let Some(name) = open.and_then(|open| open.first_used(&evaluated.names)) {
            let reason = format!("'{name}' directly or indirectly refers to itself");
            let code = DiagnosticCode::SubstitutionCircularReference;
            return Err(Refused::new(code, &reason));
        }
        Ok(evaluated)
    }

    /// Whether `expression` gives a directive, which is read as a block even
    /// within a text.
    fn is_directive(&self, expression: &str, ctx: &ParseCtx<'_>) -> bool {
        let evaluated = self.evaluate_once(expression, ctx);
        evaluated.is_ok_and(|evaluated| starts_directive(&evaluated.text))
    }

    /// What is put in place of `expression`, unless that makes the document too
    /// large.
    fn expand(&self, expression: &str, ctx: &ParseCtx<'_>) -> Evaluated {
        let evaluated = self.evaluate_once(expression, ctx)?;
        let cost = evaluated.text.len().saturating_add(COST);
        if !self.budget.borrow_mut().spend(cost) {
            return Err(too_much());
        }
        Ok(evaluated)
    }
}

/// The refusal of a substitution that a document has no room for.
fn too_much() -> Refused {
    let reason = "substitutions add up to too much content";
    Refused::new(DiagnosticCode::SubstitutionTotalExceeded, reason)
}

/// The refusal of a substitution in too many others and blocks.
fn too_deep() -> Refused {
    let reason = format!("substitutions and blocks nest more than {MAX_NESTING} deep");
    Refused::new(DiagnosticCode::SubstitutionDepthExceeded, &reason)
}

/// Whether `text` starts with a fence that names a directive
/// (`REGEX_DIRECTIVE_START`).
fn starts_directive(text: &str) -> bool {
    let fence = text.trim_start();
    let whitespace = &text[..text.len() - fence.len()];
    let Some(marker) = fence.chars().next().filter(|it| "`~:".contains(*it)) else {
        return false;
    };
    let behind = fence.trim_start_matches(marker);
    let length = fence.len() - behind.len();
    whitespace.chars().count() <= 3 && (3..=10).contains(&length) && behind.starts_with('{')
}

/// What a text became that a paragraph or a cell holds.
#[derive(Default)]
pub(super) struct SplitParagraph {
    /// The parts of the paragraph, and the blocks that substitutions between
    /// them stand for.
    pub(super) nodes: Vec<Node>,
    /// Which of `nodes` are parts of the paragraph.
    parts: Vec<usize>,
}

impl SplitParagraph {
    /// A paragraph that nothing splits, of `content`.
    fn whole(content: Vec<InlineNode>) -> Self {
        let mut paragraph = Self::default();
        paragraph.push_part(content);
        paragraph
    }

    /// Adds a part of `content`.
    fn push_part(&mut self, content: Vec<InlineNode>) {
        self.parts.push(self.nodes.len());
        self.nodes.push(Node::paragraph(content));
    }

    /// Whether anything but the blocks of substitutions is left of the paragraph.
    pub(super) const fn has_parts(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Gives each part the classes `given`, or returns `false` when `spend`
    /// refuses what those of a part add to the document. That part and the ones
    /// below it then have none; the first costs nothing, as it has them alone
    /// where nothing splits the paragraph.
    fn set_classes(&mut self, given: &[String], spend: impl Fn(usize) -> bool) -> bool {
        let cost = given.iter().map(|class| class.len() + COST_OF_CLASS).sum();
        for (index, &part) in self.parts.iter().enumerate() {
            if index > 0 && !spend(cost) {
                return false;
            }
            if let Node::Paragraph { classes, .. } = &mut self.nodes[part] {
                classes.extend_from_slice(given);
            }
        }
        true
    }
}

impl Lowering<'_, '_> {
    /// The blocks that `content` stands for, the expression alone on the line
    /// of `block`.
    pub(super) fn substitution(
        &mut self,
        block: &Block,
        content: &Slice,
        ctx: &ParseCtx<'_>,
    ) -> Vec<Node> {
        let written = self.lines.block_text(block.lines.clone(), block.column);
        let start = block.start();
        let end = rinx_markdown::ZeroBasedPosition {
            column: start.column + written.chars().count(),
            ..start
        };
        self.substituted(content.text, ZeroBasedSpan { start, end }, ctx)
            .unwrap_or_else(|refused| {
                let mut node = match refused {
                    Refused::Reported { code, message } => {
                        self.refused(block, written, code, message, ctx)
                    }
                    Refused::Unread => Node::paragraph(vec![InlineNode::Text(written)]),
                };
                if let Some(slot) = node.block_mut() {
                    *slot = ctx.record_block_lines(span(ZeroBasedSpan { start, end }, ctx));
                }
                vec![node]
            })
    }

    /// The blocks that `expression`, written at `written`, stands for.
    fn substituted(
        &mut self,
        expression: &str,
        written: ZeroBasedSpan,
        ctx: &ParseCtx<'_>,
    ) -> Result<Vec<Node>, Refused> {
        let place = span(written, ctx);
        record(place, ctx);
        let deeper = ctx.one_level_deeper().ok_or_else(too_deep)?;
        let expanded = self.state.substitutions.expand(expression, ctx)?;
        let open = OpenSubstitution::new(&expanded.names, ctx.open_substitution());
        // Front matter in it is that of no page, as in an included file.
        let head = DocumentHead::discarding();
        let ctx = deeper.substituted(place, &open);
        let ctx = ctx.with_document_head(Some(&head));
        let lines: Vec<&str> = expanded.text.split('\n').collect();
        let reported = self.diagnostics.count();
        let nodes = parse_markdown_blocks(&lines, self.section_levels, self.diagnostics, &ctx);
        // All of it is at one place, and may use others many times.
        self.diagnostics.drop_repeated_from(reported);
        Ok(nodes)
    }

    /// What `text`, a paragraph's or a cell's, becomes: one paragraph, or
    /// several with a directive between them that a substitution stands for.
    ///
    /// The paragraph of MyST-Parser holds the directive, which HTML does not
    /// allow: a browser ends the paragraph there as well.
    pub(super) fn paragraphs(&mut self, text: &Text, ctx: &ParseCtx<'_>) -> SplitParagraph {
        let markup = self.markup(text, ctx);
        let substitutions = &self.state.substitutions;
        let is_directive = |inline: &Inline| match &inline.kind {
            InlineKind::Substitution(expression) => substitutions.is_directive(expression, ctx),
            _ => false,
        };
        if !markup.nodes.iter().any(is_directive) {
            return SplitParagraph::whole(self.typeset(text, markup, ctx));
        }
        let Inlines {
            nodes: inlines,
            too_deep,
            refused_destinations,
        } = markup;
        let whole = InlineText::new(text, None, self.state, ctx);
        whole.report(too_deep, refused_destinations, &self.reported_destinations);
        let mut paragraph = SplitParagraph::default();
        let mut line = Vec::new();
        for inline in inlines {
            match &inline.kind {
                InlineKind::Substitution(expression) if is_directive(&inline) => {
                    self.end_part(&whole, &mut line, &mut paragraph);
                    match self.substituted(expression, inline.span, ctx) {
                        Ok(blocks) => paragraph.nodes.extend(blocks),
                        Err(refused) => {
                            self.report_refused(refused, inline.span, ctx);
                            let source = whole.source(inline.span);
                            paragraph.push_part(vec![InlineNode::Text(source)]);
                        }
                    }
                }
                _ => line.push(inline),
            }
        }
        self.end_part(&whole, &mut line, &mut paragraph);
        paragraph
    }

    /// Gives each part of `paragraph` the `classes` written at `written`, as far
    /// as the document has room for them. They count as what substitutions put
    /// there, since these split the paragraph.
    pub(super) fn set_classes(
        &mut self,
        paragraph: &mut SplitParagraph,
        classes: &[String],
        written: Option<Span>,
    ) {
        let budget = &self.state.substitutions.budget;
        if !paragraph.set_classes(classes, |cost| budget.borrow_mut().spend(cost)) {
            self.diagnostics.push(Diagnostic::at(
                DiagnosticCode::SubstitutionTotalExceeded,
                "substitutions add up to too much content; the classes are left off the \
                 remaining parts of the paragraph they split",
                written,
            ));
        }
    }

    /// Adds the part of `inlines` to `paragraph`, which are taken out of `whole`,
    /// unless there is nothing but space.
    fn end_part(
        &mut self,
        whole: &InlineText<'_>,
        inlines: &mut Vec<Inline>,
        paragraph: &mut SplitParagraph,
    ) {
        let content = shown_nodes(whole.nodes(&std::mem::take(inlines)), whole.ctx);
        self.diagnostics.extend(self.state.take_reports());
        let content = without_space_around(content);
        if !content.is_empty() {
            paragraph.push_part(content);
        }
    }

    /// Reports `refused`, which is written at `written`, if it is a mistake.
    fn report_refused(&mut self, refused: Refused, written: ZeroBasedSpan, ctx: &ParseCtx<'_>) {
        if let Refused::Reported { code, message } = refused {
            self.diagnostics
                .push(Diagnostic::at(code, message, span(written, ctx)));
        }
    }
}

/// Records the substitution at `place` for an editor, which colours it.
fn record(place: Option<Span>, ctx: &ParseCtx<'_>) {
    ctx.record_token(TokenKind::Substitution, TokenModifiers::NONE, place);
}

/// `nodes`, a part of a line, without the whitespace at its ends.
fn without_space_around(mut nodes: Vec<InlineNode>) -> Vec<InlineNode> {
    if let Some(InlineNode::Text(first)) = nodes.first_mut() {
        first.drain(..first.len() - first.trim_start().len());
    }
    if let Some(InlineNode::Text(last)) = nodes.last_mut() {
        last.truncate(last.trim_end().len());
    }
    nodes.retain(|node| !matches!(node, InlineNode::Text(text) if text.is_empty()));
    nodes
}

impl InlineText<'_> {
    /// The markup that `expression`, written at `written`, stands for within a
    /// text, in as many containers as are open here.
    pub(super) fn substitution(&self, expression: &str, written: ZeroBasedSpan) -> Vec<InlineNode> {
        let substitutions = &self.state.substitutions;
        record(self.span(written), self.ctx);
        let refused = |refused| {
            if let Refused::Reported { code, message } = refused {
                let place = self.span(written);
                self.state.report(Diagnostic::at(code, message, place));
            }
            vec![InlineNode::Text(self.source(written))]
        };
        if substitutions.is_directive(expression, self.ctx) {
            let reason = "a directive can stand in a paragraph or a cell, but not in other markup";
            let code = DiagnosticCode::SubstitutionMisplacedDirective;
            return refused(Refused::new(code, reason));
        }
        let Some(deeper) = self.ctx.one_level_deeper() else {
            return refused(too_deep());
        };
        let expanded = match substitutions.expand(expression, self.ctx) {
            Ok(expanded) => expanded,
            Err(reason) => return refused(reason),
        };
        let open = OpenSubstitution::new(&expanded.names, self.ctx.open_substitution());
        let ctx = deeper.substituted(self.span(written), &open);
        let around = self.open_containers();
        let source = rinx_markdown::normalize(&expanded.text);
        let text = Text::of(&source);
        let nesting_left = MAX_INLINE_NESTING.saturating_sub(around);
        let markup = read_markup(&text, &self.state.definitions(), nesting_left, &ctx);
        lower_nested(&text, markup, around, self.state, &ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::myst::test_support::text;
    use crate::{ParserConfig, load_parser_config};

    fn names(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(ToString::to_string).collect()
    }

    /// The settings with `values`, a TOML table, for substitutions.
    fn config(values: &str) -> ParserConfig {
        let config = load_parser_config(&format!("[myst]\nsubstitutions = {values}\n"));
        config.expect("a valid configuration")
    }

    /// The code and the message that `refused` is reported with.
    fn told(refused: &Refused) -> (&'static str, &str) {
        match refused {
            Refused::Reported { code, message } => (code.as_str(), message),
            Refused::Unread => ("", ""),
        }
    }

    /// The text that `found` holds, or the code it is refused with.
    fn text_or_code(found: Evaluated) -> Result<String, String> {
        found
            .map(|evaluated| evaluated.text.clone())
            .map_err(|refused| told(&refused).0.to_string())
    }

    #[test]
    fn test_set_classes_reaches_the_parts_of_a_paragraph_only() {
        // Given
        let mut split = SplitParagraph::whole(vec![text("a")]);
        split.nodes.push(Node::paragraph(vec![text("b")]));
        split.push_part(vec![text("c")]);
        let mut blocks_alone = SplitParagraph::default();
        blocks_alone.nodes.push(Node::Comment);

        // When
        let is_set = split.set_classes(&["x".to_string()], |_| true);

        // Then
        let classes = split.nodes.iter().map(|node| match node {
            Node::Paragraph { classes, .. } => classes.join(" "),
            node => panic!("a paragraph: {node:?}"),
        });
        assert_eq!(classes.collect::<Vec<_>>(), ["x", "", "x"]);
        assert!(is_set && split.has_parts() && !blocks_alone.has_parts());
    }

    #[test]
    fn test_set_classes_stops_where_the_budget_is_spent() {
        // Given
        let mut split = SplitParagraph::default();
        for part in ["a", "b", "c", "d"] {
            split.push_part(vec![text(part)]);
        }
        let left = Cell::new(2 * (COST_OF_CLASS + 1) - 1);
        let spend = |cost: usize| {
            let rest = left.get().checked_sub(cost);
            left.set(rest.unwrap_or(left.get()));
            rest.is_some()
        };

        // When
        let is_set = split.set_classes(&["x".to_string()], spend);

        // Then — the first part is free, and there is room for one more
        let has_class =
            |node: &Node| matches!(node, Node::Paragraph { classes, .. } if !classes.is_empty());
        let set: Vec<_> = split.nodes.iter().map(has_class).collect();
        assert_eq!(set, [true, true, false, false]);
        assert!(!is_set);
    }

    #[test]
    fn test_first_used_looks_at_all_substitutions_around() {
        // Given
        let (outer, inner) = (names(&["a", "b"]), names(&["c"]));
        let outer = OpenSubstitution::new(&outer, None);
        let inner = OpenSubstitution::new(&inner, Some(&outer));

        // When / Then
        assert_eq!(inner.first_used(&names(&["x", "b"])), Some("b"));
        assert_eq!(inner.first_used(&names(&["c"])), Some("c"));
        assert_eq!(outer.first_used(&names(&["c"])), None);
    }

    #[test]
    fn test_starts_directive_is_that_of_a_fence_with_a_name() {
        for (text, expected) in [
            ("```{a}", true),
            ("\n  :::{a} b", true),
            ("~~~~{a}\n~~~~", true),
            ("``{a}`b`", false),
            ("```a", false),
            ("``` {a}", false),
            ("b ```{a}", false),
            ("    ```{a}", false),
            ("```````````{a}", false),
            ("", false),
        ] {
            // Given / When / Then
            assert_eq!(starts_directive(text), expected, "{text:?}");
        }
    }

    #[test]
    fn test_without_space_around_drops_what_is_left_empty() {
        // Given
        let code = InlineNode::Literal(" ".to_string());

        // When / Then
        assert_eq!(without_space_around(vec![text(" \n")]), []);
        assert_eq!(without_space_around(vec![text(" a ")]), [text("a")]);
        assert_eq!(
            without_space_around(vec![text(" a "), code.clone(), text(" ")]),
            [text("a "), code]
        );
    }

    #[test]
    fn test_evaluate_goes_by_the_metadata_once_it_is_set() {
        // Given
        let (config, substitutions) = (config("{ a = 1 }"), Substitutions::default());
        let ctx = ParseCtx::default().for_document("b/c.md");
        let ctx = ctx.with_parser_config(&config);
        let evaluate = |expression| text_or_code(substitutions.evaluate(expression, &ctx));
        let author = "env.metadata['b/c'].author ~ a";
        assert_eq!(evaluate(author), Err("substitution.undefined".to_string()));

        // When
        let fields = BTreeMap::from([("author".to_string(), "Ada".to_string())]);
        substitutions.set_metadata(&fields);

        // Then
        assert_eq!(evaluate(author).as_deref(), Ok("Ada1"));
        assert_eq!(evaluate("env.docname").as_deref(), Ok("b/c"));
    }

    #[test]
    fn test_evaluate_tells_the_values_of_a_page_from_those_of_the_library() {
        // Given
        let (library, page) = (config("{ a = 1 }"), config("{ a = 2 }"));
        let substitutions = Substitutions::default();
        let ctx = ParseCtx::default().with_parser_config(&library);

        // When
        let of_page = substitutions.evaluate("a", &ctx.with_page_myst(&page.myst));
        let of_library = substitutions.evaluate("a", &ctx);

        // Then
        assert_eq!(text_or_code(of_page).as_deref(), Ok("2"));
        assert_eq!(text_or_code(of_library).as_deref(), Ok("1"));
    }

    #[test]
    fn test_expand_refuses_a_value_in_itself_and_too_much_text() {
        // Given
        let config = config("{ a = '```{note} x', b = 'b' }");
        let substitutions = Substitutions::default();
        let ctx = ParseCtx::default().with_parser_config(&config);
        let used = names(&["a"]);
        let open = OpenSubstitution::new(&used, None);
        let within = ctx.substituted(None, &open);

        // When
        let circular = substitutions.expand("a", &within);
        let other = substitutions.expand("b", &within);
        let _ = substitutions
            .budget
            .borrow_mut()
            .spend(16 * 1024 * 1024 - 100);
        let too_much = substitutions.expand("b", &ctx);

        // Then
        assert_eq!(
            text_or_code(circular),
            Err("substitution.circular-reference".to_string())
        );
        assert_eq!(text_or_code(other).as_deref(), Ok("b"));
        assert_eq!(
            text_or_code(too_much),
            Err("substitution.total-exceeded".to_string())
        );
        assert!(substitutions.is_directive("a", &ctx));
        assert!(!substitutions.is_directive("a", &within));
        assert!(!substitutions.is_directive("b", &ctx));
    }

    #[test]
    fn test_evaluate_stops_once_it_keeps_too_much() {
        // Given
        let long = "x".repeat(3 * 1024 * 1024);
        let config = config(&format!("{{ a = '{long}', b = 1 }}"));
        let substitutions = Substitutions::default();
        let ctx = ParseCtx::default().with_parser_config(&config);
        let evaluate = |expression: &str| {
            let found = text_or_code(substitutions.evaluate(expression, &ctx));
            found.map(|text| text.len())
        };

        // When
        let found = ["a", "a ~ 1", "a ~ 2", "a ~ 3", "a ~ 4", "a ~ 5", "b", "a"].map(evaluate);

        // Then — what is known is still given
        let too_much = || Err("substitution.total-exceeded".to_string());
        let longer = Ok(long.len() + 1);
        assert_eq!(found[1..5], vec![longer; 4]);
        assert_eq!(found[5..7], [too_much(), too_much()]);
        assert_eq!((&found[0], &found[7]), (&Ok(long.len()), &Ok(long.len())));
    }

    #[test]
    fn test_evaluate_keeps_and_counts_what_has_no_value() {
        // Given
        let config = config("{ a = 1 }");
        let substitutions = Substitutions::default();
        let ctx = ParseCtx::default().with_parser_config(&config);
        let evaluate =
            |expression: &str| text_or_code(substitutions.evaluate(expression, &ctx)).err();
        let invalid = Some("substitution.invalid-expression".to_string());

        // When / Then — the same one counts once
        for _ in 0..1_000 {
            assert_eq!(evaluate("1 / 0"), invalid);
        }
        assert_eq!(evaluate("a"), None);

        // When — other ones count each
        let failures = (1..1_000).map(|number| evaluate(&format!("{number} / 0")));
        let failures = failures.take_while(|code| *code == invalid).count();

        // Then
        assert_eq!(failures, 255);
        assert_eq!(evaluate("1 / 0"), invalid);
        assert_eq!(
            evaluate("a ~ a"),
            Some("substitution.total-exceeded".to_string())
        );
    }

    #[test]
    fn test_invalid_tells_an_undefined_value_from_a_mistake() {
        for (error, code) in [
            (
                TemplateErrorKind::Undefined("m".to_string()),
                "substitution.undefined",
            ),
            (
                TemplateErrorKind::Syntax("m".to_string()),
                "substitution.invalid-expression",
            ),
            (
                TemplateErrorKind::WhitespaceControl,
                "substitution.invalid-expression",
            ),
        ] {
            // Given / When / Then
            assert_eq!(told(&Refused::invalid(error)).0, code);
        }
    }

    #[test]
    fn test_a_refusal_says_that_the_page_has_what_was_written() {
        assert!(
            told(&too_deep())
                .1
                .ends_with("; the substitution is shown as written")
        );
    }
}
