//! A scanner over a template's raw text, answering the two questions the
//! renderer must settle *before* handing anything to `MiniJinja`.
//!
//! **Where may a line marker go?** [`Scan::line_starts_inside_tag`] says, for
//! every line, whether its first character lies inside a `{% %}`, `{{ }}` or
//! `{# #}` that began on an earlier line. A marker injected there would land
//! in the middle of an expression and turn a working template into a syntax
//! error, so those lines get none — they emit no text of their own anyway.
//!
//! **Which files does this template read?** [`Scan::includes`] lists every
//! `{% include %}`, `{% extends %}`, `{% import %}` and `{% from %}` target.
//! They are collected here, from the text, rather than resolved by a
//! `MiniJinja` loader callback, for two reasons: the loader seam this crate
//! borrows is a *borrowed* trait object and `Environment::set_loader` demands
//! `'static`, and a build that declares its inputs up front wants the list
//! anyway. It is also what makes a non-literal include name refusable by name.
//!
//! **Where does output text resume mid-line?** [`Scan::text_resumes`] lists,
//! for every line, the columns right after a tag closes with more of the line
//! still to come. A marker there tells the reader of the rendered text where
//! that text was written, so a `{{ }}` whose value is shorter or longer than
//! itself does not shift every column to its right.
//!
//! The scanner is not a Jinja parser and does not try to be. It tracks
//! delimiters, quoted strings and `{% raw %}`, which is everything the two
//! questions need.

use crate::error::{TemplateError, TemplateErrorKind};
use crate::limits::OpenBlocks;

/// One file a template names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IncludeRef {
    /// The name exactly as written between the quotes.
    pub(crate) name: String,
    /// The 1-based line the tag was written on.
    pub(crate) line: usize,
}

/// What [`scan`] learned about one template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scan {
    /// For each 0-based line, whether it begins inside an unclosed tag.
    pub(crate) line_starts_inside_tag: Vec<bool>,
    /// For each 0-based line, the 0-based character columns at which output
    /// text resumes after a tag closed on it, in order.
    ///
    /// A tag closing at the end of its line resumes nothing worth naming, and
    /// one closing inside a `{% set name %}…{% endset %}` capture is left out
    /// altogether: a marker there would become part of the captured value and
    /// change what a comparison against it answers.
    pub(crate) text_resumes: Vec<Vec<usize>>,
    /// Every template this one names, in the order written.
    pub(crate) includes: Vec<IncludeRef>,
}

/// Which delimiter the scanner is currently inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Text,
    Block,
    Variable,
    Comment,
}

impl State {
    /// Whether text at this point belongs to a tag rather than to the output.
    const fn inside_tag(self) -> bool {
        !matches!(self, Self::Text)
    }
}

/// The tag keywords that name another template.
const TEMPLATE_KEYWORDS: [&str; 4] = ["include", "extends", "import", "from"];

/// Scans `text`, or reports the first construct this renderer refuses.
pub(crate) fn scan(text: &str) -> Result<Scan, TemplateError> {
    let chars: Vec<char> = text.chars().collect();
    let mut cursor = Cursor {
        chars: &chars,
        index: 0,
        line: 1,
        state: State::Text,
        raw: false,
        tag: String::new(),
        brackets: Vec::new(),
        tag_line: 1,
        line_start: 0,
        captures: 0,
        blocks: OpenBlocks::default(),
        scan: Scan {
            line_starts_inside_tag: vec![false],
            text_resumes: vec![Vec::new()],
            includes: Vec::new(),
        },
    };
    cursor.run()?;
    let mut scan = cursor.scan;
    let lines = text.lines().count();
    scan.line_starts_inside_tag.truncate(lines);
    scan.text_resumes.truncate(lines);
    Ok(scan)
}

/// The templates `text` names in quotes, wherever a tag naming one is written:
/// also behind a tag that nothing closes, where [`scan`] sees none, and in a
/// comment. For a text that cannot be rendered.
#[must_use]
pub fn named_templates(text: &str) -> Vec<String> {
    let tags = text.split("{%").skip(1);
    tags.filter_map(|tag| {
        let tag = tag.trim_start_matches(['-', '+']).trim_start();
        let rest = TEMPLATE_KEYWORDS
            .iter()
            .find_map(|keyword| tag.strip_prefix(keyword))?;
        string_literal(rest.trim_start())
    })
    .collect()
}

/// The scanner's working state, split out so each step is a named method
/// rather than another arm of one long loop.
struct Cursor<'a> {
    chars: &'a [char],
    index: usize,
    line: usize,
    state: State,
    raw: bool,
    tag: String,
    /// The brackets that are open in the current tag.
    brackets: Vec<char>,
    tag_line: usize,
    /// The index of the current line's first character.
    line_start: usize,
    /// How many `{% set name %}` captures the cursor is inside.
    captures: usize,
    blocks: OpenBlocks,
    scan: Scan,
}

impl Cursor<'_> {
    /// Walks the whole template.
    fn run(&mut self) -> Result<(), TemplateError> {
        while let Some(&current) = self.chars.get(self.index) {
            if current == '\n' {
                self.index += 1;
                if self.state.inside_tag() {
                    self.tag.push(current);
                }
                self.start_line(self.state.inside_tag());
                continue;
            }
            match self.state {
                State::Text if self.raw => self.step_raw(),
                State::Text => self.step_text(current)?,
                State::Block | State::Variable | State::Comment => self.step_tag(current)?,
            }
        }
        // A tag that nothing closes is read all the same.
        self.check_nesting()
    }

    /// Refuses the current tag if its expression takes too much of the stack.
    fn check_nesting(&self) -> Result<(), TemplateError> {
        let is_read = matches!(self.state, State::Block | State::Variable);
        if is_read && self.blocks.have_no_room_for(&self.tag) {
            let message = "too much lies within each other here for rinx to read it";
            return Err(self.refuse(TemplateErrorKind::Syntax(message.to_string())));
        }
        Ok(())
    }

    /// Moves to the line beginning at the cursor, which the newline just
    /// passed has left `inside_tag` or not.
    fn start_line(&mut self, inside_tag: bool) {
        self.line += 1;
        self.line_start = self.index;
        self.scan.line_starts_inside_tag.push(inside_tag);
        self.scan.text_resumes.push(Vec::new());
    }

    /// One character of ordinary output text: the only thing that matters is a
    /// delimiter opening.
    fn step_text(&mut self, current: char) -> Result<(), TemplateError> {
        let Some(opened) = self.opening_at(current) else {
            self.index += 1;
            return Ok(());
        };
        if matches!(self.chars.get(self.index + 2), Some('-' | '+')) {
            return Err(self.refuse(TemplateErrorKind::WhitespaceControl));
        }
        self.state = opened;
        self.tag.clear();
        self.brackets.clear();
        self.tag_line = self.line;
        self.index += 2;
        Ok(())
    }

    /// One character inside `{% raw %}`, where everything but `{% endraw %}` is
    /// literal. No tag opens there, and a quote hides nothing.
    fn step_raw(&mut self) {
        let Some(length) = length_of_endraw(&self.chars[self.index..]) else {
            self.index += 1;
            return;
        };
        for _ in 0..length {
            self.index += 1;
            if self.chars[self.index - 1] == '\n' {
                self.start_line(true);
            }
        }
        self.raw = false;
        self.record_text_resume();
    }

    /// The state a delimiter starting at the cursor opens, if any.
    fn opening_at(&self, current: char) -> Option<State> {
        if current != '{' {
            return None;
        }
        match self.chars.get(self.index + 1) {
            Some('%') => Some(State::Block),
            Some('{') => Some(State::Variable),
            Some('#') => Some(State::Comment),
            _ => None,
        }
    }

    /// One character inside a tag: a quoted string, the closing delimiter, or
    /// content to remember.
    fn step_tag(&mut self, current: char) -> Result<(), TemplateError> {
        if matches!(current, '\'' | '"') && self.state != State::Comment {
            self.copy_string(current);
            return Ok(());
        }
        if let Some(length) = self.length_of_closing() {
            if matches!(self.chars.get(self.index.wrapping_sub(1)), Some('-')) {
                return Err(self.refuse(TemplateErrorKind::WhitespaceControl));
            }
            self.close_tag(length)?;
            return Ok(());
        }
        match current {
            '(' | '[' | '{' => self.brackets.push(current),
            ')' | ']' | '}' => {
                self.brackets.pop();
            }
            _ => {}
        }
        self.tag.push(current);
        self.index += 1;
        Ok(())
    }

    /// The length of the current tag's closing delimiter, if it starts at the
    /// cursor.
    ///
    /// A `}` that closes a mapping is none, as in `{{ {'a': {}} }}`. One that
    /// closes nothing is an error of the template and ends what is read of the
    /// tag, as in `{{ {'a': 1 }}`.
    fn length_of_closing(&self) -> Option<usize> {
        let rest = &self.chars[self.index..];
        let delimiter = match self.state {
            State::Block => ['%', '}'],
            State::Variable if self.brackets.last() == Some(&'{') => return None,
            State::Variable if self.brackets.is_empty() && !rest.starts_with(&['}', '}']) => {
                return rest.starts_with(&['}']).then_some(1);
            }
            State::Variable => ['}', '}'],
            State::Comment => ['#', '}'],
            State::Text => return None,
        };
        rest.starts_with(&delimiter).then_some(delimiter.len())
    }

    /// Consumes a quoted string whole, so a delimiter written inside one does
    /// not close the tag around it.
    fn copy_string(&mut self, quote: char) {
        self.tag.push(quote);
        self.index += 1;
        let mut is_escaped = false;
        while let Some(&current) = self.chars.get(self.index) {
            self.index += 1;
            self.tag.push(current);
            if current == '\n' {
                self.start_line(true);
            }
            if is_escaped {
                is_escaped = false;
            } else if current == '\\' {
                is_escaped = true;
            } else if current == quote {
                return;
            }
        }
    }

    /// Leaves the current tag, whose closing delimiter has `length` characters,
    /// acting on what it said.
    fn close_tag(&mut self, length: usize) -> Result<(), TemplateError> {
        self.check_nesting()?;
        self.index += length;
        let state = std::mem::replace(&mut self.state, State::Text);
        if state == State::Block {
            self.act_on_block_tag()?;
        }
        self.record_text_resume();
        Ok(())
    }

    /// Notes that output text resumes at the cursor, unless the line ends
    /// here or the text is being captured into a value.
    fn record_text_resume(&mut self) {
        let line_continues = self.chars.get(self.index).is_some_and(|&next| next != '\n');
        if !line_continues || self.captures > 0 {
            return;
        }
        let column = self.index - self.line_start;
        if let Some(resumes) = self.scan.text_resumes.last_mut() {
            resumes.push(column);
        }
    }

    /// Acts on a `{% %}` tag that just closed: `raw` blocks, value captures and
    /// the names of other templates.
    fn act_on_block_tag(&mut self) -> Result<(), TemplateError> {
        let tag = std::mem::take(&mut self.tag);
        let content = tag.trim();
        if content.trim_end_matches('+').trim_end() == "raw" {
            self.raw = true;
            return Ok(());
        }
        // No space is needed behind it, as in `{% call(a) b() %}`.
        let end = content.find(|it: char| !it.is_alphanumeric() && it != '_');
        let (keyword, rest) = content.split_at(end.unwrap_or(content.len()));
        let is_assignment = keyword == "set" && assigns(rest);
        if !is_assignment {
            self.blocks.pass(keyword);
        }
        if keyword == "set" && !is_assignment {
            self.captures += 1;
            return Ok(());
        }
        if keyword == "endset" {
            self.captures = self.captures.saturating_sub(1);
            return Ok(());
        }
        if !TEMPLATE_KEYWORDS.contains(&keyword) {
            return Ok(());
        }
        let rest = rest.trim();
        let name = string_literal(rest).ok_or_else(|| {
            let lines: Vec<_> = rest.lines().map(str::trim).collect();
            TemplateError::in_document(
                TemplateErrorKind::DynamicName(lines.join(" ")),
                Some(self.tag_line),
            )
        })?;
        self.scan.includes.push(IncludeRef {
            name,
            line: self.tag_line,
        });
        Ok(())
    }

    /// Builds the error for a construct refused on the tag's own line.
    fn refuse(&self, kind: TemplateErrorKind) -> TemplateError {
        TemplateError::in_document(kind, Some(self.line))
    }
}

/// The length of the `{% endraw %}` that `rest` begins with, in any of the ways
/// that it can be written.
fn length_of_endraw(rest: &[char]) -> Option<usize> {
    let skip_spaces = |rest: &mut &[char]| {
        while let [' ' | '\t' | '\n' | '\r' | '\x0c', behind @ ..] = *rest {
            *rest = behind;
        }
    };
    let skip_sign = |rest: &mut &[char]| {
        if let ['-' | '+', behind @ ..] = *rest {
            *rest = behind;
        }
    };
    let mut left = rest.strip_prefix(&['{', '%'])?;
    skip_sign(&mut left);
    skip_spaces(&mut left);
    left = left.strip_prefix(&['e', 'n', 'd', 'r', 'a', 'w'])?;
    skip_spaces(&mut left);
    skip_sign(&mut left);
    left = left.strip_prefix(&['%', '}'])?;
    Some(rest.len() - left.len())
}

/// Whether a `set` tag's text assigns with `=` outside a quoted string and
/// brackets, as `{% set x = 1 %}` does, rather than opening a `{% set x %}`
/// capture.
fn assigns(tag: &str) -> bool {
    let mut open_brackets = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    for current in tag.chars() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if current == '\\' => escaped = true,
            Some(open) if current == open => quote = None,
            None if matches!(current, '\'' | '"') => quote = Some(current),
            None if current == '=' && open_brackets == 0 => return true,
            None if matches!(current, '(' | '[' | '{') => open_brackets += 1,
            None if matches!(current, ')' | ']' | '}') => {
                open_brackets = open_brackets.saturating_sub(1);
            }
            Some(_) | None => {}
        }
    }
    false
}

/// The contents of `text`'s leading quoted string, if it starts with one.
fn string_literal(text: &str) -> Option<String> {
    let mut characters = text.chars();
    let quote = characters.next().filter(|c| matches!(c, '\'' | '"'))?;
    let mut value = String::new();
    for current in characters {
        if current == quote {
            return Some(value);
        }
        value.push(current);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_named_templates_finds_those_a_failing_scan_does_not_reach() {
        // Given
        let text = "{{ rel\n{% include \"a.rst\" %}\n{%- from 'b.rst' import x %}\n\
                    {% include name %}\n{% if \"c.rst\" %}{% include \"d";

        // When / Then
        assert_eq!(named_templates(text), ["a.rst", "b.rst"]);
        assert_eq!(scan(text).map(|scan| scan.includes), Ok(Vec::new()));
    }

    #[test]
    fn test_plain_text_starts_no_line_inside_a_tag() {
        // Given
        let text = "one\ntwo\nthree";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(scan.line_starts_inside_tag, vec![false, false, false]);
        assert!(scan.includes.is_empty());
    }

    #[test]
    fn test_a_tag_spanning_lines_marks_the_lines_it_covers() {
        // Given
        let text = "{% if a\n   or b %}\nyes\n{% endif %}";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(
            scan.line_starts_inside_tag,
            vec![false, true, false, false],
            "only the continuation line lies inside the tag"
        );
    }

    #[test]
    fn test_a_trailing_newline_adds_no_line() {
        // Given
        let text = "one\n";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(scan.line_starts_inside_tag, vec![false]);
    }

    #[test]
    fn test_an_expression_that_is_too_deep_is_refused_on_its_line() {
        // Given
        let deep = "+ 1".repeat(1_000);

        for (text, expected) in [
            (format!("a\n{{{{ 1{deep} }}}}"), Some(2)),
            (format!("a\n{{% if 1{deep} %}}"), Some(2)),
            (format!("{{{{ 1{deep}"), Some(1)),
            (format!("{{# 1{deep} #}}"), None),
            (format!("{{% raw %}}{{{{ 1{deep} }}}}{{% endraw %}}"), None),
            ("{% set a = 1 %}".repeat(200), None),
            ("{% set a %}".repeat(200), Some(1)),
            ("{% set a|replace(b=1) %}".repeat(200), Some(1)),
            ("{% if-1 %}".repeat(200), Some(1)),
            (format!("{{{{ {{'a': {{}}}}{deep} }}}}"), Some(1)),
            (format!("{{{{ {{'a': (1 }}}} {deep}"), None),
            (format!("{{{{ {{'a': 1 }}}} {deep}"), None),
            (format!("{{% if (1 %}} {deep}"), None),
            (
                format!("{{% raw %}}{{% ' %}}{{% endraw %}}{{{{ 1{deep} }}}}"),
                Some(1),
            ),
            (
                format!("{{% raw %}}{{% {{%- endraw -%}}{{{{ 1{deep} }}}}"),
                Some(1),
            ),
            (
                format!("{{% raw+%}}{{{{ ' {{% endraw %}}{{{{ 1{deep} }}}}"),
                Some(1),
            ),
        ] {
            // When
            let refused = scan(&text).err();

            // Then
            assert_eq!(refused.and_then(|error| error.line), expected);
        }
    }

    #[test]
    fn test_every_template_keyword_is_collected_with_its_line() {
        // Given
        let text = "{% include \"a.rst\" %}\n{% extends \"b.rst\" %}\n\
                    {% import \"c.rst\" as c %}\n{% from \"d.rst\" import e %}";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(
            scan.includes,
            vec![
                IncludeRef {
                    name: "a.rst".to_string(),
                    line: 1
                },
                IncludeRef {
                    name: "b.rst".to_string(),
                    line: 2
                },
                IncludeRef {
                    name: "c.rst".to_string(),
                    line: 3
                },
                IncludeRef {
                    name: "d.rst".to_string(),
                    line: 4
                },
            ]
        );
    }

    #[test]
    fn test_a_name_is_found_whatever_stands_before_it() {
        for text in [
            "{% include\n\"f.txt\" %}",
            "{%\ninclude\r\n'f.txt'\n%}",
            "{%include\t'f.txt'%}",
            "{% include'f.txt' %}",
        ] {
            // Given / When
            let scan = scan(text).expect("scans");

            // Then
            let expected = IncludeRef {
                name: "f.txt".to_string(),
                line: 1,
            };
            assert_eq!(scan.includes, [expected], "{text}");
        }
    }

    #[test]
    fn test_a_string_keeps_its_line_breaks() {
        // Given
        let text = "{{ 'a\\\nb\nc' }}\n{% include 'd\ne' %}";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(
            scan.line_starts_inside_tag,
            [false, true, true, false, true]
        );
        assert_eq!(scan.includes[0].name, "d\ne");
    }

    #[test]
    fn test_braces_of_a_mapping_do_not_close_the_tag() {
        // Given
        let text = "{{ {'a': {'b': 1}}\n}}\n{{ x }}";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(scan.line_starts_inside_tag, [false, true, false]);
    }

    #[test]
    fn test_a_delimiter_inside_a_string_does_not_close_the_tag() {
        // Given
        let text = "{% set x = \"%} {{\" %}\nafter";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(scan.line_starts_inside_tag, vec![false, false]);
    }

    #[test]
    fn test_a_comment_hides_an_include_from_collection() {
        // Given
        let text = "{# {% include \"a.rst\" %} #}";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert!(scan.includes.is_empty());
    }

    #[test]
    fn test_a_raw_block_hides_an_include_and_keeps_its_lines_markable() {
        // Given
        let text = "{% raw %}\n{% include \"a.rst\" %}\n{{ x }}\n{% endraw %}\nafter";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert!(scan.includes.is_empty());
        assert_eq!(
            scan.line_starts_inside_tag,
            vec![false, false, false, false, false]
        );
    }

    #[test]
    fn test_an_opening_whitespace_modifier_is_refused() {
        // Given
        let text = "a\nb\n{%- set x = 1 %}";

        // When
        let error = scan(text).expect_err("refused");

        // Then
        assert_eq!(error.kind, TemplateErrorKind::WhitespaceControl);
        assert_eq!(error.line, Some(3));
    }

    #[test]
    fn test_a_closing_whitespace_modifier_is_refused() {
        // Given
        let text = "{{ value -}}";

        // When
        let error = scan(text).expect_err("refused");

        // Then
        assert_eq!(error.kind, TemplateErrorKind::WhitespaceControl);
    }

    #[test]
    fn test_a_whitespace_modifier_inside_a_raw_block_is_left_alone() {
        // Given
        let text = "{% raw %}\n{%- set x = 1 %}\n{% endraw %}";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert!(scan.includes.is_empty());
    }

    #[test]
    fn test_an_include_of_an_expression_is_refused_with_the_expression() {
        // Given
        let text = "{% include page\r\n  ~ \".rst\" %}";

        // When
        let error = scan(text).expect_err("refused");

        // Then
        assert_eq!(
            error.kind,
            TemplateErrorKind::DynamicName("page ~ \".rst\"".to_string())
        );
        assert_eq!(error.line, Some(1));
    }

    #[test]
    fn test_string_literal_reads_either_quote_and_refuses_the_rest() {
        // Given / When / Then
        assert_eq!(string_literal("\"a.rst\" x"), Some("a.rst".to_string()));
        assert_eq!(string_literal("'a.rst'"), Some("a.rst".to_string()));
        assert_eq!(string_literal("page"), None);
        assert_eq!(string_literal("\"unterminated"), None);
        assert_eq!(string_literal(""), None);
    }

    #[test]
    fn test_text_resuming_mid_line_after_any_tag_is_recorded_by_column() {
        // Given
        let text = "{{ a }} b {# c #}d\nplain\n{% if x %}e{% endif %}";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(
            scan.text_resumes,
            vec![vec![7, 17], vec![], vec![10]],
            "the last tag on line 3 closes at its end and is not recorded"
        );
    }

    #[test]
    fn test_a_tag_closing_at_the_end_of_its_line_resumes_nothing() {
        // Given
        let text = "intro {{ a }}\n{% include \"h.rst\" %}\n";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(scan.text_resumes, vec![Vec::<usize>::new(), vec![]]);
    }

    #[test]
    fn test_a_tag_spanning_lines_records_its_resume_on_the_line_it_closes() {
        // Given
        let text = "{{ a ~\n \"b\n\" }}after";

        // When
        let scan = scan(text).expect("scans");

        // Then
        assert_eq!(scan.text_resumes, vec![vec![], vec![], vec![4]]);
    }

    #[test]
    fn test_text_inside_a_set_capture_records_no_resume() {
        // Given
        let text = "{% set x %}{{ a }}b{% endset %}c {% set y = 1 %}d";

        // When
        let scan = scan(text).expect("scans");

        // Then only the text after the capture ends is recorded
        assert_eq!(scan.text_resumes, vec![vec![31, 48]]);
    }

    #[test]
    fn test_endraw_is_found_in_each_way_to_write_it() {
        for (text, expected) in [
            ("{% endraw %} a", Some(12)),
            ("{%endraw%}", Some(10)),
            ("{%-\r\n\tendraw\x0c+%}", Some(16)),
            ("{%- endraw -%}", Some(14)),
            ("{% - endraw %}", None),
            ("{% endraw x %}", None),
            ("{% raw %}", None),
            ("{# endraw #}", None),
            ("{% endraw", None),
        ] {
            // Given
            let characters: Vec<_> = text.chars().collect();

            // When / Then
            assert_eq!(length_of_endraw(&characters), expected, "{text}");
        }
    }

    #[test]
    fn test_assigns_finds_an_equals_sign_outside_quotes_only() {
        // Given / When / Then
        assert!(assigns(" set x = 1 "));
        assert!(assigns(" set x = \"a\" "));
        assert!(!assigns(" set x "));
        assert!(!assigns(" set x | replace(\"a\", \"=\") "));
        assert!(!assigns(" set x | replace(a=1) "));
        assert!(assigns(" set (x, y) = (1, 2) "));
        assert!(!assigns(" set x | replace('\\'=', '') "));
    }

    #[test]
    fn test_inside_tag_is_true_for_every_delimiter_state() {
        // Given / When / Then
        assert!(!State::Text.inside_tag());
        assert!(State::Block.inside_tag());
        assert!(State::Variable.inside_tag());
        assert!(State::Comment.inside_tag());
    }
}
