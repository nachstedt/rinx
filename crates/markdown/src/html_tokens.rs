//! The tags of a piece of raw HTML, for a reader that makes something else of
//! them.
//!
//! It reads what a browser reads, by the rules of the HTML standard that matter
//! here, and gives up on a piece that ends within a tag or a comment: what
//! follows it on the page decides what that is.

use std::ops::Range;

use crate::unescape::text_entity;

/// A piece of HTML. The pieces of a text together are all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HtmlToken<'h> {
    /// `<name attribute="value">`.
    Opening(HtmlTag<'h>),
    /// `</name>`, with the name in lower case.
    Closing { name: String, written: &'h str },
    /// Text, whose entities are as written, and that of a `<script>` or the like.
    Text(&'h str),
    /// A comment, a declaration or an instruction.
    Other(&'h str),
}

/// An opening tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlTag<'h> {
    /// Its name in lower case.
    pub name: String,
    pub attributes: Vec<HtmlAttribute>,
    /// Whether it ends in `/>`.
    pub closes_itself: bool,
    /// All of it.
    pub written: &'h str,
    /// The byte of the HTML it starts at.
    pub start: usize,
}

/// An attribute of a tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlAttribute {
    /// Its name in lower case.
    pub name: String,
    /// Its value with the characters that entities stand for, or `None` for one
    /// written without.
    pub value: Option<String>,
    /// The bytes of the HTML it is written at.
    pub range: Range<usize>,
    /// The bytes of its value without the quotation marks, or of the name.
    pub value_range: Range<usize>,
}

/// Elements whose content is text up to their closing tag, whatever it holds.
const TEXT_ONLY: [&str; 8] = [
    "iframe", "noembed", "noframes", "script", "style", "textarea", "title", "xmp",
];

/// The pieces of `html` in order, or `None` where it ends within one.
#[must_use]
pub fn html_tokens(html: &str) -> Option<Vec<HtmlToken<'_>>> {
    let (tokens, is_whole) = leading_html_tokens(html);
    is_whole.then_some(tokens)
}

/// The pieces of `html` in order up to the one it ends within, and whether it
/// ends within none. A browser reads these whatever follows on the page.
#[must_use]
pub fn leading_html_tokens(html: &str) -> (Vec<HtmlToken<'_>>, bool) {
    let mut tokens = Vec::new();
    let mut at = 0;
    let mut text = 0;
    while let Some(found) = html[at..].find('<') {
        let start = at + found;
        let Some(read) = markup(html, start) else {
            return (tokens, false);
        };
        let Some((token, end)) = read else {
            at = start + 1;
            continue;
        };
        push_text(&mut tokens, &html[text..start]);
        let Some(raw) = raw_text(html, &token, end) else {
            // The tag itself is whole.
            tokens.push(token);
            return (tokens, false);
        };
        tokens.push(token);
        push_text(&mut tokens, &html[end..raw]);
        at = raw;
        text = raw;
    }
    push_text(&mut tokens, &html[text..]);
    (tokens, true)
}

/// Adds the piece of text `text` to `tokens`, if there is any.
fn push_text<'h>(tokens: &mut Vec<HtmlToken<'h>>, text: &'h str) {
    if !text.is_empty() {
        tokens.push(HtmlToken::Text(text));
    }
}

/// The byte behind the text of an element that holds nothing else, for one that
/// `token`, which ends at byte `end` of `html`, opens; `end` for any other.
fn raw_text(html: &str, token: &HtmlToken<'_>, end: usize) -> Option<usize> {
    let HtmlToken::Opening(tag) = token else {
        return Some(end);
    };
    if !TEXT_ONLY.contains(&tag.name.as_str()) {
        return Some(end);
    }
    let rest = html.as_bytes().get(end..)?;
    let closes = |rest: &[u8]| {
        let name = rest
            .strip_prefix(b"</")
            .and_then(|it| it.get(..tag.name.len()));
        let behind = rest.get("</".len() + tag.name.len());
        name.is_some_and(|name| name.eq_ignore_ascii_case(tag.name.as_bytes()))
            && behind.is_some_and(|&next| ends_name(next))
    };
    (0..rest.len())
        .find(|&at| closes(&rest[at..]))
        .map(|at| end + at)
}

/// What starts with the `<` at byte `start` of `html`, and the byte behind it:
/// `Some(None)` for a `<` that is text, and `None` if the HTML ends before it.
#[expect(clippy::option_option, reason = "the two are told apart by one caller")]
fn markup(html: &str, start: usize) -> Option<Option<(HtmlToken<'_>, usize)>> {
    let rest = &html[start..];
    let up_to =
        |from: usize, end: &str| Some(start + from + rest.get(from..)?.find(end)? + end.len());
    let other = |end: usize| Some(Some((HtmlToken::Other(&html[start..end]), end)));
    let mut next = rest.bytes().skip(1);
    match (next.next(), next.next()) {
        // `<!-->` is a comment, too.
        (Some(b'!'), _) if rest.starts_with("<!--") => other(up_to("<!".len(), "-->")?),
        (Some(b'/'), Some(letter)) if letter.is_ascii_alphabetic() => {
            let end = up_to(1, ">")?;
            let written = &html[start..end];
            let name = written["</".len()..].split(|it: char| it.is_ascii() && ends_name(it as u8));
            let name = name.into_iter().next().unwrap_or_default();
            let name = name.to_ascii_lowercase();
            Some(Some((HtmlToken::Closing { name, written }, end)))
        }
        (Some(b'!' | b'?'), _) | (Some(b'/'), Some(_)) => other(up_to(1, ">")?),
        (Some(letter), _) if letter.is_ascii_alphabetic() => {
            let (tag, end) = opening(html, start)?;
            Some(Some((HtmlToken::Opening(tag), end)))
        }
        _ => Some(None),
    }
}

/// Whether `byte` ends the name of a tag.
const fn ends_name(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>')
}

/// The opening tag at byte `start` of `html`, and the byte behind it.
fn opening(html: &str, start: usize) -> Option<(HtmlTag<'_>, usize)> {
    let bytes = html.as_bytes();
    // The first byte from `at` on for which `ends` holds.
    let up_to = |at: usize, ends: fn(u8) -> bool| {
        let found = bytes.get(at..)?.iter().position(|&byte| ends(byte))?;
        Some(at + found)
    };
    let is_no_space = |byte: u8| !byte.is_ascii_whitespace();
    let mut at = up_to(start + 1, ends_name)?;
    let name = html[start + 1..at].to_ascii_lowercase();
    let mut attributes = Vec::new();
    let mut closes_itself = false;
    loop {
        at = up_to(at, is_no_space)?;
        match bytes[at] {
            b'>' => break,
            b'/' => {
                at += 1;
                closes_itself = bytes.get(at) == Some(&b'>');
            }
            _ => {
                let named = at;
                // A `=` in the first place belongs to the name.
                at = up_to(at + 1, |byte| ends_name(byte) || byte == b'=')?;
                let name = named..at;
                let equals = up_to(at, is_no_space)?;
                let mut value = None;
                if bytes[equals] == b'=' {
                    let from = up_to(equals + 1, is_no_space)?;
                    let (range, end) = match bytes[from] {
                        b'"' => quoted(from, up_to(from + 1, |byte| byte == b'"')?),
                        b'\'' => quoted(from, up_to(from + 1, |byte| byte == b'\'')?),
                        _ => {
                            let end =
                                up_to(from, |byte| byte.is_ascii_whitespace() || byte == b'>')?;
                            (from..end, end)
                        }
                    };
                    value = Some(range);
                    at = end;
                }
                attributes.push(HtmlAttribute {
                    name: html[name.clone()].to_ascii_lowercase(),
                    range: named..at,
                    value: value.clone().map(|value| without_entities(&html[value])),
                    value_range: value.unwrap_or(name),
                });
            }
        }
    }
    let written = &html[start..=at];
    let tag = HtmlTag {
        name,
        attributes,
        closes_itself,
        written,
        start,
    };
    Some((tag, at + 1))
}

/// The bytes between two quotation marks, and the byte behind the second.
const fn quoted(first: usize, second: usize) -> (Range<usize>, usize) {
    (first + 1..second, second + 1)
}

/// `value` with the characters that its entities stand for.
fn without_entities(value: &str) -> String {
    let mut read = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        read.push_str(&rest[..at]);
        rest = &rest[at..];
        let (length, characters) = text_entity(rest).unwrap_or_else(|| (1, "&".to_string()));
        read.push_str(&characters);
        rest = &rest[length..];
    }
    read + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pieces of `html`, one written after the other.
    fn shown(html: &str) -> Option<String> {
        let tokens = html_tokens(html)?;
        let shown = tokens.into_iter().map(|token| match token {
            HtmlToken::Opening(tag) => {
                let attributes = tag.attributes.into_iter().map(|attribute| {
                    let value = attribute.value.map_or(String::new(), |it| format!("={it}"));
                    format!(" {}{value}", attribute.name)
                });
                let attributes: String = attributes.collect();
                let end = if tag.closes_itself { "/" } else { "" };
                format!("<{}{attributes}{end}>", tag.name)
            }
            HtmlToken::Closing { name, .. } => format!("</{name}>"),
            HtmlToken::Text(text) => format!("[{text}]"),
            HtmlToken::Other(other) => format!("({other})"),
        });
        Some(shown.collect())
    }

    #[test]
    fn test_leading_html_tokens_reads_up_to_the_piece_the_html_ends_in() {
        // Given
        for (html, read) in [("<a><!-- x", 1), ("<a><b c=\"d", 1), ("<a><script>e", 2)] {
            // When
            let (tokens, is_whole) = leading_html_tokens(html);

            // Then
            assert_eq!((tokens.len(), is_whole), (read, false), "{html}");
        }
    }

    #[test]
    fn test_html_tokens_reads_tags_as_a_browser_does() {
        // Given
        let cases = [
            ("a < b <1 <", "[a < b <1 <]"),
            ("<IMG Src=a>", "<img src=a>"),
            ("<a b='c>\"d' e=\"f'\"g h = i/>", "<a b=c>\"d e=f' g h=i/>"),
            ("<a\nb\n/ c/>x</A >", "<a b c/>[x]</a>"),
            ("<a =b c==d>", "<a =b c==d>"),
            ("<a b=\"&lt;&amp;&nope;&\">", "<a b=<&&nope;&>"),
            (
                "<!-- <b> --><!d><?e ?><!-->f",
                "(<!-- <b> -->)(<!d>)(<?e ?>)(<!-->)[f]",
            ),
            ("</ b></>", "(</ b>)(</>)"),
            ("<script>a<b></Script >c", "<script>[a<b>]</script>[c]"),
            ("<é>", "[<é>]"),
        ];

        for (html, expected) in cases {
            // When / Then
            assert_eq!(shown(html).as_deref(), Some(expected), "{html}");
        }
    }

    #[test]
    fn test_html_tokens_gives_up_where_the_html_ends_in_a_piece() {
        for html in [
            "a<b",
            "<b ",
            "<b c",
            "<b c=",
            "<b c='d>",
            "<b c=\"",
            "<b/",
            "<!--a>",
            "<!d",
            "<?a",
            "</b",
            "<style>a</styles>",
            "<title>",
        ] {
            // Given / When / Then
            assert_eq!(shown(html), None, "{html}");
        }
    }

    #[test]
    fn test_the_pieces_together_are_the_html() {
        // Given
        let html = "é<a b='ü'>c</a><!-- d --> <br/> < e";

        // When
        let tokens = html_tokens(html).expect("nothing is left open");

        // Then
        let written = tokens.iter().map(|token| match token {
            HtmlToken::Opening(tag) => {
                assert!(html[tag.start..].starts_with(tag.written));
                tag.written
            }
            HtmlToken::Closing { written, .. }
            | HtmlToken::Text(written)
            | HtmlToken::Other(written) => written,
        });
        assert_eq!(written.collect::<String>(), html);
    }

    #[test]
    fn test_an_attribute_knows_where_it_and_its_value_are_written() {
        // Given
        let html = "é <a b='ü' c d=e>";

        // When
        let tokens = html_tokens(html).expect("nothing is left open");

        // Then
        let HtmlToken::Opening(tag) = &tokens[1] else {
            panic!("a tag: {tokens:?}");
        };
        let ranges = tag.attributes.iter();
        let ranges: Vec<_> = ranges
            .map(|it| (&html[it.range.clone()], &html[it.value_range.clone()]))
            .collect();
        assert_eq!(ranges, [("b='ü'", "ü"), ("c", "c"), ("d=e", "e")]);
    }

    #[test]
    fn test_ends_name_and_quoted() {
        assert!(b" \n/>".iter().copied().all(ends_name));
        assert!(!ends_name(b'-'));
        assert_eq!(quoted(3, 7), (4..7, 8));
    }

    #[test]
    fn test_without_entities_keeps_what_is_none() {
        assert_eq!(without_entities("&quot;a&#66; &b &"), "\"aB &b &");
    }
}
