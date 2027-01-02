//! A page and the files it includes, in both formats: it must never panic,
//! whatever is reported or recorded must be at a line of the file it names, and
//! the document must read back from its `.ast`.
//!
//! The input is one text, cut at each [`SEPARATOR`]: the page, read once as
//! Markdown and once as reStructuredText, and then [`NAMES`]. Half of the inputs
//! are read with every extension of Markdown.

#![no_main]

mod read_back;

use std::sync::LazyLock;

use libfuzzer_sys::fuzz_target;
use read_back::read_back;
use rinx_ast::{Document, Domain, Node, Span, WrittenIn, resolve_from_document};
use rinx_markdown::normalize;
use rinx_parser::{LoadedFile, ParseCtx, ParseFileLoader, ParserConfig, load_parser_config, parse};

/// A configuration with every extension rinx has.
static EXTENDED: LazyLock<ParserConfig> = LazyLock::new(|| {
    let extensions = "[myst]\nlinks_external_new_tab = true\nfence_as_directive = [\"tip\", \"figure\", \"c:function\"]\nenable_checkboxes = true\nstrikethrough_single_tilde = true\n\
                      dmath_double_inline = true\n\
                      title_to_header = true\n\
                      enable_extensions = [\"alert\", \"amsmath\", \"attrs_block\", \"attrs_inline\", \"colon_fence\", \"deflist\", \
                      \"dollarmath\", \"gfm_autolink\", \"html_admonition\", \"html_image\", \"linkify\", \
                      \"replacements\", \"smartquotes\", \"strikethrough\", \"substitution\", \
                      \"tasklist\"]\n\
                      [myst.url_schemes]\nhttps = {}\nab = \"{{path}}\"\n\
                      cd = { url = \"{{fragment}}:{{ query }}{{x\", title = \"{{uri}}\", classes = [\"w\"] }\n\
                      [myst.substitutions]\na = \"b *c* {{ e }}\"\ne = \"{{ a }} [d]\"\n\
                      n = \"```{note} {{ a }}\\n- {{ m[0] }}\\n```\"\nm = [1, 2020-01-02]\n";
    load_parser_config(extensions).expect("a valid configuration")
});

/// A character no document needs, so that every cut is one the fuzzer made.
const SEPARATOR: char = '\x1c';

/// The files beside the page, of which two are in a folder.
const NAMES: [&str; 4] = ["a.md", "b.rst", "d/c.md", "d/e.rst"];

/// The files of one input: the page at `path`, and [`NAMES`].
struct Files<'t> {
    path: &'static str,
    texts: Vec<&'t str>,
}

impl<'t> Files<'t> {
    /// The text of the file called `name`, empty for one the input is too short
    /// for.
    fn text(&self, name: &str) -> Option<&'t str> {
        let at = if name == self.path {
            0
        } else {
            1 + NAMES.iter().position(|known| *known == name)?
        };
        Some(self.texts.get(at).copied().unwrap_or(""))
    }

    /// Checks that `span` lies in the file it names of `document`.
    fn check(&self, document: &Document, span: Span) {
        let file = span
            .file
            .map_or(self.path, |id| document.source_files[id.index()].as_str());
        let text = self.text(file).expect("a file that was read");
        // The grammar takes a lone carriage return for a line's end, too.
        let lines = u32::try_from(normalize(text).matches('\n').count() + 1).expect("a short text");
        assert!(
            1 <= span.start.line && span.start.line <= lines,
            "{span:?} in {file} of {lines} lines"
        );
        assert!(span.start <= span.end, "{span:?} in {file}");
    }
}

impl ParseFileLoader for Files<'_> {
    fn load(&self, path: &str, relative_to: Option<&str>) -> Result<LoadedFile, String> {
        let id =
            resolve_from_document(path, WrittenIn::new(relative_to.unwrap_or(self.path), None))
                .map_err(|above| above.to_string())?;
        let id = id.to_string_lossy().into_owned();
        let text = self.text(&id).ok_or_else(|| format!("no file '{id}'"))?;
        Ok(LoadedFile {
            id,
            text: text.to_string(),
        })
    }

    fn document_id(&self) -> Option<String> {
        Some(self.path.to_string())
    }
}

fuzz_target!(|input: &str| {
    for path in ["fuzz.md", "fuzz.rst"] {
        let files = Files {
            path,
            texts: input.split(SEPARATOR).collect(),
        };
        let page = files.text(path).expect("the page");
        let ctx = ParseCtx::new(Domain::Py, &files);
        let ctx = match input.len() % 2 {
            0 => ctx,
            _ => ctx.with_parser_config(&EXTENDED),
        };
        let parsed = parse(path, page, &ctx);
        let document = &parsed.document;
        let reported = document.diagnostics.iter().filter_map(|found| found.span);
        let blocks = parsed.source_map.syntax.blocks.iter();
        for span in reported.chain(blocks.map(|block| block.lines)) {
            files.check(document, span);
        }
        // What follows an embedded text goes back to a section, never into one.
        let mut open = 0;
        for node in &document.nodes {
            match node {
                Node::Heading { level, .. } => open = *level,
                Node::SectionEnd { level, .. } => {
                    assert!(*level < open, "{level} is not above {open}");
                    open = *level;
                }
                _ => {}
            }
        }
        let ast = serde_json::to_string(document).expect("the document serializes");
        let read_back = read_back(&ast);
        assert_eq!(&read_back, document);
    }
});
