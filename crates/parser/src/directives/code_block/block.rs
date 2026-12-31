//! `.. code-block::` (also `.. sourcecode::`) and `.. code::` — the two
//! directives that write a code block inline in the document.
//!
//! Both lower to one [`Directive::CodeBlock`]; [`CodeBlockSource`] records
//! which spelling wrote it. The two differ only in how they say the same
//! things, and that difference is consumed here rather than left for the
//! renderer: `.. code::` writes `:number-lines:` (optionally with a start
//! value) where `.. code-block::` writes `:linenos:` plus `:lineno-start:`.
//!
//! Parsing is shallow in the same way [`crate::directives::math`] is: the body
//! is collected verbatim and never inspected for meaning. Whether the language
//! has a grammar behind it is the renderer's question, since only it knows the
//! highlighting backend.

use crate::directives::invocation::{DirectiveInvocation, ParseState, single, unknown};
use crate::directives::spec::{Arguments, ContentRule, DirectiveSpec};
use rinx_ast::{CodeBlock, CodeBlockSource, Directive};

use crate::diagnostics::Diagnostics;

use super::dedent::apply_dedent;
use super::emphasize::resolve_emphasize_lines;
use super::options::{
    CodeBlockOption, CodeOption, parse_code_block_options, parse_language_argument,
};
use crate::directives::options::DirectiveOptions;

/// This directive's entry in the table of directives this build implements.
pub(in crate::directives) const CODE_BLOCK_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["code-block", "sourcecode"],
    doc: "A block of source code, highlighted.",
    arguments: Arguments::OPTIONAL_WORD,
    content: ContentRule::Optional,
    content_hint: None,
    options: <CodeBlockOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// docutils' spelling of a code block, whose options number its lines
/// docutils' way.
pub(in crate::directives) const CODE_SPEC: DirectiveSpec = DirectiveSpec {
    names: &["code"],
    doc: "A block of source code, highlighted, in docutils' spelling.",
    arguments: Arguments::OPTIONAL_WORD,
    content: ContentRule::Required,
    content_hint: None,
    options: <CodeOption as DirectiveOptions>::OPTIONS,
    accepts_further: false,
};

/// Interprets `.. code-block::`, `.. sourcecode::` and docutils' `.. code::`,
/// recording which spelling was written.
pub(in crate::directives) fn interpret_code_block(
    input: &DirectiveInvocation<'_, '_>,
    state: &mut ParseState<'_>,
) -> Vec<rinx_ast::Node> {
    let source = match input.name {
        "code-block" => rinx_ast::CodeBlockSource::CodeBlock,
        "sourcecode" => rinx_ast::CodeBlockSource::Sourcecode,
        "code" => rinx_ast::CodeBlockSource::Code,
        _ => return unknown(input, state),
    };
    single(parse_code_block(source, input, state.diagnostics))
}

/// Parses either code-block directive into a [`Directive::CodeBlock`].
pub(in crate::directives) fn parse_code_block(
    source: CodeBlockSource,
    invocation: &DirectiveInvocation<'_, '_>,
    diagnostics: &mut Diagnostics,
) -> Directive {
    let directive = source.directive_name();
    let language = parse_language_argument(invocation.argument(0));
    let ctx = &invocation.ctx;

    let options = parse_code_block_options(source, &invocation.options, diagnostics, ctx);

    let content = if highlighter_keeps_blank_start(invocation.argument(0)) {
        invocation.verbatim_content()
    } else {
        invocation.content()
    };
    let content = apply_dedent(&content, options.dedent);

    let line_count = if content.is_empty() {
        0
    } else {
        content.lines().count()
    };
    let emphasize_lines = resolve_emphasize_lines(
        options.emphasize_lines_raw.as_ref(),
        line_count,
        directive,
        diagnostics,
    );

    Directive::CodeBlock(CodeBlock {
        source,
        language,
        content,
        caption: options.caption,
        name: options.name,
        classes: options.classes,
        // `:lineno-start:` implies numbering: an author who says where the
        // numbers begin has already said they want them.
        linenos: options.linenos || options.lineno_start.is_some(),
        lineno_start: options.lineno_start,
        emphasize_lines,
        force: options.force,
        span: invocation.content_span(),
    })
}

/// Whether Sphinx shows the blank lines a block in `language` starts with, so
/// that they are numbered: Pygments drops them, but Sphinx turns that off for
/// the languages of its `lexer_classes`.
///
/// A block that names no language is taken to be in Sphinx's default, and one in
/// a language Pygments does not know to be in one it does.
fn highlighter_keeps_blank_start(language: &str) -> bool {
    matches!(
        language.trim().to_lowercase().as_str(),
        "" | "default"
            | "none"
            | "py"
            | "python"
            | "py3"
            | "python3"
            | "pycon"
            | "pycon3"
            | "rest"
            | "c"
    )
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{parse, parse_as};
    use super::highlighter_keeps_blank_start;
    use rinx_ast::{CodeBlockSource, CodeLanguage, LanguageName};

    #[test]
    fn test_highlighter_keeps_blank_start_in_sphinx_own_lexers() {
        // Given / When / Then
        assert_eq!(
            ["", "Python", "c", "none"].map(highlighter_keeps_blank_start),
            [true; 4]
        );
        assert_eq!(
            ["text", "bash", "rst"].map(highlighter_keeps_blank_start),
            [false; 3]
        );
    }

    #[test]
    fn test_parse_code_block_keeps_the_body_verbatim() {
        // Given — a body whose relative indentation carries meaning
        let body = ["   def f():", "       return 1"];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(block.content, "def f():\n    return 1");
    }

    #[test]
    fn test_parse_code_block_keeps_role_lines_after_the_blank_line_as_content() {
        // Given — a block *showing* roles: after the blank line below the
        // directive, a line starting with `:` is code, not an option
        let body = ["", "   :ref:`label`", "   :term:`word`"];

        // When
        let (block, diagnostics) = parse("rst", &body);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(block.content, ":ref:`label`\n:term:`word`");
    }

    #[test]
    fn test_parse_code_block_reads_the_language_argument() {
        // Given / When
        let (block, _) = parse("Python", &["   x = 1"]);

        // Then — normalized on the way in
        assert_eq!(
            block.language,
            CodeLanguage::Named(LanguageName::new("python").unwrap())
        );
    }

    #[test]
    fn test_parse_code_block_treats_a_missing_argument_as_inherit() {
        // Given / When
        let (block, diagnostics) = parse("", &["   x = 1"]);

        // Then — no diagnostic: "nothing written" is meaningful here
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(block.language, CodeLanguage::Inherit);
    }

    #[test]
    fn test_parse_code_block_keeps_option_lines_out_of_the_content() {
        // Given — the bug this whole change exists to fix: option lines used
        // to be rendered as code text
        let body = ["   :linenos:", "   :caption: Example", "", "   x = 1"];

        // When
        let (block, diagnostics) = parse("python", &body);

        // Then
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(block.content, "x = 1");
        assert!(block.linenos);
        assert_eq!(
            block
                .caption
                .as_deref()
                .map(rinx_ast::inline_plain_text)
                .as_deref(),
            Some("Example")
        );
    }

    #[test]
    fn test_parse_code_block_carries_a_span_for_render_time_diagnostics() {
        // Given — the renderer must be able to point at an unknown language
        let body = ["   x = 1"];

        // When
        let (block, _) = parse("nonesuch", &body);

        // Then
        assert!(block.span.is_some());
    }

    #[test]
    fn test_parse_code_block_records_which_directive_wrote_it() {
        // Given / When
        let (sphinx, _) = parse_as(CodeBlockSource::CodeBlock, "python", &["   x = 1"]);
        let (docutils, _) = parse_as(CodeBlockSource::Code, "python", &["   x = 1"]);

        // Then
        assert_eq!(sphinx.source, CodeBlockSource::CodeBlock);
        assert_eq!(docutils.source, CodeBlockSource::Code);
    }

    #[test]
    fn test_the_block_is_positioned_on_its_first_line_of_code() {
        // Given — options, a blank line, then the code
        let input = "Intro.\n\n.. code-block:: python\n   :linenos:\n\n   x = 1\n";

        // When
        let document = crate::parse_document("index.rst", input);

        // Then — what a render-time finding about the code points at
        let [
            _,
            rinx_ast::Node::Directive {
                directive: rinx_ast::Directive::CodeBlock(block),
                ..
            },
        ] = document.nodes.as_slice()
        else {
            panic!(
                "expected a paragraph and a code block: {:?}",
                document.nodes
            );
        };
        let span = block.span.expect("a parsed document positions the block");
        assert_eq!(span.start.line, 6);
    }

    /// The nodes and diagnostics of the page at `path`.
    fn parsed(path: &str, source: &str) -> (Vec<rinx_ast::Node>, Vec<String>) {
        let parsed = crate::parse(path, source, &crate::ParseCtx::default());
        let messages = parsed
            .document
            .diagnostics
            .iter()
            .map(|found| found.message.clone());
        (parsed.document.nodes, messages.collect())
    }

    #[test]
    fn test_sourcecode_reads_what_code_block_reads() {
        // Given — Sphinx registers one class under both names, so every option,
        // also in a list or a note, means the same
        let rst = "- .. NAME::\n     :linenos:\n     :lineno-start: 3\n     :emphasize-lines: 1\n     \
                   :caption: A *caption*\n     :name: listing\n     :class: c\n     :dedent: 2\n     \
                   :force:\n\n       x = 1\n\n.. note::\n\n   .. NAME:: python\n\n      y = 2\n";
        let markdown = "- ```{NAME}\n  :linenos:\n  :lineno-start: 3\n  :emphasize-lines: 1\n  \
                        :caption: A *caption*\n  :name: listing\n  :class: c\n  :dedent: 2\n  \
                        :force:\n\n    x = 1\n  ```\n\n:::{note}\n```{NAME} python\ny = 2\n```\n:::\n";

        for (path, source) in [("a.rst", rst), ("a.md", markdown)] {
            // When
            let (alias, messages) = parsed(path, &source.replace("NAME", "sourcecode"));
            let (sphinx, _) = parsed(path, &source.replace("NAME", "code-block"));

            // Then — only the spelling tells them apart
            assert!(messages.is_empty(), "{path}: {messages:?}");
            assert_eq!(
                format!("{alias:?}").replace("source: Sourcecode", "source: CodeBlock"),
                format!("{sphinx:?}"),
                "{path}"
            );
        }
    }

    #[test]
    fn test_sourcecode_is_named_as_written_in_a_diagnostic() {
        // Given
        let source = ".. sourcecode:: python\n   :emphasize-lines: 9\n\n   x = 1\n";

        // When
        let (_, messages) = parsed("a.rst", source);

        // Then
        let [message] = messages.as_slice() else {
            panic!("one diagnostic: {messages:?}");
        };
        assert!(message.contains("sourcecode"), "{message}");
    }
}
