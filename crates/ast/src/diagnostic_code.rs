use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Declares [`DiagnosticCode`] from a single table of `Variant => "dotted.id"`
/// pairs, deriving the enum, its [`DiagnosticCode::as_str`], its [`FromStr`],
/// its [`DiagnosticCode::ALL`] listing and — from each variant's doc comment —
/// its [`DiagnosticCode::description`] from that one source.
///
/// Written as a macro rather than a hand-maintained `match` in each direction
/// because the two directions must stay exact inverses: an author writes an id
/// in a `.. noqa:` comment and the parser must map it back to the same variant
/// the diagnostic was raised with. Three parallel hand-written tables would let
/// a half-finished edit compile and silently break suppression for one code.
macro_rules! diagnostic_codes {
    ($( $(#[doc = $doc:literal])* $variant:ident => $id:literal ),+ $(,)?) => {
        /// A stable identifier for one kind of diagnostic, used both to label a
        /// warning on the terminal and to name it in a `.. noqa:` comment.
        ///
        /// Ids are dotted and grouped by the construct they concern
        /// (`link.*`, `table.grid.*`, `doctest.*`, …). They are part of the
        /// documented surface the moment an author writes one into a document,
        /// so treat a rename as a breaking change.
        ///
        /// An enum rather than a bare string so that a typo in *our* code is a
        /// compile error, while a typo in an author's document is a reported
        /// [`Self::NoqaUnknownCode`] rather than a suppression that silently
        /// matches nothing.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum DiagnosticCode {
            // Serialized as the dotted id rather than the variant name, so the
            // `.ast`, the `--warnings-output` sidecar, the terminal and a
            // `.. noqa:` comment all spell a code exactly one way.
            $( $(#[doc = $doc])* #[serde(rename = $id)] $variant ),+
        }

        impl DiagnosticCode {
            /// Every code, in declaration order. Lets the `.. noqa:` parser
            /// suggest near-misses and lets tests assert over the whole table.
            pub const ALL: &'static [Self] = &[ $( Self::$variant ),+ ];

            /// The dotted id this code is written as.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $( Self::$variant => $id ),+
                }
            }

            /// What this code reports, for the documentation page listing
            /// every code: the variant's doc comment, one source line per
            /// line, each still carrying the space after its `///`.
            #[must_use]
            pub const fn description(self) -> &'static str {
                match self {
                    $( Self::$variant => concat!($($doc, "\n"),*) ),+
                }
            }
        }

        impl FromStr for DiagnosticCode {
            type Err = UnknownDiagnosticCode;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                match text {
                    $( $id => Ok(Self::$variant), )+
                    _ => Err(UnknownDiagnosticCode(text.to_string())),
                }
            }
        }
    };
}

diagnostic_codes! {
    // --- Cross-references, reported by the renderer -------------------------
    /// A `:ref:` whose label is in no document's index.
    LinkBrokenRef => "link.broken-ref",
    /// A named hyperlink with no matching target.
    LinkBrokenHyperlink => "link.broken-hyperlink",
    /// An anonymous `__` reference with no anonymous target left to consume.
    LinkBrokenAnonymous => "link.broken-anonymous",
    /// A `:term:` naming no glossary entry.
    LinkBrokenTerm => "link.broken-term",
    /// An `:option:` naming no `.. option::` definition.
    LinkBrokenOption => "link.broken-option",
    /// An `:eq:` naming no labeled `.. math::`, or an `\eqref` in a formula naming
    /// no `\label` of the same formula, on a line with a `\tag` or a number of its
    /// own. An equation that rinx numbers has no such line without a `\tag`.
    LinkBrokenEquation => "link.broken-eq",
    /// A domain-object role (`:func:`, `:py:class:`, …) that resolved to nothing.
    LinkBrokenObject => "link.broken-object",
    /// A dot-prefixed domain-object role whose suffix search matched several
    /// objects, so it was deliberately left unresolved.
    LinkAmbiguousObject => "link.ambiguous-object",
    /// A `:doc:` naming no document of this site, nor one any inventory it
    /// may search lists.
    LinkBrokenDoc => "link.broken-doc",
    /// An `:any:` role whose target is no label, document, term, option,
    /// equation or domain object, here or in any inventory it may search.
    LinkBrokenAny => "link.broken-any",
    /// An `:any:` role or a Markdown link whose target names several things at
    /// once, so it was deliberately left unresolved rather than linked to one
    /// of them.
    LinkAmbiguousAny => "link.ambiguous-any",
    /// A Markdown link to a page, a place in one, or a name that this site does
    /// not have. A path may also name a file, which has to be among the
    /// `downloads` of a library.
    LinkBrokenMarkdown => "link.broken-markdown",
    /// A Markdown link with `inv:` that matches nothing in the inventories.
    LinkBrokenInventory => "link.broken-inventory",
    /// A Markdown link with `inv:` that matches several things with different
    /// addresses, so it was deliberately left unresolved.
    LinkAmbiguousInventory => "link.ambiguous-inventory",
    /// A reference to a name several documents define, so it links to none
    /// of them. Each definition is reported on its own page, under its
    /// family's `duplicate` code. Or a `:term:` written in a case no term
    /// has, which several terms match without it.
    LinkAmbiguousTarget => "link.ambiguous-target",
    /// A domain-object role that resolved only via an object-type alias — the
    /// definition's own type differs from the one the role asked for.
    LinkTypeMismatch => "link.type-mismatch",
    /// A Markdown link or image to an address no page may link to, such as
    /// `javascript:…` or `file:…`. It is shown as written.
    LinkRefusedDestination => "link.refused-destination",
    /// A Markdown link definition (`[label]: address`) whose label an earlier
    /// one has. The first one counts.
    LinkDuplicateDefinition => "link.duplicate-definition",
    /// Markdown links that repeat a very long address, or title, from a link
    /// definition so often that they would add more than 16 MiB to the
    /// document. The links beyond that are shown as written.
    LinkTotalExceeded => "link.total-exceeded",
    /// An `:external+name:` role naming an inventory the build never declared.
    LinkUnknownInventory => "link.unknown-inventory",
    /// An attribute in Markdown that changes nothing: what it is written behind
    /// or above has no use for it, or another that sets the same follows.
    AttributeUnused => "attribute.unused",
    /// An attribute in Markdown whose value is none that it takes.
    AttributeInvalidValue => "attribute.invalid-value",
    /// A `:numref:` whose label is in no document's index, or labels
    /// something `numfig` never numbers — a paragraph, an uncaptioned code
    /// block. Sphinx calls both an "undefined label".
    LinkBrokenNumref => "link.broken-numref",

    // --- `:numref:` --------------------------------------------------------
    /// A `:numref:` to a figure, table or code block while `numfig` is off in
    /// `rinx.toml`, so nothing has a number to show.
    NumrefDisabled => "numref.disabled",
    /// A `:numref:` to an element that exists but was given no number: it has
    /// no caption, no toctree reaches its document, or its section is not
    /// numbered.
    NumrefUnnumbered => "numref.unnumbered",
    /// A `:numref:` whose title shows `{name}` for an element with no caption.
    NumrefNoCaption => "numref.no-caption",
    /// A `:numref:` title Sphinx could not apply: no `%s`, two of them, an
    /// unknown `{field}`, an unbalanced brace.
    NumrefInvalidFormat => "numref.invalid-format",
    /// An `:external:numref:` — an inventory holds no numbers.
    NumrefExternal => "numref.external",

    // --- `:pep:` -----------------------------------------------------------
    /// A `:pep:` whose target is not a PEP number — Sphinx's "invalid PEP
    /// number". The role is shown as its source text.
    PepInvalidNumber => "pep.invalid-number",

    // --- `:pep-reference:` -------------------------------------------------
    /// A `:pep-reference:` whose target is not a number from 0 to 9999 —
    /// docutils' "PEP number must be a number from 0 to 9999". The role is
    /// shown as its source text.
    PepReferenceInvalidNumber => "pep-reference.invalid-number",

    // --- `:rfc:` -----------------------------------------------------------
    /// An `:rfc:` whose target is not an RFC number — Sphinx's "invalid RFC
    /// number". The role is shown as its source text.
    RfcInvalidNumber => "rfc.invalid-number",

    // --- `:rfc-reference:` -------------------------------------------------
    /// An `:rfc-reference:` whose target is not a number of at least 1 —
    /// docutils' "RFC number must be a number greater than or equal to 1".
    /// The role is shown as its source text.
    RfcReferenceInvalidNumber => "rfc-reference.invalid-number",

    // --- `:cve:` -----------------------------------------------------------
    /// A `:cve:` whose target is not a year and a sequence number, such as
    /// `2024-3094` — a check Sphinx does not make. The role is shown as its
    /// source text.
    CveInvalidId => "cve.invalid-id",

    // --- `:cwe:` -----------------------------------------------------------
    /// A `:cwe:` whose target is not a CWE number — Sphinx's "invalid CWE
    /// number". The role is shown as its source text.
    CweInvalidNumber => "cwe.invalid-number",

    // --- `:index:` ---------------------------------------------------------
    // The role writes its entries in the `.. index::` grammar, but is its own
    // construct, so it reports under its own codes: a `.. noqa:` names what
    // the author wrote. Each makes no entry; the role's text is still shown.
    /// An `:index:` whose entry is empty — ``:index:`!` ``, or an explicit
    /// `single:` with no value.
    IndexRoleInvalidSingle => "index-role.invalid-single",
    /// An `:index:` whose `pair:` entry has no two `;`-separated parts.
    IndexRoleInvalidPair => "index-role.invalid-pair",
    /// An `:index:` whose `triple:` entry has no three `;`-separated parts.
    IndexRoleInvalidTriple => "index-role.invalid-triple",
    /// An `:index:` whose `see:` entry has no two `;`-separated parts.
    IndexRoleInvalidSee => "index-role.invalid-see",
    /// An `:index:` whose `seealso:` entry has no two `;`-separated parts.
    IndexRoleInvalidSeeAlso => "index-role.invalid-seealso",

    // --- Headings ----------------------------------------------------------
    /// A section adornment shorter than the title's display width, which
    /// docutils accepts and reports rather than rejecting.
    HeadingUnderlineTooShort => "heading.underline-too-short",
    /// An overlined title whose underline differs from its overline in length
    /// or character — docutils' "Title overline & underline mismatch". The
    /// title is still a heading.
    HeadingOverlineMismatch => "heading.overline-mismatch",
    /// An overline over a title with no underline below it — docutils'
    /// "Missing matching underline for section title overline", and its
    /// "Incomplete section title" at the end of a file. The lines stay text.
    HeadingMissingUnderline => "heading.missing-underline",
    /// Two adornment lines directly on top of each other, with no title
    /// between them — docutils' "Invalid section title or transition marker".
    /// The lines stay text.
    HeadingAdornmentWithoutTitle => "heading.adornment-without-title",
    /// A section title where none may stand: inside a block quote, list,
    /// table or directive body — docutils' "Unexpected section title". The
    /// title is still a heading, but sets no level for the document's own.
    HeadingUnexpected => "heading.unexpected",
    /// A section title directly below the text of a paragraph, with no blank
    /// line in between. The lines are read as part of the paragraph, as in
    /// docutils, which does not report it.
    HeadingNoBlankLine => "heading.no-blank-line",
    /// A Markdown heading that skips a level: `###` in a section of `#`, or
    /// `##` in none. It is a section directly below the one it stands in, or at
    /// the top, whatever its number of `#`.
    HeadingLevelSkipped => "heading.level-skipped",

    // --- Transitions -------------------------------------------------------
    /// A transition (horizontal rule) as the first element of the document or of
    /// a section, directly below its title, which docutils forbids.
    TransitionAtDocumentStart => "transition.at-document-start",
    /// A transition directly following another transition, with nothing between
    /// them.
    TransitionAdjacent => "transition.adjacent",
    /// A transition as the document's last element, which docutils forbids.
    TransitionAtDocumentEnd => "transition.at-document-end",

    // --- Grid tables -------------------------------------------------------
    /// A grid table line indented further than the table's top border.
    TableGridInconsistentIndent => "table.grid.inconsistent-indent",
    /// A grid table line whose width differs from the top border's, usually a
    /// misaligned `+` or `|` column boundary.
    TableGridWidthMismatch => "table.grid.width-mismatch",
    /// A grid table not closed by a border line.
    TableGridUnterminated => "table.grid.unterminated",
    /// A grid table with more than one `=` header/body separator line.
    TableGridMultipleHeaderSeparators => "table.grid.multiple-header-separators",
    /// A grid table whose every row is a header row, leaving no body.
    TableGridNoBodyRows => "table.grid.no-body-rows",
    /// A grid table whose `+`, `-` and `|` borders do not close into cells,
    /// usually because one is misaligned or interrupted.
    TableGridInconsistentColumnBoundary => "table.grid.inconsistent-column-boundary",
    /// A grid table ended at its bottom border by a line directly after it,
    /// with no blank line in between.
    TableGridNoBlankLine => "table.grid.no-blank-line",

    // --- Simple tables -----------------------------------------------------
    /// A simple table line indented less than the table's top border.
    TableSimpleUnderIndented => "table.simple.under-indented",
    /// A simple table border whose width differs from the top border's.
    TableSimpleBorderWidthMismatch => "table.simple.border-width-mismatch",
    /// A simple table with no bottom border, or with no blank line after it.
    TableSimpleNoBottomBorder => "table.simple.no-bottom-border",
    /// A simple table with more than one header/body separator; only one is
    /// allowed.
    TableSimpleMultipleHeaderSeparators => "table.simple.multiple-header-separators",
    /// A simple table column span (a `-` underline) that does not reach the
    /// table's right edge.
    TableSimpleIncompleteColumnSpan => "table.simple.incomplete-column-span",
    /// Simple table text written in the blank margin between two columns.
    TableSimpleTextInMargin => "table.simple.text-in-margin",
    /// A simple table column span whose edges do not line up with the table's
    /// columns.
    TableSimpleUnalignedColumnSpan => "table.simple.unaligned-column-span",
    /// A simple table line with an empty first cell, which docutils reads as a
    /// continuation and drops — start the row with an escaped space (a
    /// backslash, then a space) instead.
    TableSimpleEmptyFirstCell => "table.simple.empty-first-cell",
    /// A simple table ended at its bottom border by a line directly after it,
    /// with no blank line in between.
    TableSimpleNoBlankLine => "table.simple.no-blank-line",
    /// A row of a Markdown table with more cells than the table has columns.
    /// The cells beyond the last column are left out.
    TableMarkdownSurplusCell => "table.markdown.surplus-cell",
    /// Markdown tables whose rows leave out so many cells that filling them in
    /// would make the document very large. A row whose cells no
    /// longer fit stays short.
    TableMarkdownTotalExceeded => "table.markdown.total-exceeded",

    // --- Lists -------------------------------------------------------------
    /// Adjacent bullet lists with different bullet characters and no blank line
    /// between them.
    ListBulletChanged => "list.bullet-changed",
    /// A bullet list ended by a less-indented line directly after it, with no
    /// blank line in between, such as `- Title` directly over `=======`.
    ListBulletNoBlankLine => "list.bullet-no-blank-line",
    /// An enumerated list starting at an ordinal other than one. The list keeps
    /// its start value.
    ListEnumeratedStartNotOne => "list.enumerated-start-not-one",
    /// Lines that look like an enumerated list but whose enumerators do not run
    /// consecutively, so the block is parsed as a paragraph instead.
    ListEnumeratedNotRecognised => "list.enumerated-not-recognised",
    /// An enumerated list ended by a less-indented line directly after it, with no
    /// blank line in between.
    ListEnumeratedNoBlankLine => "list.enumerated-no-blank-line",
    /// An option list ended by a less-indented line directly after it, with no
    /// blank line in between, such as `-a  Description` directly over a
    /// paragraph.
    ListOptionNoBlankLine => "list.option-no-blank-line",
    /// A definition list ended by a line directly after it that is no further
    /// term, with no blank line in between, such as a paragraph directly below
    /// a definition.
    ListDefinitionNoBlankLine => "list.definition-no-blank-line",
    /// A field list ended by an unindented line directly after it that is no
    /// further field, with no blank line in between, such as `:orphan:`
    /// directly over a section title.
    ListFieldNoBlankLine => "list.field-no-blank-line",

    // --- Literal blocks ------------------------------------------------------
    /// A paragraph ending in `::` followed by neither an indented nor a quoted
    /// literal block. The paragraph keeps its single `:`, and no literal block
    /// is built.
    LiteralBlockExpected => "literal-block.expected",
    /// A quoted literal block ended by a line not starting with its quote
    /// character, which is read as the next block instead.
    LiteralBlockInconsistentQuoting => "literal-block.inconsistent-quoting",
    /// A quoted literal block ended by an indented line, which is read as a
    /// block quote instead.
    LiteralBlockUnexpectedIndentation => "literal-block.unexpected-indentation",

    /// An indented literal block ended by an unindented line directly after it,
    /// with no blank line in between.
    LiteralBlockNoBlankLine => "literal-block.no-blank-line",

    // --- Paragraphs ----------------------------------------------------------
    /// A paragraph ended by an indented line directly after it, with no blank
    /// line in between. The indented lines are read as a block of their own,
    /// a block quote unless the paragraph ends in `::`.
    ParagraphUnexpectedIndentation => "paragraph.unexpected-indentation",

    // --- Explicit markup -----------------------------------------------------
    /// A directive, comment, target or other `..` block ended by a
    /// less-indented line directly after it that opens no further one, with no
    /// blank line in between.
    ExplicitMarkupNoBlankLine => "explicit-markup.no-blank-line",

    // --- Block quotes --------------------------------------------------------
    /// A block quote ended because a less-indented line followed it directly,
    /// with no blank line in between.
    BlockQuoteUnindentNoBlankLine => "block-quote.unindent-no-blank-line",

    // --- Line blocks ---------------------------------------------------------
    /// A line block ended because a non-`|` line followed it directly, with
    /// no blank line in between.
    LineBlockEndsWithoutBlankLine => "line-block.ends-without-blank-line",

    // --- Nesting -------------------------------------------------------------
    /// Blocks nested more than 32 deep: lists, block quotes, table cells and
    /// directives inside each other, each `.. include::` around them counting
    /// as one. The blocks below that are shown as written, and the lines of a
    /// line block at its deepest level.
    BlockDepthExceeded => "block.depth-exceeded",
    /// Emphasis and links nested more than 20 deep inside each other. The
    /// markup below that has no effect: its text is shown and references in it
    /// still work, but a link there leads nowhere. Only Markdown can nest them:
    /// reStructuredText has no markup inside emphasis or a link.
    InlineDepthExceeded => "inline.depth-exceeded",

    // --- Markdown ----------------------------------------------------------
    /// Markdown markup this build knows but does not implement yet: the front
    /// matter keys `substitutions` and `html_meta`. It is shown as written.
    MarkdownUnsupported => "markdown.unsupported",
    /// The front matter of a Markdown document is not valid YAML, so none of
    /// its fields count. It is shown as written. Some YAML that Sphinx reads is
    /// refused as well: indent the lines on which a quoted text, a list or a
    /// mapping goes on, and put a blank before a comment.
    FrontMatterInvalidYaml => "front-matter.invalid-yaml",
    /// The front matter of a Markdown document is no mapping of names to
    /// values, such as `orphan: true`, or is empty. It has no effect.
    FrontMatterNotAMapping => "front-matter.not-a-mapping",
    /// A part of a Markdown document's front matter that is left out and shown
    /// as written: a value that is too large, holds itself or has a date as the
    /// name of a value in it, the text beside the dashes above the front
    /// matter, or front matter in a list item.
    FrontMatterDropped => "front-matter.dropped",
    /// A setting under `myst:` in the front matter of a Markdown document that
    /// has no effect: a name that is none of MyST-Parser's or that this build
    /// does not support, one only a whole library can set, or a value it does
    /// not take. Everything else that is set applies, but nothing in the front
    /// matter of an included file. `substitutions` beside `myst` instead of
    /// under it applies too, but is deprecated in MyST-Parser.
    FrontMatterInvalidSetting => "front-matter.invalid-setting",
    /// A footnote, or a reference to one, which this build does not implement.
    /// It is shown as written.
    FootnoteUnsupported => "footnote.unsupported",

    // --- Directives, generally ---------------------------------------------
    /// A directive name this build does not recognize. Its body is never
    /// parsed, so everything inside it is lost to every later phase — which is
    /// why this is reported rather than left to the visible error block the
    /// renderer draws in its place. Also reported where docutils silently reads
    /// a comment, for a name that differs from a directive's only in blanks
    /// or punctuation, such as ``code block`` for ``code-block``.
    DirectiveUnknown => "directive.unknown",
    /// An option the directive does not take. The option is ignored.
    DirectiveUnknownOption => "directive.unknown-option",
    /// An option Sphinx or the extension defining the directive takes, but this
    /// build does not implement. The option is ignored.
    DirectiveUnsupportedOption => "directive.unsupported-option",
    /// An option value that is not one the option takes, on an option with no
    /// code of its own for it. The option is ignored. Of a list of classes, only
    /// the names that no class can have, such as `123`, are left out.
    DirectiveInvalidOptionValue => "directive.invalid-option-value",
    /// An option written without the value it needs — a `:name:` with no
    /// label, a `:width:` with no length. The option is ignored.
    DirectiveEmptyOptionValue => "directive.empty-option-value",
    /// An option written more than once, under the same spelling, in one
    /// directive, which docutils refuses. Every one is read, in the order
    /// written.
    DirectiveDuplicateOption => "directive.duplicate-option",
    /// A flag option written with a value, which docutils refuses. The flag
    /// applies and the value is ignored. In Markdown, where `hidden: true` is
    /// usual, only a value that says no is reported.
    DirectiveFlagWithValue => "directive.flag-with-value",
    /// The options of a directive in Markdown are not YAML of the kind allowed
    /// there: a `:name value` without its second colon, a quote that is not
    /// closed. All options of that directive are ignored.
    DirectiveInvalidOptions => "directive.invalid-options",
    /// A `#` among the options of a directive in Markdown, after a blank or at
    /// the start of a line. It starts a comment, so `:caption: Issue #5` is
    /// only `Issue`. A value holding one needs quotes: `:caption: "Issue #5"`.
    DirectiveOptionComment => "directive.option-comment",
    /// A directive written with fewer arguments than it requires — an
    /// `.. image::` with no address, a `.. versionadded::` with no version.
    /// The directive is still read, without them.
    DirectiveMissingArgument => "directive.missing-argument",
    /// A directive written with more arguments than it accepts, when its last
    /// one does not take the rest of the line — `.. code-block:: python extra`.
    /// The surplus words are ignored.
    DirectiveTooManyArguments => "directive.too-many-arguments",
    /// Content written for a directive that takes none — below an
    /// `.. image::`, or text after a `.. sectnum::`'s `::`. The content is
    /// ignored.
    DirectiveContentNotPermitted => "directive.content-not-permitted",
    /// No content written for a directive that needs some — a `.. note::` or a
    /// `.. table::` with nothing below it but its options. The directive is
    /// still read, and drawn empty or as an error block.
    DirectiveMissingContent => "directive.missing-content",

    // --- `list-table` / `csv-table` shared options -------------------------
    /// A `list-table` or `csv-table` whose `:widths:` gives a different number of
    /// values than the table has columns.
    TableDataWidthsCountMismatch => "table.data.widths-count-mismatch",
    /// A `:widths:` value that is not `auto`, `grid`, or a list of integers.
    TableDataWidthsInvalid => "table.data.widths-invalid",
    /// An `:align:` value other than `left`, `center` or `right`.
    TableDataAlignInvalid => "table.data.align-invalid",
    /// A `:header-rows:` or `:stub-columns:` value that is not a non-negative
    /// integer.
    TableDataIntegerInvalid => "table.data.integer-invalid",
    /// A `list-table` row with a different number of cells than the table's first
    /// row.
    TableDataRowCellCount => "table.data.row-cell-count",
    /// A `list-table` whose body is not a single bullet list of rows, each itself
    /// a bullet list of cells.
    TableDataNotABulletList => "table.data.not-a-bullet-list",

    // --- `.. table::` directive ----------------------------------------------
    /// The directive's content parses, but isn't a table.
    TableDirectiveNotATable => "table.directive.not-a-table",
    /// The directive's content is more than just the one wrapped table.
    TableDirectiveMultipleBlocks => "table.directive.multiple-blocks",

    // --- `csv-table` data --------------------------------------------------
    /// A `csv-table` with a `:url:` option. Fetching over the network would make
    /// the build non-hermetic; download the data and use `:file:` instead.
    CsvUrlUnsupported => "csv.url-unsupported",
    /// A `csv-table` with both a `:file:` option and directive content.
    CsvFileAndContent => "csv.file-and-content",
    /// A `csv-table` with neither content nor a `:file:`, or whose data holds no
    /// rows.
    CsvNoData => "csv.no-data",
    /// A `csv-table` whose `:file:` could not be read — missing, outside the
    /// declared `parse_data`, or not readable.
    CsvFileUnreadable => "csv.file-unreadable",
    /// A `csv-table` `:encoding:` other than UTF-8 (or its ASCII subset), which is
    /// all this build decodes.
    CsvEncodingUnsupported => "csv.encoding-unsupported",
    /// A `csv-table` `:header:` option whose CSV could not be parsed.
    CsvMalformedHeader => "csv.malformed-header",
    /// A `csv-table` whose CSV data could not be parsed.
    CsvMalformedData => "csv.malformed-data",
    /// A `csv-table` asking for more `:header-rows:` than the table has rows.
    CsvHeaderRowsExceed => "csv.header-rows-exceed",
    /// A `csv-table` asking for more `:stub-columns:` than the table has columns.
    CsvStubColumnsExceed => "csv.stub-columns-exceed",
    /// A `csv-table` `:delim:`, `:quote:` or `:escape:` that is not a single
    /// character, `space`, `tab`, or a character code such as `0x20`.
    CsvDialectInvalidChar => "csv.dialect-invalid-char",
    /// A `csv-table` `:delim:`, `:quote:` or `:escape:` that is not an ASCII
    /// character.
    CsvDialectNonAscii => "csv.dialect-non-ascii",

    // --- `sphinx.ext.doctest` directives -----------------------------------
    /// A `:pyversion:` value that is not a comparison operator followed by a
    /// version, such as `>= 3.10`.
    DoctestPyVersionInvalid => "doctest.pyversion-invalid",
    /// A doctest flag in `:options:` not starting with `+` or `-`.
    DoctestFlagMissingSign => "doctest.flag-missing-sign",
    /// A doctest flag in `:options:` that Python's `doctest` module does not
    /// define.
    DoctestUnknownFlag => "doctest.unknown-flag",
    /// A doctest-family directive with an empty body, so there is nothing to run.
    DoctestNoCode => "doctest.no-code",
    /// An empty group name in a doctest-family directive's group argument. The
    /// block joins the `default` group.
    DoctestEmptyGroup => "doctest.empty-group",

    // --- `.. math::` and the math roles ------------------------------------
    /// LaTeX the math renderer rejected, reported while rendering rather than
    /// while parsing — the parser deliberately never inspects the LaTeX, since
    /// only the renderer knows the math backend.
    MathInvalidLatex => "math.invalid-latex",
    /// An equation label another document gives its own equation too, or its
    /// own document gives two equations. Neither equation can be referenced,
    /// nor is numbered, until one label is changed.
    MathDuplicateLabel => "math.duplicate-label",

    // --- `.. code-block::` / `.. code::` / `.. highlight::` ----------------
    /// A `:lineno-start:`, `:dedent:`, `:number-lines:` or `:linenothreshold:`
    /// whose value is not a positive integer.
    CodeBlockInvalidInteger => "code-block.invalid-integer",
    /// An `:emphasize-lines:` that could not be read, or that names a line the
    /// block does not have.
    CodeBlockEmphasizeLinesInvalid => "code-block.emphasize-lines-invalid",
    /// A language with no grammar behind it, so the block was left
    /// unhighlighted. Reported while rendering rather than while parsing:
    /// only the renderer knows the set of languages the backend supports.
    CodeBlockUnknownLanguage => "code-block.unknown-language",
    /// A grammar that failed part-way through highlighting, so the block was
    /// left unhighlighted. Also render-time, and for the same reason.
    CodeBlockHighlightFailed => "code-block.highlight-failed",

    // --- `.. role::` --------------------------------------------------------
    /// An argument that is not `name(base)`, or a name no role could be
    /// written with, so the role was not defined.
    RoleInvalidArgument => "role.invalid-argument",
    /// A base role other than `code`, or none at all — the only kind of role
    /// this build can derive — so the role was not defined.
    RoleUnsupportedBase => "role.unsupported-base",
    /// A name this build already gives a role, which a custom role could
    /// never take over — the built-in one is matched first — so it was not
    /// defined.
    RoleBuiltinName => "role.builtin-name",
    /// A `:class:` value that normalizes to no class name at all, so it was
    /// dropped.
    RoleInvalidClass => "role.invalid-class",

    // --- `.. default-role::` ------------------------------------------------
    /// An argument naming no role this build knows, so the default role was
    /// left as it was.
    DefaultRoleUnknownRole => "default-role.unknown-role",
    /// An argument of more than one word, so the default role was left as
    /// it was.
    DefaultRoleInvalidArgument => "default-role.invalid-argument",

    // --- interpreted text ----------------------------------------------------
    /// A role written both before and after the same text, as in
    /// ``:sub:`2`:sup: ``, which docutils allows only one of; shown as
    /// written.
    InterpretedMultipleRoles => "interpreted.multiple-roles",
    /// A role and a hyperlink reference's `_` on the same text, as in
    /// ``:ref:`x`_ ``, which cannot both apply; shown as written.
    InterpretedRoleAndReference => "interpreted.role-and-reference",
    /// A role name this build does not know — not one of its own, not one the
    /// entity schema declares, not one a `.. role::` defined above — so the
    /// text is shown as written. The bare name of another domain's role is one
    /// too: where `py` is the default domain, `:macro:` must be written
    /// `:c:macro:`. A role a declared Sphinx extension provides
    /// is lowered to *Information* by the language server.
    InterpretedUnknownRole => "interpreted.unknown-role",
    /// A role docutils or Sphinx defines that this build does not implement
    /// yet, such as `:kbd:` or `:envvar:`, so the text is shown as written.
    /// The language server reports it as *Information* in a Sphinx project.
    InterpretedUnsupportedRole => "interpreted.unsupported-role",
    /// A backquote opening interpreted text or a phrase reference that no
    /// backquote closes, as in `` `foo ``; shown as written, and the text
    /// after it is read as if it started there.
    InterpretedUnclosed => "interpreted.unclosed",

    // --- Emphasis, strong emphasis and inline literals -----------------------
    /// A `*` opening emphasis that no `*` closes, as in `*foo`; shown as
    /// written, and the text after it is read as if it started there.
    EmphasisUnclosed => "emphasis.unclosed",
    /// A `**` opening strong emphasis that no `**` closes, as in `**foo`;
    /// shown as written, and the text after it is read as if it started
    /// there.
    StrongUnclosed => "strong.unclosed",
    /// A ``` `` ``` opening an inline literal that no ``` `` ``` closes;
    /// shown as written, and the text after it is read as if it started
    /// there.
    LiteralUnclosed => "literal.unclosed",

    // --- `:code:` and the roles derived from it -----------------------------
    /// A language with no grammar behind it, so the code was left
    /// unhighlighted. Reported while rendering, as for a code block.
    CodeRoleUnknownLanguage => "code-role.unknown-language",
    /// A grammar that failed part-way through highlighting, so the code was
    /// left unhighlighted.
    CodeRoleHighlightFailed => "code-role.highlight-failed",

    // --- `.. image::` / `.. figure::` --------------------------------------
    /// A Markdown image without an address: `![alt]()`. It is shown as written.
    ImageNoDestination => "image.no-destination",
    /// A `:height:`, `:width:` or `:figwidth:` that is not a well-formed
    /// measurement, or that uses a unit CSS does not have.
    ImageInvalidLength => "image.invalid-length",
    /// A `:scale:` that is not a non-negative integer percentage.
    ImageInvalidScale => "image.invalid-scale",
    /// An `:align:` naming none of `left`/`center`/`right` or, on an image
    /// inside a substitution definition, none of `top`/`middle`/`bottom`. As
    /// in docutils, neither place accepts the other's values.
    ImageInvalidAlign => "image.invalid-align",
    /// A `:loading:` naming none of `embed`/`link`/`lazy`.
    ImageInvalidLoading => "image.invalid-loading",
    /// A `:scale:` with no `:width:` or `:height:` to apply it to. docutils
    /// would read the image file's own dimensions here; this build never opens
    /// the file while rendering, so the option is dropped rather than
    /// silently mis-sizing the image (see `docs/decisions/007-image-assets.md`).
    ImageScaleNoDimensions => "image.scale-no-dimensions",
    /// A `:loading: embed` on an external URL. Embedding one would mean
    /// fetching it during the build, which would stop the build being
    /// hermetic, so the image is linked instead.
    ImageEmbedExternal => "image.embed-external",
    /// A `:loading: embed` whose bytes never reached the renderer — in a Bazel
    /// build, an image missing from the library's `images` attribute. Reported
    /// while rendering, since only there is the asset sidecar known.
    ImageEmbedUnavailable => "image.embed-unavailable",

    // --- `:download:` -------------------------------------------------------
    /// A `:download:` naming a project file that never reached the site's
    /// `_downloads/` directory — in a Bazel build, a file missing from the
    /// library's `downloads` attribute. Fails the build rather than warning,
    /// as an undeclared image does: the page would otherwise ship a link to
    /// nothing. Reported by the site's asset validation, the one step that
    /// sees both the documents and the bundle.
    DownloadUndeclared => "download.undeclared",
    /// A `.. image::`, `.. figure::` or `.. |name| image::` naming a project
    /// file that never reached the site's `_images/` directory — in a Bazel
    /// build, a file missing from the `images` attribute of every library of
    /// the site. Fails the build: the page would otherwise show a broken
    /// picture.
    ImageUndeclared => "image.undeclared",
    /// A `.. image::`, `.. figure::`, `.. |name| image::` or Markdown image
    /// whose path leads above the source root (`../logo.png` in a page at the
    /// root), where no build reads a file. Move the file below the root and
    /// change the path. Fails the build, and no `.. noqa:` suppresses it: the
    /// page would show a broken picture, or another one of that name.
    ImageAboveSourceRoot => "image.above-source-root",
    /// A `:download:` or a Markdown link to a `path:` that leads above the
    /// source root, as ``image.above-source-root`` is for a picture.
    DownloadAboveSourceRoot => "download.above-source-root",

    /// Content of a `{figure-md}` that is not one image and, below it, one
    /// paragraph as its caption. The directive is shown as written.
    FigureMdInvalidContent => "figure-md.invalid-content",

    // --- `.. include::` ----------------------------------------------------
    /// The named file could not be read — in a Bazel build, usually one
    /// missing from the library's `parse_data` attribute.
    IncludeFileUnreadable => "include.file-unreadable",
    /// A file that includes itself, directly or through a chain of other
    /// files. The chain is named in the message, since the offending edit may
    /// be in any link of it. A file may include another part of itself,
    /// selected by other options, and may show itself with `:literal:` or
    /// `:code:`.
    IncludeCycle => "include.cycle",
    /// Includes nested more deeply than the parser will follow. Distinct from
    /// [`Self::IncludeCycle`]: a very deep but finite chain is not a mistake in
    /// the same way, and the fix is different.
    IncludeDepthExceeded => "include.depth-exceeded",
    /// The files a document includes more than once add up to more than
    /// 16 MiB, each include but a file's first counting for at least 1 KiB.
    /// Files that include each other, or parts of themselves, several times
    /// over multiply with every level.
    IncludeTotalExceeded => "include.total-exceeded",
    /// A `:start-after:`, `:end-before:`, `:start-at:` or `:end-at:` whose
    /// text is not in the file, or an end marker that is not below the start
    /// marker, so the selection could not be made.
    IncludeTextNotFound => "include.text-not-found",
    /// A `:start-line:`/`:end-line:`/`:lines:` naming a range the file does
    /// not have, or one that ends before it begins. `:lines:` counts within the
    /// part any markers select, and the lines that do exist are still shown.
    IncludeInvalidLineRange => "include.invalid-line-range",
    /// Selection options that between them select nothing, so the directive
    /// would silently contribute an empty block.
    IncludeEmptySelection => "include.empty-selection",
    /// An `:encoding:` other than UTF-8 or a subset of it.
    IncludeEncodingUnsupported => "include.encoding-unsupported",
    /// A `:tab-width:` that is not an integer.
    IncludeInvalidTabWidth => "include.invalid-tab-width",
    /// A `:parser:` on `.. include::` naming none this build has. It reads
    /// `rst` and `myst`, also under the other names docutils and MyST-Parser
    /// have for them. The file is read as if the option were not there.
    IncludeUnknownParser => "include.unknown-parser",
    /// Two options that contradict each other, on `.. include::` or
    /// `.. literalinclude::`: `:start-after:` with `:start-at:`, `:diff:` with
    /// one selecting or numbering lines. Sphinx refuses the directive; here
    /// it is shown without the option the message names as ignored.
    IncludeConflictingOptions => "include.conflicting-options",

    // --- `.. literalinclude::` ---------------------------------------------
    /// The `:diff:` file could not be read. Separate from
    /// [`Self::IncludeFileUnreadable`] so a document can suppress one without
    /// the other — they are different files and different mistakes.
    LiteralIncludeDiffUnreadable => "literalinclude.diff-unreadable",
    /// A `:lineno-match:` on a selection that is not one contiguous run of
    /// lines, so there is no single number the first line could carry.
    LiteralIncludeLinenoMatchUnusable => "literalinclude.lineno-match-unusable",
    /// A `:pyobject:`, which would need a Python parser to find the named
    /// class or function. Refused rather than ignored, so the page never
    /// silently shows the whole file where one function was meant.
    LiteralIncludePyObjectUnsupported => "literalinclude.pyobject-unsupported",

    // --- Documents -----------------------------------------------------------
    /// Two documents with one name in different formats, `guide.rst` beside
    /// `guide.md`: both would be written to `guide.html`, and nothing says
    /// which of them a link to `guide` means. This fails the build, so
    /// `.. noqa:` cannot silence it; rename one of the files.
    DocumentDuplicateName => "document.duplicate-name",

    // --- `.. toctree::` ----------------------------------------------------
    /// A `:maxdepth:` whose value is not a positive integer. Sphinx would
    /// treat the directive as having no depth limit at all, which silently
    /// renders a far larger tree than the author asked for.
    ToctreeMaxdepthInvalid => "toctree.maxdepth-invalid",
    /// A `:numbered:` whose value is present but is not a positive integer.
    ToctreeNumberedInvalid => "toctree.numbered-invalid",
    /// An entry naming a document the project does not contain. Detected while
    /// building the project index, since only there is the document list known.
    ToctreeMissingDocument => "toctree.missing-document",
    /// A `:glob:` pattern that matched no document.
    ToctreeGlobNoMatch => "toctree.glob-no-match",
    /// A document reached by two different toctrees, so it appears twice in the
    /// navigation and only the first position orders it.
    ToctreeDuplicateEntry => "toctree.duplicate-entry",
    /// A document in no toctree that the navigation reaches, so a reader can
    /// only arrive at it by following a cross-reference. The toctrees that do
    /// list it may be those of an orphan, or form a cycle. One that another
    /// document includes is not reported. Suppress with a leading `:orphan:`
    /// field.
    ///
    /// When the site's `root_doc` names no document, every document that no
    /// toctree lists could be the front page. If there are several, each is
    /// reported: set `root_doc` in `rinx.toml` (`conf.py` in a Sphinx project)
    /// to the one that is.
    ToctreeOrphanDocument => "toctree.orphan-document",
    /// An entry naming a document of no library in its own library's `deps`.
    /// In a Bazel build a toctree is a dependency, so this fails the build
    /// even when another library of the site holds the document; `.. noqa:`
    /// cannot silence it, being a fault of the build file, not the document.
    /// Also given for an entry ending in the other format's suffix (`page.md`
    /// where the document is `page.rst`); there the entry is what to correct.
    ToctreeUndeclaredDependency => "toctree.undeclared-dependency",
    /// A `:glob:` pattern matching no document of its library or the
    /// libraries in its `deps`. Fails a Bazel build as an undeclared entry
    /// does, since the pattern is expanded against the declared documents.
    ToctreeGlobMatchesNoDependency => "toctree.glob-matches-no-dependency",

    // --- Hyperlink targets ---------------------------------------------------
    /// A `.. _` line that is no hyperlink target: its name is not ended by a
    /// colon followed by a blank or the end of the line (`.. _name`,
    /// `.. _a:b`), opens with an underscore (`.. __a: url`), or opens a
    /// backquote it never closes. docutils' "malformed hyperlink target". The
    /// line stays on the page as a paragraph. A name holding such a colon or
    /// underscore is written escaped (`.. _a\: b: url`) or in backquotes
    /// (`` .. _`a: b`: url ``).
    TargetMalformed => "target.malformed",
    /// A `` _` `` opening an inline internal target that no backquote closes,
    /// as in `` _`foo ``; shown as written, and the text after it is read as
    /// if it started there.
    TargetUnclosed => "target.unclosed",

    // --- Definitions several documents claim --------------------------------
    /// A label, `:name:` or other `:ref:` target another document defines too,
    /// or an explicit target name — a label, inline target, `:name:`, external
    /// target or embedded `` `text <url>`_ `` — its own document gives two meanings.
    /// Neither is a target until one is renamed: whichever won would depend
    /// on the order the definitions were read in. Repeating one URL under one
    /// name is fine.
    TargetDuplicateName => "target.duplicate-name",
    /// A glossary term another document defines too, or its own document
    /// defines twice. Neither definition is reached by `:term:` until one is
    /// removed.
    GlossaryDuplicateTerm => "glossary.duplicate-term",
    /// A `.. glossary::` term directly below the definition of the one before
    /// it. Sphinx's "glossary term must be preceded by empty line". It is read
    /// as a term all the same.
    GlossaryNoBlankLine => "glossary.no-blank-line",
    /// A `.. glossary::` term below another one and a blank line, where the
    /// first has no definition. Sphinx's "glossary terms must not be separated
    /// by empty lines". Both terms share the definition that follows, so a
    /// term whose definition is missing gets the next one's.
    GlossarySeparatedTerms => "glossary.separated-terms",
    /// Indented text in a `.. glossary::` above its first term. Sphinx's
    /// "glossary seems to be misformatted, check indentation", which drops the
    /// text. Here it is shown, as a definition without a term.
    GlossaryDefinitionWithoutTerm => "glossary.definition-without-term",
    /// A directive, target or substitution definition between the entries of a
    /// `.. glossary::`, which holds only terms and definitions. Sphinx drops
    /// it, and the lines indented below it, without a word, as it does a
    /// comment. It is dropped here too. Indent it to make it part of a
    /// definition, or move it out of the glossary.
    GlossaryDroppedMarkup => "glossary.dropped-markup",
    /// A domain object (a function, class, option, …) another document
    /// describes too, or its own document describes twice. Neither
    /// description is a target until all but one are marked `:no-index:`, as
    /// Sphinx advises. Several signatures of one name in one directive are
    /// one description.
    ObjectDuplicateDescription => "object.duplicate-description",

    // --- `.. contents::` -----------------------------------------------------
    /// A `:depth:` whose value is not a positive integer. Sphinx would treat
    /// the directive as having no depth limit at all, which silently lists a
    /// far deeper tree than the author asked for.
    ContentsDepthInvalid => "contents.depth-invalid",
    /// A `:backlinks:` value other than `entry`, `top` or `none`.
    ContentsBacklinksInvalid => "contents.backlinks-invalid",

    // --- `.. dropdown::` ----------------------------------------------------
    /// A `:color:` naming none of the eleven semantic colours. The summary is
    /// left unpainted rather than given a class no stylesheet defines.
    DropdownInvalidColor => "dropdown.invalid-color",
    /// An `:icon:` naming no octicon. Reported here, while parsing, because
    /// this is where the `:icon:` line can be pointed at — the name itself is
    /// checked against the icon set the renderer draws from.
    DropdownUnknownIcon => "dropdown.unknown-icon",
    /// A `:chevron:` other than `right-down` or `down-up`.
    DropdownInvalidChevron => "dropdown.invalid-chevron",
    /// An `:animate:` other than `fade-in` or `fade-in-slide-down`.
    DropdownInvalidAnimate => "dropdown.invalid-animate",
    /// A `:margin:` that is neither one nor four values, or that names a step
    /// off the 0–5 scale.
    DropdownInvalidMargin => "dropdown.invalid-margin",

    // --- `.. grid::` / `.. grid-item::` -------------------------------------
    //
    // One family for both directives, as `entity-table.*` is one family for
    // both its spellings: a code names the construct, and a grid and its
    // items are one construct written in two directives.
    /// A `.. grid::` argument or a `:columns:` that is neither one nor four
    /// values, or that names something other than `auto` or a column from 1
    /// to 12. The row or item is rendered without column classes rather than
    /// refused — see `grid.rs` for why a grid never dies of a bad option.
    GridInvalidColumns => "grid.invalid-columns",
    /// A `:gutter:` that is neither one nor four values, or that names a step
    /// off the 0–5 scale. `auto` is a step a column count allows and a gutter
    /// does not, and lands here.
    GridInvalidGutter => "grid.invalid-gutter",
    /// A `:margin:` or `:padding:` that is neither one nor four values, or
    /// that names a step off the scale.
    GridInvalidSpacing => "grid.invalid-spacing",
    /// A `:child-align:` other than `start`, `end`, `center`, `justify` or
    /// `spaced`.
    GridInvalidChildAlign => "grid.invalid-child-align",
    /// A `:child-direction:` other than `column` or `row`.
    GridInvalidChildDirection => "grid.invalid-child-direction",
    /// Content written directly inside a `.. grid::` that is not a
    /// `.. grid-item::`. Reported and *kept*, as sphinx-design keeps it: the
    /// layout is wrong, but dropping the content would be worse.
    GridUnexpectedChild => "grid.unexpected-child",
    /// A `.. grid-item::` written outside any `.. grid::`. Likewise reported
    /// and still rendered.
    GridItemOutsideGrid => "grid.item-outside-grid",

    // --- Examples in both formats ------------------------------------------
    /// The two sources of a `.. markup-example::` render to different content.
    /// The page shows what the reStructuredText one renders to.
    MarkupExampleResultsDiffer => "markup-example.results-differ",
    /// A `.. markup-example::` without a `.. rst-example::` or without a
    /// `.. myst-example::`. The source it has is shown alone.
    MarkupExampleMissingSource => "markup-example.missing-source",
    /// Content of a `.. markup-example::` that is not one of its two sources,
    /// such as a paragraph or a second `.. rst-example::`. It is shown below the
    /// example.
    MarkupExampleUnexpectedChild => "markup-example.unexpected-child",
    /// A caption, or an option such as `:name:`, on a source inside a
    /// `.. markup-example::`. It belongs on the `.. markup-example::`, and is
    /// ignored on the source.
    MarkupExampleMisplacedOption => "markup-example.misplaced-option",

    // --- `.. rubric::` -----------------------------------------------------
    /// A `:heading-level:` other than a number from 1 to 6. The rubric is
    /// rendered as if the option were not written.
    RubricInvalidHeadingLevel => "rubric.invalid-heading-level",

    // --- `.. button-link::` -------------------------------------------------
    //
    // Named for the directive rather than for buttons in general: sphinx-design
    // builds two of them from one base class, and `.. button-ref::` — which
    // this build does not yet have — is a second *construct*, not a second
    // spelling of this one. See `docs/decisions/018-button-link.md`.
    /// A `:color:` naming none of the eleven semantic colours. The button is
    /// left unpainted rather than given a class no stylesheet defines.
    ButtonLinkInvalidColor => "button-link.invalid-color",
    /// An `:align:` other than `left`, `right`, `center` or `justify`.
    ButtonLinkInvalidAlign => "button-link.invalid-align",
    /// An `:outline:` with no `:color:` to outline. sphinx-design produces no
    /// class at all for that pair, so the option silently does nothing —
    /// reported for the reason `uml.unusable-scale` is.
    ButtonLinkUnusableOutline => "button-link.unusable-outline",
    /// A reference, another link or an image with a `:target:` in a button's
    /// label, which would nest one link inside another. It is drawn without
    /// its link.
    ButtonLinkNestedReference => "button-link.nested-reference",

    // --- `.. sectnum::` / `.. section-numbering::` --------------------------
    /// A `:depth:` whose value is not a positive integer. Treated as no depth
    /// limit, matching `.. contents::`'s own `:depth:`.
    SectnumDepthInvalid => "sectnum.depth-invalid",
    /// A `:start:` whose value is not a positive integer (`0` included — there
    /// is no sensible number to display at that value). The default of `1`
    /// is kept instead.
    SectnumStartInvalid => "sectnum.start-invalid",

    // --- `.. index::` ------------------------------------------------------
    /// A `single:` entry with no value — Sphinx's "invalid single index
    /// entry". No entry is made.
    IndexInvalidSingle => "index.invalid-single",
    /// A `pair:` entry without two `;`-separated parts — Sphinx's "invalid pair
    /// index entry". No entry is made.
    IndexInvalidPair => "index.invalid-pair",
    /// A `triple:` entry without three `;`-separated parts. No entry is made.
    IndexInvalidTriple => "index.invalid-triple",
    /// A `see:` entry without two `;`-separated parts. No entry is made.
    IndexInvalidSee => "index.invalid-see",
    /// A `seealso:` entry without two `;`-separated parts. No entry is made.
    IndexInvalidSeeAlso => "index.invalid-seealso",

    // --- Signatures --------------------------------------------------------
    /// A `c:function`/`c:type` signature the C declaration parser could not
    /// read, so the name came from the fallback heuristic.
    CDeclUnparsed => "c-decl.unparsed",
    /// An `.. option::` spec that does not look like any recognised form.
    OptionMalformedSpec => "option.malformed-spec",

    // --- Substitution definitions (`.. |name| replace::` and friends) ------
    /// A `|name|` reference matching no substitution definition, in this
    /// document or case-insensitively. In Markdown, a `{{ name }}` that names a
    /// value the settings do not have, or an attribute the value does not have.
    SubstitutionUndefined => "substitution.undefined",
    /// A `.. |name|` line that is no well-formed substitution definition: no
    /// `|` directly after the name and before a blank ends it (`.. |name`), no
    /// directive follows it (`.. |name| text`), or its `replace` holds no
    /// text, a second paragraph or a target (`` _`text` ``), which each use
    /// of the substitution would define again. docutils' "malformed
    /// substitution definition", "Substitution definition empty or invalid"
    /// and "Targets … are not supported in a substitution definition". The
    /// source stays on the page or, when only a blank is out of place
    /// (`.. |name|replace:: text`), a paragraph too many or a target its
    /// text, the name is defined all the same.
    SubstitutionMalformed => "substitution.malformed",
    /// The same substitution name defined more than once. The first
    /// definition wins; the rest are reported and ignored.
    SubstitutionDuplicateDefinition => "substitution.duplicate-definition",
    /// A `replace` substitution whose content refers back to itself, directly
    /// or through a chain of other substitutions. In Markdown, a `{{ name }}`
    /// in the value of `name` itself, directly or through other values.
    SubstitutionCircularReference => "substitution.circular-reference",
    /// A chain of more than 32 `replace` substitutions, each holding a
    /// reference to the next. Emphasis and links around the references, which
    /// only Markdown can write, count towards the 32. The reference below that
    /// is shown as written. In Markdown, a `{{ name }}` in too many
    /// substitutions and blocks.
    SubstitutionDepthExceeded => "substitution.depth-exceeded",
    /// The content put in place of a document's substitution references adds
    /// up to more than 16 MiB, counted as it is stored in the `.ast` file and
    /// including references inside definitions. Definitions that each use the
    /// next one several times over multiply with every level. A reference that
    /// does not fit is shown as written. In Markdown the classes above a
    /// paragraph count as well for each further part that directives split it
    /// into; the parts they do not fit on have none.
    SubstitutionTotalExceeded => "substitution.total-exceeded",
    /// A number in a `unicode` substitution that is the code of no
    /// character text can hold, such as `U+110000` or `0`; shown as written.
    SubstitutionInvalidUnicodeCode => "substitution.invalid-unicode-code",
    /// A `:name:` on an image inside a substitution definition. docutils
    /// refuses this: a substitution may be referenced more than once, but a
    /// name must be unique.
    SubstitutionImageNameNotAllowed => "substitution.image-name-not-allowed",
    /// A `|` opening a substitution reference that no `|` closes, as in
    /// `|foo`; shown as written, and the text after it is read as if it
    /// started there.
    SubstitutionUnclosed => "substitution.unclosed",
    /// What stands between the braces of a `{{ … }}` in Markdown is no
    /// expression, uses a filter there is not, or cannot be evaluated; shown
    /// as written.
    SubstitutionInvalidExpression => "substitution.invalid-expression",
    /// A `{{ name }}` within a heading, emphasis or other markup of a Markdown
    /// document that stands for a directive, which is a block; shown as
    /// written. In a paragraph or a table's cell it may stand.
    SubstitutionMisplacedDirective => "substitution.misplaced-directive",

    // --- Entities (project-declared types), reported by parse and index ----
    /// An option on an entity directive that its type declares as neither an
    /// attribute nor a relation.
    EntityUnknownAttribute => "entity.unknown-attribute",
    /// An attribute value that does not fit its declared type — a word where
    /// an `int` was declared, a value outside an `enum`'s permitted set.
    EntityInvalidAttributeValue => "entity.invalid-attribute-value",
    /// A `required` attribute the entity did not give a value for.
    EntityMissingRequiredAttribute => "entity.missing-required-attribute",
    /// A directive argument a type takes none of, or one with more
    /// comma-separated parts than the type declares fields.
    EntityMalformedArgument => "entity.malformed-argument",
    /// An `:id:` that is not a legal entity id, or one that could not be
    /// derived because a source attribute had no value.
    EntityInvalidId => "entity.invalid-id",
    /// A legal id that does not match its type's declared `id.pattern`. Kept
    /// apart from `entity.invalid-id` because the entity keeps this id and
    /// links to it resolve: what is broken is a naming convention, which a
    /// migrating project may want to silence on its own.
    EntityIdPatternMismatch => "entity.id-pattern-mismatch",
    /// Two entities in the project claiming one id: found by the parse when
    /// one document declares both, else by the index phase, which is the
    /// first to see every document. Neither entity is indexed until one id is
    /// changed.
    EntityDuplicateId => "entity.duplicate-id",
    /// A relation or role naming an entity that no document declares.
    EntityUnknownTarget => "entity.unknown-target",
    /// A relation target whose type is outside the relation's declared `to`.
    EntityDisallowedRelation => "entity.disallowed-relation",
    /// A `required` relation the entity named no target for.
    EntityMissingRequiredRelation => "entity.missing-required-relation",
    /// Several targets on a relation declared to take exactly one.
    EntityMultipleRelationTargets => "entity.multiple-relation-targets",
    /// A sub-directive inside an entity that its type does not declare as a
    /// section.
    EntityUnknownSection => "entity.unknown-section",
    /// A section directive written outside any entity, which would otherwise
    /// render as nothing at all.
    EntitySectionOutsideEntity => "entity.section-outside-entity",
    /// A section written more than once without being declared `multiple`.
    EntityDuplicateSection => "entity.duplicate-section",
    /// A `required` section the entity did not write.
    EntityMissingRequiredSection => "entity.missing-required-section",
    /// A role reference resolving to an entity whose type the role does not
    /// accept. Links anyway, as a domain-object type mismatch does.
    EntityRoleTypeMismatch => "entity.role-type-mismatch",
    /// A document parsed against a different schema than the one the index is
    /// being built with — a build misconfiguration that would otherwise
    /// produce quietly wrong output.
    EntitySchemaMismatch => "entity.schema-mismatch",

    // --- `.. entity-table::` / `.. needtable::` ----------------------------
    //
    // One family for both spellings of the directive: an author who wrote
    // `.. needtable::` still suppresses with `entity-table.*`, because a code
    // names the construct rather than the name it was written under.
    /// A `:filter:` this build's filter language cannot evaluate — either a
    /// syntax error, or a Python construct it deliberately does not support.
    /// The table still renders, listing everything, rather than vanishing.
    EntityTableInvalidFilter => "entity-table.invalid-filter",
    /// A `:filter:`, `:columns:` or `:sort:` naming a field no entity type
    /// declares and that is none of the built-in ones. Reported while parsing,
    /// where the schema is already in hand, rather than silently matching or
    /// showing nothing.
    EntityTableUnknownField => "entity-table.unknown-field",
    /// Both `:widths:` and its sphinx-needs spelling `:colwidths:` given at
    /// once. Neither is guessed at, since the two disagreeing is exactly the
    /// case where picking one silently renders the wrong table.
    EntityTableDuplicateWidths => "entity-table.duplicate-widths",
    /// A `:columns:` naming no column, or a `:sort:` naming several fields.
    /// The option is ignored.
    EntityTableInvalidValue => "entity-table.invalid-value",
    /// A `:style:` this build has no rendering for — `datatables`, which is a
    /// JavaScript feature. A static table is rendered instead.
    EntityTableUnsupportedStyle => "entity-table.unsupported-style",
    /// A table whose filter matched no entity at all. Reported for the reason
    /// `.. literalinclude::` reports every way of selecting nothing: an empty
    /// table is far more often a mistaken filter than an intended statement.
    EntityTableEmptyResult => "entity-table.empty-result",

    // --- `.. entity-flow::` / `.. needflow::` ------------------------------
    //
    // One family for both spellings, as `entity-table.*` is one for its own
    // pair. Its own family rather than `uml.*`, even though a flowchart ends
    // as a compiled PlantUML picture like every diagram does: what can go
    // wrong here is a *question* about the entity graph, not a template, and
    // `uml.invalid-filter` on a directive holding no template names a
    // construct that is not there.
    /// A `:filter:` this build's filter language cannot evaluate. The
    /// flowchart still draws, showing everything, for the reason
    /// `entity-table.invalid-filter` still lists everything.
    EntityFlowInvalidFilter => "entity-flow.invalid-filter",
    /// A `:filter:` naming a field no entity type declares and that is none of
    /// the built-in ones. Reported while parsing, where the schema is in hand.
    EntityFlowUnknownField => "entity-flow.unknown-field",
    /// A `:relations:` entry naming a relation no entity type declares. The
    /// remaining entries are still drawn, since one misspelling should not
    /// cost every edge.
    EntityFlowUnknownRelation => "entity-flow.unknown-relation",
    /// A `:direction:` naming a layout `PlantUML` cannot draw. The default is
    /// used instead.
    EntityFlowInvalidDirection => "entity-flow.invalid-direction",
    /// An `:align:` that is not one of docutils' three.
    EntityFlowInvalidAlign => "entity-flow.invalid-align",
    /// A `:scale:` that is not a non-negative percentage.
    EntityFlowInvalidScale => "entity-flow.invalid-scale",
    /// A `:width:` that is not a length or a percentage.
    EntityFlowInvalidWidth => "entity-flow.invalid-width",
    /// A `:scale:` with no `:width:` to apply to. Reported for the reason
    /// `uml.unusable-scale` is: the compiled SVG is never opened while
    /// rendering, so it has no size of its own to scale.
    EntityFlowUnusableScale => "entity-flow.unusable-scale",
    /// A flowchart whose filter matched no entity at all, so there was nothing
    /// to draw. Reported for the reason `entity-table.empty-result` is, and it
    /// has to be: `PlantUML` rejects an empty diagram, so compiling one would
    /// fail the build with a syntax error naming a generated file.
    EntityFlowEmptyResult => "entity-flow.empty-result",
    /// A `:config:` naming a preamble the site config does not declare.
    EntityFlowUnknownConfig => "entity-flow.unknown-config",
    /// A flowchart written in a library that did not opt in to diagrams.
    /// Fails the parse, as `uml.diagrams-disabled` does and for the same
    /// reason: the picture would silently never be compiled.
    EntityFlowDiagramsDisabled => "entity-flow.diagrams-disabled",

    // --- `.. entity-sequence::` / `.. needsequence::` ----------------------
    //
    // One family for both spellings, and its own rather than `entity-flow.*`
    // for the reason that one is not `uml.*`: a code names the construct, and a
    // sequence diagram's question — a walk from start entities along message
    // relations — is not a flowchart's.
    /// A sequence diagram with no `:start:`, or one listing no entity. There is
    /// nowhere to begin the walk, so the directive degrades to an error block.
    EntitySequenceMissingStart => "entity-sequence.missing-start",
    /// A `:start:` entry that is not a well-formed entity id. The remaining
    /// entries are still walked.
    EntitySequenceInvalidStart => "entity-sequence.invalid-start",
    /// A sequence diagram with no `:relations:`/`:link_types:`. Mandatory,
    /// unlike sphinx-needs' default of `links`: neither that name nor "every
    /// relation the schema declares" describes which edges are messages.
    EntitySequenceMissingRelations => "entity-sequence.missing-relations",
    /// A `:relations:` entry naming a relation no entity type declares. The
    /// remaining entries are still walked.
    EntitySequenceUnknownRelation => "entity-sequence.unknown-relation",
    /// A `:filter:` this build's filter language cannot evaluate. The diagram
    /// still draws, keeping every receiver.
    EntitySequenceInvalidFilter => "entity-sequence.invalid-filter",
    /// A `:filter:` naming a field no entity type declares and that is none of
    /// the built-in ones.
    EntitySequenceUnknownField => "entity-sequence.unknown-field",
    /// A `:max-items:` that is not a non-negative whole number.
    EntitySequenceInvalidMaxItems => "entity-sequence.invalid-max-items",
    /// An `:align:` that is not one of docutils' three.
    EntitySequenceInvalidAlign => "entity-sequence.invalid-align",
    /// A `:scale:` that is not a non-negative percentage.
    EntitySequenceInvalidScale => "entity-sequence.invalid-scale",
    /// A `:width:` that is not a length or a percentage.
    EntitySequenceInvalidWidth => "entity-sequence.invalid-width",
    /// A `:scale:` with no `:width:` to apply to, for `uml.unusable-scale`'s
    /// reason.
    EntitySequenceUnusableScale => "entity-sequence.unusable-scale",
    /// A `:start:` entry naming no entity in the project. The other starts are
    /// still walked — sphinx-needs aborts the whole build here instead.
    EntitySequenceUnknownStart => "entity-sequence.unknown-start",
    /// A walk that found no message at all, so there was nothing to draw.
    /// `PlantUML` would otherwise be handed a picture of lone lifelines.
    EntitySequenceEmptyResult => "entity-sequence.empty-result",
    /// A `:config:` naming a preamble the site config does not declare.
    EntitySequenceUnknownConfig => "entity-sequence.unknown-config",
    /// A walk that found more messages than `:max-items:` allows, so the
    /// picture shows only the first ones. Reported as well as noted on the
    /// page, as sphinx-needs does, so whoever runs the build learns of it
    /// without reading every page; a deliberate cap is silenced with `.. noqa:`.
    EntitySequenceTruncated => "entity-sequence.truncated",
    /// A sequence diagram written in a library that did not opt in to
    /// diagrams, for `entity-flow.diagrams-disabled`'s reason.
    EntitySequenceDiagramsDisabled => "entity-sequence.diagrams-disabled",

    // --- `.. entity-pie::` / `.. needpie::` --------------------------------
    //
    // One family for both spellings, as the two families above are for their
    // own pairs, and its own family for the reason `entity-flow.*` is not
    // `uml.*`: a code names the construct. Nothing here is `uml.*` in any
    // case — a pie is drawn as SVG by the render action, never compiled, so
    // it has no `:config:`, no hash and no `diagrams-disabled`.
    /// A slice's filter, or the chart's own `:filter:`, that this build's
    /// filter language cannot evaluate. The slice still counts, selecting
    /// everything, for the reason `entity-table.invalid-filter` still lists
    /// everything: the diagnostic says what is wrong, and an empty wedge on
    /// top of it would hide what the author was reaching for.
    EntityPieInvalidFilter => "entity-pie.invalid-filter",
    /// A filter naming a field no entity type declares and that is none of the
    /// built-in ones. Reported while parsing, where the schema is in hand.
    EntityPieUnknownField => "entity-pie.unknown-field",
    /// A chart whose body holds no content line at all, so there is nothing to
    /// count and no chart to draw. Reported while parsing, unlike
    /// `entity-pie.empty-result`, because the body is this document's own text.
    EntityPieNoSlices => "entity-pie.no-slices",
    /// More or fewer `:labels:` than content lines. They pair by position, so
    /// a mismatch means at least one wedge is named wrongly or not at all —
    /// the wedges are still drawn, and the surplus labels dropped.
    EntityPieLabelCountMismatch => "entity-pie.label-count-mismatch",
    /// A `:colors:` entry that is not a colour this build can draw with. The
    /// built-in palette is used for that wedge instead.
    EntityPieInvalidColor => "entity-pie.invalid-color",
    /// An `:align:` that is not one of docutils' three.
    EntityPieInvalidAlign => "entity-pie.invalid-align",
    /// A `:scale:` that is not a non-negative percentage.
    EntityPieInvalidScale => "entity-pie.invalid-scale",
    /// A `:width:` that is not a length or a percentage.
    EntityPieInvalidWidth => "entity-pie.invalid-width",
    /// A `:scale:` with no `:width:` to apply to. The chart is drawn at a size
    /// this build chooses, so a bare percentage has nothing to scale.
    EntityPieUnusableScale => "entity-pie.unusable-scale",
    /// A chart every one of whose wedges counted zero, so there is no chart to
    /// draw at all. Reported for the reason `entity-table.empty-result` is,
    /// and only the renderer can raise it: whether a filter selects anything
    /// depends on every document in the project.
    EntityPieEmptyResult => "entity-pie.empty-result",

    // --- `.. entity-bar::` / `.. needbar::` --------------------------------
    //
    // One family for both spellings, and its own rather than `entity-pie.*`'s
    // although most codes mirror it: a code names the construct. Like a pie,
    // a bar chart is drawn by the render action and never compiled, so there
    // is no `diagrams-disabled` here either.
    /// A cell's filter, or the chart's own `:filter:`, that this build's
    /// filter language cannot evaluate. The cell still counts, selecting
    /// everything, for `entity-pie.invalid-filter`'s reason.
    EntityBarInvalidFilter => "entity-bar.invalid-filter",
    /// A filter naming a field no entity type declares and that is none of the
    /// built-in ones. Reported while parsing, where the schema is in hand.
    EntityBarUnknownField => "entity-bar.unknown-field",
    /// A chart whose body holds no values at all once label rows and columns
    /// are taken out. Reported while parsing, because the body is this
    /// document's own text.
    EntityBarNoData => "entity-bar.no-data",
    /// A content line with a different number of cells from the first. The
    /// grid is widened to its longest row with zero cells, rather than
    /// refused as sphinx-needs does, so the data written is still drawn.
    EntityBarRaggedRow => "entity-bar.ragged-row",
    /// More or fewer `:xlabels:`/`:ylabels:` than the grid has columns/rows.
    /// They pair by position, so at least one bar is named wrongly; the bars
    /// are still drawn and the surplus labels dropped.
    EntityBarLabelCountMismatch => "entity-bar.label-count-mismatch",
    /// A `:colors:` or `:text_color:` entry that is not a colour this build
    /// can draw with.
    EntityBarInvalidColor => "entity-bar.invalid-color",
    /// A `:xlabels_rotation:`, `:ylabels_rotation:` or `:sum_rotation:` that
    /// is not a whole number of degrees. sphinx-needs silently ignores one;
    /// here the text is drawn unrotated and the line reported.
    EntityBarInvalidRotation => "entity-bar.invalid-rotation",
    /// An `:align:` that is not one of docutils' three.
    EntityBarInvalidAlign => "entity-bar.invalid-align",
    /// A `:scale:` that is not a non-negative percentage.
    EntityBarInvalidScale => "entity-bar.invalid-scale",
    /// A `:width:` that is not a length or a percentage.
    EntityBarInvalidWidth => "entity-bar.invalid-width",
    /// A `:scale:` with no `:width:` to apply to.
    EntityBarUnusableScale => "entity-bar.unusable-scale",
    /// A chart every one of whose cells counted zero, so there are no bars to
    /// draw. Only the renderer can raise it, for `entity-pie.empty-result`'s
    /// reason.
    EntityBarEmptyResult => "entity-bar.empty-result",

    // --- `.. entity-update::` / `.. needextend::` --------------------------
    //
    // One family for both spellings, as `entity-table.*` is one for its own
    // pair — the argument's own name rather than `needextend.*`, since this
    // build owns the construct (see `docs/decisions/019-entity-update.md`).
    /// An argument that is neither a legal entity id nor a filter this build
    /// can evaluate — including an empty one.
    EntityUpdateInvalidArgument => "entity-update.invalid-argument",
    /// An option naming `id`, `type`, `type_name`, `docname` or `title` —
    /// identity fields this directive refuses to mutate.
    EntityUpdateProtectedField => "entity-update.protected-field",
    /// An option naming a *declared section*, not an attribute or relation.
    /// Sections are documents, deliberately excluded from the index this
    /// directive's effects live in, so they cannot be mutated this way.
    EntityUpdateSectionNotSupported => "entity-update.section-not-supported",
    /// An option naming a field no entity type declares at all.
    EntityUpdateUnknownField => "entity-update.unknown-field",
    /// A field this directive matched an entity for, but that entity's own
    /// declared type does not have.
    EntityUpdateFieldNotApplicable => "entity-update.field-not-applicable",
    /// A value that does not fit its matched field's declared type.
    EntityUpdateInvalidValue => "entity-update.invalid-value",
    /// A `+`/`-` operation on a field that is not list-valued.
    EntityUpdateListOperationOnScalar => "entity-update.list-operation-on-scalar",
    /// A `:strict:` value that is not a recognised boolean spelling.
    EntityUpdateInvalidStrict => "entity-update.invalid-strict",
    /// A `.. entity-update::`/`.. needextend::` whose target matched no
    /// entity at all, with `:strict:` at its default. Reported for the reason
    /// `entity-table.empty-result` is: a selection matching nothing is far
    /// likelier to be a mistake than an intention.
    EntityUpdateEmptyResult => "entity-update.empty-result",
    /// A `Set`/`Clear` that overwrote a *different* value a different
    /// directive had already established for the same field of the same
    /// entity. Reported once per involved directive, each under its own span
    /// in its own file, so either author can independently suppress their
    /// own copy — see `docs/decisions/019-entity-update.md`.
    EntityUpdateConflictingUpdate => "entity-update.conflicting-update",

    // --- `.. needimport::` -------------------------------------------------
    //
    // The one family named after another tool's spelling rather than after a
    // name of this build's own, because here the spelling *is* the construct:
    // `.. needimport::` exists to read sphinx-needs' `needs.json` and nothing
    // else, and the richer import this project may grow later should be free
    // to take the `entity-import` name and its own family with it. See
    // `docs/decisions/016-needimport.md`.
    /// An argument naming an `http`/`https` URL. Refused by name rather than
    /// fetched: a sandboxed build action may only read files declared before
    /// it runs, so a download would either fail or make the build
    /// unreproducible.
    NeedImportRemoteSource => "needimport.remote-source",
    /// An argument that is not a path to a `.json` file at all. sphinx-needs
    /// resolves a bare name through `needs_import_keys` in `conf.py` — a
    /// config this build has no equivalent of — so the name is refused by
    /// name rather than opened as a file and reported as missing.
    NeedImportUnsupportedImportKey => "needimport.unsupported-import-key",
    /// A `needs.json` that could not be read. Fails the build, the way every
    /// unreadable parse-time file does.
    NeedImportFileUnreadable => "needimport.file-unreadable",
    /// A file that is not the JSON this directive reads.
    NeedImportMalformedJson => "needimport.malformed-json",
    /// No single version block could be chosen — a `:version:` naming one the
    /// file does not hold, a dangling `current_version`, or several versions
    /// with nothing naming one.
    NeedImportUnknownVersion => "needimport.unknown-version",
    /// A need whose `type` names no declared entity type. The need is skipped,
    /// since there is no vocabulary to read its fields against.
    NeedImportUnknownType => "needimport.unknown-type",
    /// A need carrying a field that is neither one of sphinx-needs' own
    /// bookkeeping keys nor an attribute or relation the type declares.
    NeedImportUnknownField => "needimport.unknown-field",
    /// A field whose JSON value has no spelling an option could have been
    /// written with — an object, a null, or a list holding either.
    NeedImportInvalidValue => "needimport.invalid-value",
    /// A need whose `id` is missing or is not a legal entity id. Skipped: an
    /// entity with no id cannot be indexed or referred to.
    NeedImportInvalidId => "needimport.invalid-id",
    /// An `:ids:` entry naming a need the chosen version does not hold.
    NeedImportUnknownId => "needimport.unknown-id",
    /// A `:filter:` this build's filter language could not parse. Listed
    /// separately from the field check for the reason
    /// `entity-table.invalid-filter` is.
    NeedImportInvalidFilter => "needimport.invalid-filter",
    /// A `:filter:` naming a field no entity type declares and that is none of
    /// the built-ins.
    NeedImportUnknownFilterField => "needimport.unknown-filter-field",
    /// A `:tags:` written for a type declaring no list attribute called
    /// `tags`. Nothing in this model privileges that name, so there is nowhere
    /// to put the values.
    NeedImportNoTagsAttribute => "needimport.no-tags-attribute",
    /// An import that contributed no entity at all, because `:ids:` or
    /// `:filter:` selected none. Reported for the reason
    /// `entity-table.empty-result` is: a selection matching nothing is far
    /// likelier to be a mistake than an intention.
    NeedImportEmptyResult => "needimport.empty-result",

    // --- `.. needservice::` ------------------------------------------------
    //
    // sphinx-needs' name alone, as `needimport.*` is: this build owns no
    // construct here, so the spelling is the construct.
    /// A `.. needservice::`, refused by name: it queries an external service
    /// while building, which a sandboxed action cannot do. The message points
    /// at a `needs.json` snapshot read by `.. needimport::` instead.
    NeedServiceUnsupported => "needservice.unsupported",

    // --- Diagram directives ------------------------------------------------
    //
    // One family for all six spellings — `.. plantuml::`/`.. uml::`,
    // `.. entity-diagram::`/`.. needuml::` and `.. entity-arch::`/`..
    // needarch::` — for the reason the `entity-table` family covers both of
    // its own: a code names the construct, and these six produce one node
    // whose failures are the same failures. `uml` rather than
    // `entity-diagram`, because the family has to name the plain PlantUML
    // spellings too, and those have no entity in them.
    /// The file a `.. uml::` names as its argument could not be read — in a Bazel
    /// build, usually one missing from the library's `parse_data` attribute.
    UmlFileUnreadable => "uml.file-unreadable",
    /// A `.. uml::` with both a file as its argument and directive content.
    UmlFileAndContent => "uml.file-and-content",
    /// An `:align:` that is not one of the three horizontal placements. The
    /// diagram renders unaligned rather than not at all.
    UmlInvalidAlign => "uml.invalid-align",
    /// A `:scale:` that is not a non-negative percentage, by the same rule
    /// `.. image::` reads one.
    UmlInvalidScale => "uml.invalid-scale",
    /// A `:width:` that is not a length or a percentage.
    UmlInvalidWidth => "uml.invalid-width",
    /// A `:scale:` with no `:width:` for it to apply to. Reported for the same
    /// reason `.. image::` reports one: this build never opens the picture
    /// while rendering, so there is no natural size to scale, and dropping an
    /// author's explicit instruction in silence is what diagnostics exist to
    /// prevent.
    UmlUnusableScale => "uml.unusable-scale",
    /// An `:extra:` that is not a comma-separated list of `name: value` pairs.
    /// The pairs that did parse are still bound.
    UmlInvalidExtra => "uml.invalid-extra",
    /// A template that is not valid Jinja, or whose evaluation failed. The
    /// diagram is left out rather than compiled from half-expanded text, which
    /// would fail in `PlantUML` with a message about a construct the author
    /// never wrote. A template that takes too much work or memory fails too. If
    /// it calls `filter()` in a loop, call it once before the loop, or read the
    /// links of an entity from `need(id)`.
    UmlTemplateError => "uml.template-error",
    /// A template asking for an entity no document declares. Reported while
    /// rendering, because only then is the whole project's entity graph known.
    UmlUnknownEntity => "uml.unknown-entity",
    /// A `filter()` this build's filter language cannot evaluate — the same
    /// language, and the same refusals, a listing directive's `:filter:` uses.
    UmlInvalidFilter => "uml.invalid-filter",
    /// An `.. entity-arch::` written outside any entity, where the `need` it
    /// exists to draw would be bound to nothing.
    UmlArchOutsideEntity => "uml.arch-outside-entity",
    /// A `uml()` import that reaches itself, directly or through a cycle.
    UmlRecursiveImport => "uml.recursive-import",
    /// A diagram whose expansion drew nothing — most often a `filter()` that
    /// matched no entity, or an empty file.
    ///
    /// Reported for the reason `entity-table.empty-result` is, and handled the
    /// same way: the page simply shows no picture. It has to be *reported*
    /// rather than compiled, because `PlantUML` refuses an empty diagram and
    /// would fail the whole build with a message about a generated file the
    /// author never wrote.
    UmlEmptyResult => "uml.empty-result",
    /// A diagram in a library that did not opt in with `diagrams = True`.
    ///
    /// Diagram compilation is opt-in per library so that a project drawing
    /// nothing pays nothing for it — Bazel cannot know which documents hold a
    /// diagram before reading them, so the build must be told. This is what
    /// keeps the opt-in honest: a forgotten attribute fails on the directive's
    /// own line rather than shipping a page with a broken picture.
    UmlDiagramsDisabled => "uml.diagrams-disabled",
    /// A `:config:` naming a `PlantUML` preamble the site config does not
    /// declare. Refused rather than ignored: a diagram silently missing the
    /// styling its author asked for looks finished and is wrong.
    UmlUnknownConfig => "uml.unknown-config",

    // --- Jinja-templated sources -------------------------------------------
    /// A document or template that is not valid Jinja. Reported rather than
    /// rendered: the parse then runs on the *unrendered* text, so the page is
    /// still built, but every `{% %}` in it stays visible as the tell.
    JinjaSyntax => "jinja.syntax",
    /// A template reading a name bound by neither a `{% set %}` nor the
    /// library's `jinja_context`. Jinja2 would substitute the empty string;
    /// a page silently missing a value it asked for looks finished and is
    /// wrong.
    JinjaUndefinedValue => "jinja.undefined-value",
    /// A template that failed to render for a reason that is neither a syntax
    /// error nor an undefined value, such as a loop that takes too much work or
    /// a page that becomes larger than 8 MB.
    JinjaRenderError => "jinja.render-error",
    /// An `{% include %}` naming a template the build did not declare. Carries
    /// the loader's own explanation, which names the `parse_data` attribute
    /// the file belongs in.
    JinjaTemplateNotFound => "jinja.template-not-found",
    /// A whitespace-control modifier (`{%-`, `-%}`), which this build refuses:
    /// tracking which line a rendered line came from means injecting markers
    /// that a trim would swallow, and in reStructuredText a silently changed
    /// indent changes what a block contains.
    JinjaWhitespaceControl => "jinja.whitespace-control",
    /// An `{% include %}` whose target is computed rather than written. Every
    /// file an action reads is declared before it runs, so a name that only
    /// exists mid-render could never be one of them.
    JinjaDynamicTemplateName => "jinja.dynamic-template-name",
    /// An `{% include %}` chain that reaches a template already being
    /// rendered. Reported with the whole chain, because the offending edit may
    /// be in any link of it.
    JinjaRecursiveInclude => "jinja.recursive-include",

    // --- `.. if-builder::` (sphinx-simplepdf) -------------------------------
    /// An argument that names no builder this build knows — including a
    /// multi-word one, since the directive takes the rest of its line.
    /// sphinx-simplepdf excludes the body silently, which makes a typo
    /// indistinguishable from a deliberate exclusion and deletes content with
    /// nothing to grep for.
    IfBuilderUnknownBuilder => "if-builder.unknown-builder",
    /// A block whose builder *matches* but which has no content, so the
    /// directive contributes nothing where it was written to contribute
    /// something. A non-matching block is silent — emptiness only means a
    /// mistake on the branch that was selected.
    IfBuilderEmptyBody => "if-builder.empty-body",

    // --- A Sphinx project's `conf.py`, read by the language server ---------
    /// A setting the language server reads from `conf.py` whose value is not
    /// a literal — computed, imported, or bound only inside an `if` — so the
    /// editor uses the setting's default. Of a list, a tuple, a set or a dict, the
    /// items or entries that can be read apply, and each of the others is reported;
    /// `myst_sub_delimiters`, `needs_statuses` and `needs_from_toml_table` are taken
    /// whole or not at all. The server reads `conf.py` without running it. Also
    /// Markdown files that are not read because `myst_parser` may be added to
    /// `extensions` that way.
    ConfUnreadSetting => "conf.unread-setting",
    /// A statement changing a setting after its literal value — `+=`,
    /// `.append(…)`, an assignment inside an `if` — which the editor does
    /// not run: the literal applies, and this change does not.
    ConfModifiedSetting => "conf.modified-setting",
    /// A setting whose literal value is not one the setting takes, or not
    /// one rinx supports: the wrong type, a role or a domain rinx does not
    /// know, a source suffix read by a parser rinx does not have. The editor
    /// uses the setting's default, or leaves the entry out. Also `extensions`
    /// without `myst_parser` in a project that has nothing but Markdown, and with
    /// `myst_nb`, whose notebooks and code cells rinx does not have.
    ConfInvalidValue => "conf.invalid-value",
    /// A `from … import *` in `conf.py`, which may set any setting without
    /// the editor seeing it.
    ConfWildcardImport => "conf.wildcard-import",
    /// Two files that are one document under two source suffixes
    /// (`intro.rst` and `intro.txt`); as in Sphinx, the first in name order
    /// is the document and the other is ignored.
    ConfDuplicateSource => "conf.duplicate-source",
    /// `conf.py` could not be read as text: the file cannot be opened, it
    /// declares an encoding other than UTF-8, ASCII, Latin-1 and
    /// Windows-1252, or it holds bytes its encoding does not have. The
    /// editor uses every setting's default, unless running `conf.py` is
    /// allowed and succeeds.
    ConfFileUnreadable => "conf.file-unreadable",
    /// Where the editor stopped reading `conf.py`, which Python could not
    /// run either: the settings after it keep their defaults.
    ConfSyntaxError => "conf.syntax-error",
    /// An `intersphinx_mapping` entry none of whose inventories could be
    /// read: a file that is missing or is no `objects.inv`, or a download
    /// that is none. References into it stay unresolved in the editor.
    ConfInventoryUnreadable => "conf.inventory-unreadable",
    /// A sphinx-needs configuration the editor could not turn into an entity
    /// schema: the `ubproject.toml` or `schemas.json` it names is missing or
    /// malformed, a setting has the wrong shape, or the types it declares
    /// contradict each other. Its need directives stay unknown.
    ConfNeedsInvalid => "conf.needs-invalid",
    /// A sphinx-needs construct the entity model has no equivalent for —
    /// a link computed by a function, a conditional `schemas.json` rule,
    /// variants, … — which the editor reads the project without.
    ConfNeedsUnconverted => "conf.needs-unconverted",
    /// `conf.py` could not be run, in a trusted workspace that allows
    /// running it: it raised an exception, did not finish in time, or did
    /// not print its settings. The editor reads it without running it, as
    /// it does when running is not allowed.
    ConfExecutionFailed => "conf.execution-failed",
    /// A setting `conf.py` computed, when run, to a value with no literal
    /// spelling — an object, a function — which the editor cannot take: the
    /// setting keeps its default. Of a list or a dict, the other items or
    /// entries apply, as at `conf.unread-setting`.
    ConfUnrepresentableValue => "conf.unrepresentable-value",
    /// The `rinx_parser.toml` beside `conf.py` could not be read, or holds
    /// what it does not take — an unknown key, a role it cannot ignore. The
    /// editor reads the project as if there were none.
    ConfParserConfigInvalid => "conf.parser-config-invalid",

    // --- Reading a Bazel project's manifest (the editor only) --------------
    /// The language server's manifest of a `rinx_site` — what its
    /// `lsp_manifest` output group writes — could not be read: it is
    /// missing, is no JSON of the manifest's shape, or was written by a
    /// version of the rules this editor does not know. The site's documents
    /// are read as the folder's instead.
    BazelManifestUnreadable => "bazel.manifest-unreadable",
    /// A file the manifest names — the site's `rinx.toml`, an entity schema,
    /// a library's `rst_prolog` or `rst_epilog` — could not be read; the
    /// setting it holds keeps its default.
    BazelFileUnreadable => "bazel.file-unreadable",
    /// A setting the manifest records that the build itself would refuse —
    /// an invalid entity schema or `rinx.toml`, a `default_role` no role
    /// answers to; the setting keeps its default.
    BazelInvalidSetting => "bazel.invalid-setting",

    // --- The suppression mechanism itself ----------------------------------
    /// A `.. noqa:` comment, or `% noqa:` in Markdown, naming an id that is not a
    /// diagnostic code. Never
    /// suppressible: a suppression that silences the report of its own typo
    /// would be unfixable.
    NoqaUnknownCode => "noqa.unknown-code",
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The error [`DiagnosticCode::from_str`] returns for an unrecognised id,
/// carrying the text that was written so a diagnostic can quote it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownDiagnosticCode(pub String);

impl fmt::Display for UnknownDiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown diagnostic code '{}'", self.0)
    }
}

impl std::error::Error for UnknownDiagnosticCode {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_every_code_round_trips_through_its_id() {
        // Given every declared code
        for code in DiagnosticCode::ALL {
            // When it is written out and read back
            let parsed = DiagnosticCode::from_str(code.as_str());

            // Then — the two directions are exact inverses.
            assert_eq!(parsed.as_ref(), Ok(code), "{code} did not round-trip");
        }
    }

    #[test]
    fn test_every_id_is_unique() {
        // Given
        let ids: HashSet<&str> = DiagnosticCode::ALL.iter().map(|c| c.as_str()).collect();

        // When / Then — a duplicated id would make `from_str` unable to pick
        // the right variant, silently suppressing the wrong diagnostic.
        assert_eq!(ids.len(), DiagnosticCode::ALL.len());
    }

    #[test]
    fn test_every_id_is_dotted_and_lowercase() {
        // Given / When / Then — the documented shape: `group.kebab-case-name`.
        for code in DiagnosticCode::ALL {
            let id = code.as_str();
            assert!(id.contains('.'), "{id} is not namespaced");
            assert_eq!(id, id.to_lowercase(), "{id} is not lowercase");
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || matches!(c, '.' | '-' | '0'..='9')),
                "{id} contains an unexpected character",
            );
        }
    }

    #[test]
    fn test_every_code_has_a_description() {
        // Given / When / Then — the documentation page lists each code with
        // its description, and an empty entry would explain nothing.
        let undocumented: Vec<_> = DiagnosticCode::ALL
            .iter()
            .filter(|code| code.description().trim().is_empty())
            .map(|code| code.as_str())
            .collect();
        assert_eq!(undocumented, Vec::<&str>::new());
    }

    #[test]
    fn test_description_is_the_variants_doc_comment() {
        // Given / When
        let description = DiagnosticCode::LinkBrokenRef.description();

        // Then
        assert_eq!(
            description,
            " A `:ref:` whose label is in no document's index.\n"
        );
    }

    #[test]
    fn test_display_matches_as_str() {
        // Given
        let code = DiagnosticCode::LinkBrokenRef;

        // When / Then
        assert_eq!(code.to_string(), code.as_str());
        assert_eq!(code.to_string(), "link.broken-ref");
    }

    #[test]
    fn test_from_str_rejects_an_unknown_id() {
        // Given a plausible typo of a real code
        let result = DiagnosticCode::from_str("link.brokenref");

        // When / Then — the written text comes back for quoting.
        assert_eq!(
            result,
            Err(UnknownDiagnosticCode("link.brokenref".to_string()))
        );
    }

    #[test]
    fn test_unknown_code_error_quotes_the_written_text() {
        // Given
        let error = UnknownDiagnosticCode("nope".to_string());

        // When / Then
        assert_eq!(error.to_string(), "unknown diagnostic code 'nope'");
    }

    #[test]
    fn test_code_serialization_roundtrip() {
        // Given
        let code = DiagnosticCode::TableGridWidthMismatch;

        // When
        let json = serde_json::to_string(&code).expect("Failed to serialize");
        let deserialized: DiagnosticCode =
            serde_json::from_str(&json).expect("Failed to deserialize");

        // Then — the wire form is the documented dotted id, the same string an
        // author writes in a `.. noqa:`, not the Rust variant name
        assert_eq!(json, "\"table.grid.width-mismatch\"");
        assert_eq!(code, deserialized);
    }
}
