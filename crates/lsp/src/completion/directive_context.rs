//! Which directive name, option name or option value the cursor is
//! completing, read from the lines around it.
//!
//! As for a role, the parse is no help: a directive being typed is not one
//! yet. The lines are read the way the reader splits a block instead
//! (`rinx_parser`'s `directives/rst_block/reader.rs`): a marker is `.. name::` at the
//! start of a line, and its option block is the lines indented below it,
//! up to the first blank line. A line there opening with a field marker,
//! `:name:`, is an option, and the text after it the option's value.

use std::ops::Range;

use rinx_parser::indent_columns;

/// What the cursor is completing in a directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectiveContext {
    /// A directive's name, after a line's `..`.
    Name(NameContext),
    /// A directive's name in Markdown, after the `{` behind a fence.
    Fence(FenceNameContext),
    /// A directive's argument that names a file.
    Argument(ArgumentContext),
    /// An option's name, after the `:` opening an option line.
    Option(OptionContext),
    /// An option's value, after its `:name:`.
    Value(ValueContext),
}

/// A directive name being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameContext {
    /// The name typed so far, up to the cursor.
    pub typed: String,
    /// The characters a completion replaces, as 0-based character indices on
    /// the line: the whole name written, up to the `::`.
    pub replace: Range<usize>,
    /// Whether the name still needs the space separating it from the `..`:
    /// the cursor is right after the dots.
    pub needs_space: bool,
    /// Whether the `::` is already written after the name.
    pub closed: bool,
}

/// A directive name being typed behind a fence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FenceNameContext {
    /// The name typed so far, after its `{` and up to the cursor.
    pub typed: String,
    /// The characters a completion replaces, as 0-based character indices on
    /// the line: the whole name written, and the `}` behind it if a completion
    /// writes what is to follow it.
    pub replace: Range<usize>,
    /// How much of the directive is written already.
    pub rest: FenceRest,
    /// The characters that open the fence, and close it.
    pub fence: String,
    /// What the lines below start with to stand in the same quotes and lists:
    /// `>` and blanks, but for the indentation of the opening line, which an
    /// editor adds.
    pub margin: String,
}

/// What stands behind a directive name being typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FenceRest {
    /// Nothing, or the `}` that the editor put there: the directive is to come.
    Nothing,
    /// An argument or a content, but no `}`.
    Argument,
    /// The `}`, and an argument or a content.
    Closed,
}

/// The name of a file being typed as a directive's argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgumentContext {
    /// What is typed of it, up to the cursor.
    pub typed: String,
    /// The characters a completion replaces: the whole argument.
    pub replace: Range<usize>,
}

/// The directives whose argument is the path of a file of the project.
const FILE_ARGUMENTS: [&str; 6] = [
    "figure",
    "image",
    "include",
    "literalinclude",
    "plantuml",
    "uml",
];

/// The argument that starts at the first character behind `name_end` that is
/// no blank, when it names a file for the directive `name` and the cursor is in
/// it. One that holds a blank before the cursor names none.
pub(super) fn file_argument(
    name: &str,
    chars: &[char],
    name_end: usize,
    cursor: usize,
) -> Option<ArgumentContext> {
    let blanks = chars.get(name_end..)?.iter().take_while(|&&c| is_blank(c));
    let start = (name_end + blanks.count()).min(cursor);
    let names_file = FILE_ARGUMENTS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name));
    if !names_file || start <= name_end {
        return None;
    }
    let typed: String = chars[start..cursor].iter().collect();
    let written = chars[start..].iter().rposition(|c| !c.is_whitespace());
    let end = written.map_or(start, |last| start + last + 1).max(cursor);
    (!typed.contains(char::is_whitespace)).then_some(ArgumentContext {
        typed,
        replace: start..end,
    })
}

/// An option name being typed in a directive's option block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionContext {
    /// The directive whose option block the line is in.
    pub directive: WrittenDirective,
    /// The `+` or `-` written before the name, which `.. entity-update::`
    /// reads as appending to or removing from a list.
    pub mode: Option<char>,
    /// The name typed so far, up to the cursor.
    pub typed: String,
    /// The characters a completion replaces: the whole name written, up to
    /// its closing `:`.
    pub replace: Range<usize>,
    /// Whether the closing `:` is already written.
    pub closed: bool,
    /// The names of the block's other option lines, mode signs stripped.
    pub written: Vec<String>,
}

/// An option value being typed in a directive's option block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueContext {
    /// The directive whose option block the line is in.
    pub directive: WrittenDirective,
    /// The option's name, its mode sign stripped.
    pub option: String,
    /// The value written, from its start to the end of the line, trimmed.
    pub value: String,
    /// Where the value starts on the line, as a character index.
    pub value_start: usize,
    /// The cursor's offset within `value`.
    pub cursor: usize,
    /// The value of the block's `:id:` line, when another line of it is
    /// one: the entity the block declares, which none of its relations
    /// should name.
    pub id: Option<String>,
}

/// A directive marker, as written above the line being completed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenDirective {
    /// The name before the `::`, a substitution definition's `|name|` left
    /// out.
    pub name: String,
    /// What follows the `::` on the marker line, trimmed.
    pub argument: String,
    /// Whether it is a substitution definition's inner directive, whose
    /// options may differ from the directive's own (an image's `:align:`).
    pub in_substitution: bool,
}

/// What the cursor at character index `cursor` on line `line` of `lines`
/// completes in a directive, or `None` when it is in none.
#[must_use]
pub fn directive_at(lines: &[&str], line: usize, cursor: usize) -> Option<DirectiveContext> {
    let chars: Vec<char> = lines.get(line)?.chars().collect();
    let cursor = cursor.min(chars.len());
    if let Some(name) = name_at(&chars, cursor) {
        return Some(DirectiveContext::Name(name));
    }
    if let Some(argument) = argument_at(&chars, cursor) {
        return Some(DirectiveContext::Argument(argument));
    }
    let field = field_at(&chars, cursor)?;
    let OptionBlock {
        directive,
        written,
        id,
    } = enclosing_directive(lines, line)?;
    Some(option_line_context(field, directive, &written, id))
}

/// Whether `c` may be part of a directive's name: docutils' simple
/// reference name characters, `:` for a domain-qualified one among them.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || "-_.:+".contains(c)
}

/// Whether `c` separates a marker from what follows it: a space, or a tab,
/// which the parser reads as spaces.
fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Whether `c` may be part of an option's name.
fn is_option_char(c: char) -> bool {
    c.is_alphanumeric() || "-_.".contains(c)
}

/// The directive name the cursor is typing on `chars`, or `None` when the
/// line is no marker being written — a target's `.. _`, a substitution's
/// `.. |`, a citation's `.. [`, or anything after the `::`.
fn name_at(chars: &[char], cursor: usize) -> Option<NameContext> {
    let indent = chars.iter().take_while(|c| c.is_whitespace()).count();
    let rest = &chars[indent..];
    if rest.len() < 2 || rest[0] != '.' || rest[1] != '.' {
        return None;
    }
    let dots_end = indent + 2;
    if cursor == dots_end {
        // Right after the dots: the name, and its space, are still to come.
        let after = &chars[dots_end..];
        return after
            .iter()
            .all(|c| c.is_whitespace())
            .then(|| NameContext {
                typed: String::new(),
                replace: cursor..cursor,
                needs_space: true,
                closed: false,
            });
    }
    if !chars.get(dots_end).is_some_and(|&c| is_blank(c)) || cursor <= dots_end {
        return None;
    }
    let start = dots_end + 1;
    let typed: String = chars[start..cursor].iter().collect();
    if !chars[start..cursor].iter().all(|&c| is_name_char(c))
        || typed.starts_with('_')
        || typed.contains("::")
    {
        return None;
    }
    let mut end = cursor;
    while end < chars.len() && is_name_char(chars[end]) && !closes_at(chars, end) {
        end += 1;
    }
    Some(NameContext {
        closed: closes_at(chars, end),
        replace: start..end,
        typed,
        needs_space: false,
    })
}

/// The argument naming a file that the cursor is typing behind the marker on
/// `chars`.
fn argument_at(chars: &[char], cursor: usize) -> Option<ArgumentContext> {
    let line: String = chars.iter().collect();
    let written = marker(&line).filter(|marker| !marker.in_substitution)?;
    let colons = chars.windows(2).position(|pair| pair == [':', ':'])?;
    file_argument(&written.name, chars, colons + "::".len(), cursor)
}

/// Whether the `::` ending a directive's name starts at `at`.
fn closes_at(chars: &[char], at: usize) -> bool {
    chars.get(at) == Some(&':') && chars.get(at + 1) == Some(&':')
}

/// What the cursor is typing on an option line.
pub(super) enum Field {
    /// The option's name.
    Name {
        mode: Option<char>,
        typed: String,
        replace: Range<usize>,
        closed: bool,
    },
    /// The option's value.
    Value {
        option: String,
        value: String,
        value_start: usize,
        cursor: usize,
    },
}

/// What the cursor is typing on `chars` if it is an indented option line,
/// or `None` when it is no option line or the cursor is in its indentation.
fn field_at(chars: &[char], cursor: usize) -> Option<Field> {
    let indent = chars.iter().take_while(|c| c.is_whitespace()).count();
    if indent == 0 || chars.get(indent) != Some(&':') {
        return None;
    }
    field_from(chars, indent + 1, cursor)
}

/// What the cursor is typing on `chars`, an option line whose name starts at
/// `start`, sign included: what follows the `:` that opens it, or the line itself
/// in a block of YAML.
pub(super) fn field_from(chars: &[char], start: usize, cursor: usize) -> Option<Field> {
    let mut name_start = start;
    let mode = chars
        .get(name_start)
        .copied()
        .filter(|&c| c == '+' || c == '-');
    if mode.is_some() {
        name_start += 1;
    }
    let mut name_end = name_start;
    while name_end < chars.len() && is_option_char(chars[name_end]) {
        name_end += 1;
    }
    let closed = chars.get(name_end) == Some(&':');
    if cursor <= name_end {
        if cursor < name_start {
            return None;
        }
        return Some(Field::Name {
            mode,
            typed: chars[name_start..cursor].iter().collect(),
            replace: name_start..name_end,
            closed,
        });
    }
    if !closed || name_end == name_start {
        return None;
    }
    // A value is separated from its field marker by whitespace.
    let after_marker = name_end + 1;
    if cursor <= after_marker || !chars[after_marker].is_whitespace() || cursor < start {
        return None;
    }
    let value_start = (after_marker..chars.len())
        .find(|&at| !chars[at].is_whitespace())
        .unwrap_or(chars.len())
        .min(cursor);
    let value: String = chars[value_start..].iter().collect();
    Some(Field::Value {
        option: chars[start..name_end].iter().collect(),
        value: value.trim_end().to_string(),
        value_start,
        cursor: cursor - value_start,
    })
}

/// The option block a line is in, as [`enclosing_directive`] reads it.
struct OptionBlock {
    /// The directive whose block it is.
    directive: WrittenDirective,
    /// The names of the block's other option lines.
    written: Vec<String>,
    /// The value of the block's other `:id:` line, if it has one.
    id: Option<String>,
}

/// The option block holding line `line` of `lines` — or `None` when the line
/// is in none: a blank line, or a line indented no deeper than the marker,
/// comes between it and any marker above.
fn enclosing_directive(lines: &[&str], line: usize) -> Option<OptionBlock> {
    let marker_line = marker_above(lines, line)?;
    let indent = indent_columns(lines[line]);
    let below = lines[line + 1..]
        .iter()
        .take_while(|below| !below.trim().is_empty() && indent_columns(below) >= indent);
    let others: Vec<&str> = lines[marker_line + 1..line]
        .iter()
        .chain(below)
        .copied()
        .collect();
    let id = others.iter().find_map(|text| {
        let name = option_name(text, indent).filter(|name| name.eq_ignore_ascii_case("id"))?;
        let value = text.trim_start().get(name.len() + "::".len()..)?;
        Some(value.trim().to_string())
    });
    Some(OptionBlock {
        directive: marker(lines[marker_line])?,
        written: others
            .iter()
            .filter_map(|text| option_name(text, indent))
            .collect(),
        id,
    })
}

/// The line of the marker whose option block holds line `line` of `lines`,
/// by the rule of [`enclosing_directive`].
fn marker_above(lines: &[&str], line: usize) -> Option<usize> {
    let indent = indent_columns(lines[line]);
    for above in (0..line).rev() {
        let text = lines[above];
        if text.trim().is_empty() {
            return None;
        }
        if indent_columns(text) < indent {
            return marker(text).map(|_| above);
        }
    }
    None
}

/// Whether the cursor at character index `cursor` on line `line` of `lines`
/// is on the field marker of a line in a directive's option block — its
/// closing colon included, where [`directive_at`] completes nothing, since a
/// value starts only after the space. No role starts there: `:align:` is an
/// option, never a role named `align:`.
#[must_use]
pub fn on_option_marker(lines: &[&str], line: usize, cursor: usize) -> bool {
    let Some(text) = lines.get(line) else {
        return false;
    };
    let chars: Vec<char> = text.chars().collect();
    let indent = chars.iter().take_while(|c| c.is_whitespace()).count();
    if indent == 0 || chars.get(indent) != Some(&':') || cursor <= indent {
        return false;
    }
    let name_start = indent + 1 + usize::from(matches!(chars.get(indent + 1), Some('+' | '-')));
    let name_end = name_start
        + chars[name_start.min(chars.len())..]
            .iter()
            .take_while(|&&c| is_option_char(c))
            .count();
    let marker_end = name_end + usize::from(chars.get(name_end) == Some(&':'));
    cursor <= marker_end && marker_above(lines, line).is_some()
}

/// The line of the directive marker whose identity line `line` of `lines`
/// states: the marker itself, or the `:id:` line of its option block — or
/// `None` for any other line.
#[must_use]
pub fn identity_marker_line(lines: &[&str], line: usize) -> Option<usize> {
    let text = lines.get(line)?;
    if marker(text).is_some() {
        return Some(line);
    }
    option_name(text, indent_columns(text))
        .is_some_and(|name| name.eq_ignore_ascii_case("id"))
        .then(|| marker_above(lines, line))
        .flatten()
}

/// `field` as a line of the option block of `directive`, which holds the options
/// `written` besides and states the id `id`.
pub(super) fn option_line_context(
    field: Field,
    directive: WrittenDirective,
    written: &[String],
    id: Option<String>,
) -> DirectiveContext {
    let without_mode = |name: &str| name.trim_start_matches(['+', '-']).to_string();
    match field {
        Field::Name {
            mode,
            typed,
            replace,
            closed,
        } => DirectiveContext::Option(OptionContext {
            directive,
            mode,
            typed,
            replace,
            closed,
            written: written.iter().map(|name| without_mode(name)).collect(),
        }),
        Field::Value {
            option,
            value,
            value_start,
            cursor,
        } => DirectiveContext::Value(ValueContext {
            directive,
            option: without_mode(&option),
            value,
            value_start,
            cursor,
            id,
        }),
    }
}

/// The item of `context`'s value the cursor is in, as the characters it
/// covers on the line, and the value's other items: the comma-separated
/// item of a `list`, or else the whole value, beside which there is none.
#[must_use]
pub fn value_item_at(context: &ValueContext, list: bool) -> (Range<usize>, Vec<&str>) {
    if list {
        return list_item_at(context);
    }
    let end = context.value_start + context.value.chars().count();
    (context.value_start..end, Vec::new())
}

/// The comma-separated item of `context`'s value the cursor is in, as the
/// characters it covers on the line, and the list's other items.
#[must_use]
fn list_item_at(context: &ValueContext) -> (Range<usize>, Vec<&str>) {
    let chars: Vec<char> = context.value.chars().collect();
    let cursor = context.cursor.min(chars.len());
    let mut start = chars[..cursor]
        .iter()
        .rposition(|&c| c == ',')
        .map_or(0, |at| at + 1);
    while start < cursor && chars[start].is_whitespace() {
        start += 1;
    }
    let mut end = chars[cursor..]
        .iter()
        .position(|&c| c == ',')
        .map_or(chars.len(), |offset| cursor + offset);
    while end > start && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    let current: String = chars[start..end].iter().collect();
    let listed = context
        .value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty() && *item != current)
        .collect();
    (
        context.value_start + start..context.value_start + end,
        listed,
    )
}

/// The name of the option `line` opens at `indent`, if it opens one there.
fn option_name(line: &str, indent: usize) -> Option<String> {
    if indent_columns(line) != indent {
        return None;
    }
    let field = line.trim_start().strip_prefix(':')?;
    let (name, _) = field.split_once(':')?;
    (!name.is_empty() && !name.contains(char::is_whitespace)).then(|| name.to_string())
}

/// The directive `line` is the marker of: `.. name:: argument`, or a
/// substitution definition's `.. |name| name:: argument`.
fn marker(line: &str) -> Option<WrittenDirective> {
    let rest = line
        .trim_start()
        .strip_prefix("..")?
        .strip_prefix(is_blank)?;
    let substitution = rest.strip_prefix('|');
    let rest = match substitution {
        Some(substitution) => substitution.split_once('|')?.1.trim_start(),
        None => rest,
    };
    let (name, argument) = rest.split_once("::")?;
    (!name.is_empty() && name.chars().all(is_name_char)).then(|| WrittenDirective {
        name: name.to_string(),
        argument: argument.trim().to_string(),
        in_substitution: substitution.is_some(),
    })
}

#[cfg(test)]
mod context_tests;
#[cfg(test)]
mod value_item_tests;
