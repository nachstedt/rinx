use std::sync::LazyLock;

use regex::Regex;

use crate::blocks::written_extent;
use crate::context::ParseCtx;
use crate::diagnostics::Diagnostics;
use crate::indent::{indent_width, strip_indent};
use crate::section_levels::SectionLevels;
use rinx_ast::{
    DiagnosticCode, Node, OptionArgument, OptionArgumentDelimiter, OptionListItem, OptionSpec,
};

use super::indented_block::{IndentedBlock, report_missing_blank_line};

/// The docutils `option_marker` transition pattern (`parsers/rst/states.py`),
/// ported character-for-character from its `pats` fragments:
///
/// ```text
/// alphanum     = [a-zA-Z0-9]
/// alphanumplus = [a-zA-Z0-9_-]
/// optname      = alphanum alphanumplus*
/// optarg       = (alpha alphanumplus* | <[^<>]+>)
/// shortopt     = (-|\+) alphanum ( ?optarg)?
/// longopt      = (--|/) optname ([ =]optarg)?
/// option       = (shortopt|longopt)
/// option_marker = option(, option)*(  +| ?$)
/// ```
///
/// The final `(  +| ?$)` is *not* anchored to the end of the line on its
/// first branch — real docutils only needs to know *where* the marker ends,
/// not that it consumes the whole line, since arbitrary description text can
/// follow a `  +` gap. Only the second branch (no gap at all) requires the
/// match to reach the end of the line, which is what distinguishes "the
/// description starts right here" from "the description starts on the next
/// line".
static OPTION_MARKER_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    let optname = "[a-zA-Z0-9][a-zA-Z0-9_-]*";
    let optarg = "(?:[a-zA-Z][a-zA-Z0-9_-]*|<[^<>]+>)";
    let shortopt = format!(r"(?:-|\+)[a-zA-Z0-9](?: ?{optarg})?");
    let longopt = format!("(?:--|/){optname}(?:[ =]{optarg})?");
    let option = format!("(?:{shortopt}|{longopt})");
    Regex::new(&format!(
        "^(?P<marker>{option}(?:, {option})*)(?:(?P<gap> {{2,}})|(?: )?$)"
    ))
    .expect("option marker pattern is a fixed, tested regex")
});

/// Detects whether `line` opens an option-list item, returning the item's
/// indent, its parsed option synonyms, and where the description begins:
/// `Some(column)` when it starts on this same line (right after the `  +`
/// gap), or `None` when it starts entirely on the next line.
pub(super) fn detect_option_marker(line: &str) -> Option<(usize, Vec<OptionSpec>, Option<usize>)> {
    let item_indent = indent_width(line);
    let rest = strip_indent(line, item_indent);
    let caps = OPTION_MARKER_REGEX.captures(rest)?;
    let marker_text = caps.name("marker")?.as_str();
    let options = parse_option_specs(marker_text)?;

    let same_line_desc_col = caps.name("gap").map(|_| {
        let end_byte = caps.get(0).map_or(0, |m| m.end());
        item_indent + rest[..end_byte].chars().count()
    });

    Some((item_indent, options, same_line_desc_col))
}

/// Splits a matched option-marker's text into its comma-separated specs,
/// then parses each. Returns `None` if any spec fails to reduce to a
/// flag-plus-optional-argument pair — this should not happen for text that
/// already matched [`OPTION_MARKER_REGEX`], but falling through to "not an
/// option list" is safer than emitting a broken node.
fn parse_option_specs(marker_text: &str) -> Option<Vec<OptionSpec>> {
    split_option_specs(marker_text)
        .iter()
        .map(|spec| parse_one_option_spec(spec))
        .collect()
}

/// Splits on `", "`, except inside a `<...>` bracketed argument (which may
/// itself contain a comma or space) — mirrors docutils'
/// `re.split(r', (?![^<]*>)', ...)`, implemented by hand since the `regex`
/// crate has no lookahead.
fn split_option_specs(marker_text: &str) -> Vec<String> {
    let mut specs = Vec::new();
    let mut current = String::new();
    let mut depth: i32 = 0;
    let mut chars = marker_text.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '<' => {
                depth += 1;
                current.push(c);
            }
            '>' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth <= 0 && chars.peek() == Some(&' ') => {
                chars.next();
                specs.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    specs.push(current);
    specs
}

/// Parses one comma-separated spec (`"-o FILE"`, `"--output=FILE"`, `"-h"`,
/// ...) into an [`OptionSpec`], mirroring docutils' `parse_option_marker`
/// token-shuffling exactly: an `=` in the first token always means
/// equals-delimited; otherwise a short flag longer than two characters means
/// the adjacent form (`-oFILE`); a `<...>` argument that got split into
/// several whitespace tokens is rejoined into one.
fn parse_one_option_spec(spec: &str) -> Option<OptionSpec> {
    let mut tokens: Vec<String> = spec.split_whitespace().map(str::to_string).collect();
    if tokens.is_empty() {
        return None;
    }

    let mut delimiter = OptionArgumentDelimiter::Space;

    if let Some((flag, arg)) = tokens[0].split_once('=') {
        let (flag, arg) = (flag.to_string(), arg.to_string());
        tokens.splice(0..1, [flag, arg]);
        delimiter = OptionArgumentDelimiter::Equals;
    } else if tokens[0].len() > 2
        && ((tokens[0].starts_with('-') && !tokens[0].starts_with("--"))
            || tokens[0].starts_with('+'))
    {
        let (flag, arg) = tokens[0].split_at(2);
        let (flag, arg) = (flag.to_string(), arg.to_string());
        tokens.splice(0..1, [flag, arg]);
        delimiter = OptionArgumentDelimiter::Adjacent;
    }

    if tokens.len() > 1
        && tokens[1].starts_with('<')
        && tokens.last().is_some_and(|t| t.ends_with('>'))
    {
        let rejoined = tokens[1..].join(" ");
        tokens.truncate(1);
        tokens.push(rejoined);
    }

    match tokens.len() {
        1 => Some(OptionSpec {
            flag: tokens.into_iter().next()?,
            argument: None,
        }),
        2 => {
            let mut iter = tokens.into_iter();
            let flag = iter.next()?;
            let text = iter.next()?;
            Some(OptionSpec {
                flag,
                argument: Some(OptionArgument { text, delimiter }),
            })
        }
        _ => None,
    }
}

pub(super) fn try_parse_option_list(
    lines: &[&str],
    start_i: usize,
    section_levels: &mut SectionLevels,
    diagnostics: &mut Diagnostics,
    ctx: &ParseCtx<'_>,
) -> Option<(usize, Node)> {
    let mut items = Vec::new();
    let mut i = start_i;
    let mut list_indent = None;

    while i < lines.len() {
        let line = lines[i].trim_end();
        if line.trim().is_empty() {
            break;
        }

        let Some((item_indent, options, same_line_desc_col)) = detect_option_marker(line) else {
            break;
        };

        match list_indent {
            None => list_indent = Some(item_indent),
            Some(indent) if indent == item_indent => {}
            Some(_) => break,
        }

        let description = IndentedBlock::after_marker(lines, i, item_indent, same_line_desc_col);
        // A marker with no description at all is no item.
        if description.lines.is_empty() {
            break;
        }
        let parsed = description.parse(section_levels, diagnostics, ctx);

        items.push(OptionListItem {
            options,
            description: parsed,
            block: ctx.record_block_lines(written_extent(lines, i, description.end - i, ctx)),
        });
        i = description.end;
    }

    if items.is_empty() {
        return None;
    }
    report_missing_blank_line(
        DiagnosticCode::ListOptionNoBlankLine,
        "Option list",
        lines,
        i,
        diagnostics,
        ctx,
    );
    Some((i - start_i, Node::OptionList { items }))
}

#[cfg(test)]
mod description_tests;
#[cfg(test)]
mod end_tests;
#[cfg(test)]
mod marker_tests;
