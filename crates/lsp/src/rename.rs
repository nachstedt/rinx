//! What renaming a definition rewrites — exactly the characters of its name
//! wherever it is written: its definition, and every use the project
//! resolves to it — and why a rename is refused.
//!
//! Where a name stands in a use follows from how the use was written
//! ([`UseForm`]): inside a role's backquotes after any explicit title, at an
//! id a relation option lists, in a named reference. Every place is then
//! checked against the text before anything is offered: what stands there
//! must still name the definition. A place that does not — a line a Jinja
//! template moved, a file changed on disk unseen, an escape — refuses the
//! whole rename, since an edit missing one use would break a link silently.

use std::fmt;
use std::path::PathBuf;

use rinx_ast::{
    EntityId, MarkdownTarget, Position, SyntaxTable, TargetName, entity_anchor, section_slug,
};
use rinx_index::{DefinitionKey, NameRange, NamesView};

use crate::completion::{is_readable_name, written_destination};
use crate::project::{ChangedLink, UseForm};

/// A definition a rename may rewrite: a label, an equation or an entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Renamed {
    Label(TargetName),
    Equation(TargetName),
    Entity(EntityId),
}

impl Renamed {
    /// The definition `key` names, when a rename may rewrite it — refused
    /// for a document (`None`), a section, a term and a domain object.
    ///
    /// # Errors
    ///
    /// The refusal naming why that kind of definition is not renamed.
    pub fn of(key: Option<&DefinitionKey>) -> Result<Self, RenameRefusal> {
        match key {
            None => Err(RenameRefusal::Document),
            Some(DefinitionKey::Section(_)) => Err(RenameRefusal::Section),
            Some(DefinitionKey::Term(_)) => Err(RenameRefusal::Term),
            Some(DefinitionKey::Object(..)) => Err(RenameRefusal::DomainObject),
            Some(DefinitionKey::Label(name)) => Ok(Self::Label(name.clone())),
            Some(DefinitionKey::Equation(name)) => Ok(Self::Equation(name.clone())),
            Some(DefinitionKey::Entity(id)) => Ok(Self::Entity(id.clone())),
        }
    }

    /// The definition, as the index names it.
    #[must_use]
    pub fn key(&self) -> DefinitionKey {
        match self {
            Self::Label(name) => DefinitionKey::Label(name.clone()),
            Self::Equation(name) => DefinitionKey::Equation(name.clone()),
            Self::Entity(id) => DefinitionKey::Entity(id.clone()),
        }
    }

    /// The name as the index holds it.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Label(name) | Self::Equation(name) => name.as_str(),
            Self::Entity(id) => id.as_str(),
        }
    }

    /// Whether `written` names this definition: as the parser normalizes a
    /// label, or exactly as an entity's id — or as its label, which a `:ref:`
    /// to an entity writes.
    #[must_use]
    pub fn is_named_by(&self, written: &str) -> bool {
        let label = TargetName::new(written);
        match self {
            Self::Label(name) => label == *name,
            // Markdown writes `$$ (my label)` for the equation `my-label`.
            Self::Equation(name) => {
                let words: Vec<&str> = written.split_whitespace().collect();
                label == *name || TargetName::new(&words.join("-")) == *name
            }
            Self::Entity(id) => written == id.as_str() || label == TargetName::new(id.as_str()),
        }
    }

    /// Whether `id` is what a page calls this definition by, which a link of
    /// Markdown may write in place of the name: `page.md#my-label` for `my
    /// label`.
    #[must_use]
    pub fn has_id(&self, id: &str) -> bool {
        match self {
            Self::Label(name) => section_slug(name.as_str()) == id,
            Self::Equation(_) => false,
            Self::Entity(entity) => entity_anchor(entity.as_str()) == id,
        }
    }

    /// The `id` by which the page defining this definition has it, as `names`
    /// records it — what a link of raw HTML writes behind its `#`.
    #[must_use]
    pub fn anchor(&self, names: NamesView<'_>) -> Option<String> {
        match self {
            Self::Label(name) => names
                .own_label(name)
                .map(|label| label.anchor().to_string()),
            Self::Equation(name) => names.own_equation(name).map(|at| at.anchor.clone()),
            Self::Entity(id) => Some(entity_anchor(id.as_str())),
        }
    }

    /// `new`, trimmed, when it can stand where this definition's name does,
    /// and the definition it would then be.
    ///
    /// A label may not hold what would end the target of a role: a backquote, an
    /// angle bracket, or a backslash, which escapes what follows it, nor start
    /// with the sign by which a role shows something else. Whether the
    /// constructs that define and use it can hold the rest is for a parse to
    /// say ([`reads_as_before`]). An entity's id must be an id.
    ///
    /// # Errors
    ///
    /// [`RenameRefusal::InvalidName`], saying what is wrong with it.
    pub fn check_new_name(&self, new: &str) -> Result<(String, Self), RenameRefusal> {
        let new = new.trim();
        let invalid = |reason: &'static str| RenameRefusal::InvalidName {
            name: new.to_string(),
            reason,
        };
        if new.is_empty() {
            return Err(invalid("a name cannot be empty"));
        }
        if new.contains('\n') {
            return Err(invalid("a name is one line"));
        }
        let renamed = match self {
            Self::Entity(_) => {
                Self::Entity(EntityId::new(new).map_err(|_| invalid("it is no entity id"))?)
            }
            Self::Label(_) | Self::Equation(_) if new.contains(['`', '<', '>', '\\']) => {
                return Err(invalid(
                    "a label cannot hold a backquote, an angle bracket or a backslash",
                ));
            }
            Self::Label(_) | Self::Equation(_) if new.starts_with(['!', '~']) => {
                return Err(invalid("a label cannot start with `!` or `~`"));
            }
            Self::Label(_) => Self::Label(TargetName::new(new)),
            Self::Equation(_) => Self::Equation(TargetName::new(new)),
        };
        Ok((new.to_string(), renamed))
    }
}

/// Where a name stands in a file, and how it is written there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamePlace {
    /// Its first character.
    pub start: Position,
    /// Just past its last character.
    pub end: Position,
    /// The name as written there, without what escapes or encodes it.
    pub written: String,
    pub form: NameForm,
}

/// What a name has to be written as where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameForm {
    /// As it is.
    Plain,
    /// A bare named reference, `name_`, where a name that is not a simple
    /// reference name must gain backquotes.
    BareReference,
    /// The end of a link's destination, where some characters are
    /// percent-encoded: more of them outside of angle brackets.
    Destination { angled: bool },
    /// A link's whole destination, `[text](name)`. The name gains the `#` that
    /// tells a label from a file.
    BareDestination { angled: bool },
}

impl NamePlace {
    /// The place of what stands behind `prefix` and its colon here, in `text`, which
    /// a rename leaves as they are. `None` where the text does not write just these
    /// characters, but encodes one.
    #[must_use]
    pub fn behind_prefix(&self, prefix: &str, text: &str) -> Option<Self> {
        let written = self.written.strip_prefix(prefix)?.strip_prefix(':')?;
        let chars = chars_between(text, self.start, self.end);
        let mut rest = chars.iter();
        let mut prefix = prefix.chars().chain([':']);
        if !prefix.all(|expected| rest.next().is_some_and(|(_, c)| *c == expected)) {
            return None;
        }
        let (start, _) = rest.next()?;
        Some(Self {
            start: *start,
            end: self.end,
            written: written.to_string(),
            form: match self.form {
                // With its prefix, it is not read as a file.
                NameForm::BareDestination { angled } => NameForm::Destination { angled },
                form => form,
            },
        })
    }

    /// Whether a name written here as [`Self::replacement`] says is read as
    /// `new`. A link reads `&amp;` and `%25` as something else, and has no other
    /// way to write them.
    #[must_use]
    pub fn can_hold(&self, new: &str) -> bool {
        match self.form {
            NameForm::Plain | NameForm::BareReference => true,
            NameForm::Destination { angled } | NameForm::BareDestination { angled } => {
                is_readable_name(new, angled)
            }
        }
    }

    /// What replaces the name here when the definition is renamed to `new`.
    #[must_use]
    pub fn replacement(&self, new: &str) -> String {
        match self.form {
            NameForm::BareReference if !rinx_ast::is_simple_reference_name(new) => {
                format!("`{new}`")
            }
            NameForm::Plain | NameForm::BareReference => new.to_string(),
            NameForm::Destination { angled } => written_destination(new, angled),
            NameForm::BareDestination { angled } => {
                format!("#{}", written_destination(new, angled))
            }
        }
    }
}

/// `text` with each of `places` in it written as [`NamePlace::replacement`] says
/// for `new`.
#[must_use]
pub fn with_new_name(text: &str, places: &[&NamePlace], new: &str) -> String {
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
    let offset = |at: Position| {
        let start = starts
            .get((at.line as usize).saturating_sub(1))
            .copied()
            .unwrap_or(text.len());
        let mut characters = text[start..].char_indices();
        characters
            .nth((at.column as usize).saturating_sub(1))
            .map_or(text.len(), |(found, _)| start + found)
    };
    let mut ranges: Vec<_> = places
        .iter()
        .map(|place| (offset(place.start)..offset(place.end), *place))
        .collect();
    ranges.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut renamed = text.to_string();
    for (range, place) in ranges {
        renamed.replace_range(range, &place.replacement(new));
    }
    renamed
}

/// Whether the parse `after` of a text in which names were replaced found the
/// markup that `before` found in the text as it was: a name can hold what ends or
/// opens some, `}` in `{#name}` or `$` in a line of Markdown.
#[must_use]
pub fn reads_as_before(before: &SyntaxTable, after: &SyntaxTable) -> bool {
    // Not the lines: a name wrapped over two becomes one on one.
    let markup = |syntax: &SyntaxTable| {
        let tokens = syntax.tokens.iter();
        let markup = tokens.map(|token| (token.kind, token.modifiers.bits()));
        markup.collect::<Vec<_>>()
    };
    markup(before) == markup(after)
}

/// Where the name stands in a use written as `form` from `start` to `end` of
/// `text` — `None` for a `.. toctree::` entry, which names a document, for an
/// anonymous reference, which writes no name, for an id written with an escape,
/// and where the text holds no such construct there. For a link, it is its destination that goes from `start` to
/// `end`.
#[must_use]
pub fn use_name_place(
    form: &UseForm,
    text: &str,
    start: Position,
    end: Position,
) -> Option<NamePlace> {
    match form {
        UseForm::Role => role_target(&chars_between(text, start, end)),
        UseForm::Named(_) => named_reference(&chars_between(text, start, end)),
        UseForm::ListedId | UseForm::Name => whole(&chars_between(text, start, end)),
        UseForm::Link(_) => link_destination(&chars_between(text, start, end)),
        UseForm::TocEntry | UseForm::Anonymous | UseForm::EscapedId => None,
    }
}

/// Where a definition's `name` stands in `text`, as the parser recorded it.
#[must_use]
pub fn definition_name_place(text: &str, name: NameRange) -> Option<NamePlace> {
    whole(&chars_between(text, name.start, name.end))
}

/// Every character of `text` from `start` up to `end`, with its position: a
/// line break between two lines as a `\n` at the end of the first.
fn chars_between(text: &str, start: Position, end: Position) -> Vec<(Position, char)> {
    let mut chars = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if number < start.line {
            continue;
        }
        if number > end.line {
            break;
        }
        for (column, c) in (1..).zip(line.chars().chain(std::iter::once('\n'))) {
            let at = Position::new(number, column);
            if at >= end {
                break;
            }
            if at >= start {
                chars.push((at, c));
            }
        }
    }
    chars
}

/// The place `chars[range]` takes, written as it is there.
fn place(
    chars: &[(Position, char)],
    range: std::ops::Range<usize>,
    form: NameForm,
) -> Option<NamePlace> {
    let (first, _) = chars.get(range.start)?;
    let (last, _) = chars.get(range.end.checked_sub(1)?)?;
    (range.start < range.end).then(|| NamePlace {
        start: *first,
        end: Position::new(last.line, last.column + 1),
        written: chars[range].iter().map(|(_, c)| c).collect(),
        form,
    })
}

/// The whole of `chars`, which is exactly a name.
fn whole(chars: &[(Position, char)]) -> Option<NamePlace> {
    place(chars, 0..chars.len(), NameForm::Plain)
}

/// The target of the role `chars` hold: inside its backquotes, after any
/// explicit title, past a `~` marking how it is shown. A role that starts with `!`
/// names nothing, so it is no use.
fn role_target(chars: &[(Position, char)]) -> Option<NamePlace> {
    let open = chars.iter().position(|(_, c)| *c == '`')?;
    let close = chars.iter().rposition(|(_, c)| *c == '`')?;
    if close <= open {
        return None;
    }
    let content: String = chars[open + 1..close].iter().map(|(_, c)| c).collect();
    let range = rinx_parser::role_target_range(&content);
    let mut start = open + 1 + range.start;
    let end = open + 1 + range.end;
    if start < end && chars[start].1 == '~' {
        start += 1;
    }
    place(chars, start..end, NameForm::Plain)
}

/// The name a named reference `chars` hold is written as: in `name_`, in
/// `` `name`_ ``, in the alias of `` `text <name_>`_ `` or
/// `` `text <name_>`__ ``, or as the destination of an alias target,
/// `.. _a: name_`, `.. __: name_` or `__ name_`.
fn named_reference(chars: &[(Position, char)]) -> Option<NamePlace> {
    let text: String = chars.iter().map(|(_, c)| c).collect();
    // Past an alias target's own name or marker, as the parser reads it.
    let mut start = rinx_parser::target_destination_start(&text).unwrap_or(0);
    start += blanks(&chars[start..]);
    let mut end = chars.len() - blanks_before(&chars[start..]);
    if end <= start || chars[end - 1].1 != '_' {
        return None;
    }
    end -= 1;
    // The second underscore of an anonymous reference embedding its alias.
    if text.ends_with("`__") {
        end -= 1;
    }
    if !(chars[start].1 == '`' && chars[end - 1].1 == '`' && end - start >= 2) {
        return place(chars, start..end, NameForm::BareReference);
    }
    let (start, end) = (start + 1, end - 1);
    // An embedded alias closes the backquoted text: `text <alias>`.
    let closing = end - blanks_before(&chars[start..end]);
    let opening = chars[start..end].iter().rposition(|(_, c)| *c == '<');
    let Some(opening) = opening.filter(|_| chars[closing - 1].1 == '>') else {
        return place(chars, start..end, NameForm::Plain);
    };
    let alias_start = start + opening + 1;
    let alias_start = alias_start + blanks(&chars[alias_start..closing - 1]);
    let alias_end = closing - 1 - blanks_before(&chars[alias_start..closing - 1]);
    // An alias names a target only with its trailing `_`; without one it is
    // a URI, which names no definition.
    if alias_end <= alias_start || chars[alias_end - 1].1 != '_' {
        return None;
    }
    place(chars, alias_start..alias_end - 1, NameForm::Plain)
}

/// The name at the end of the link destination that `chars` are, brackets
/// included: behind its `#`, or all of a destination without one.
fn link_destination(chars: &[(Position, char)]) -> Option<NamePlace> {
    let text: String = chars.iter().map(|(_, c)| c).collect();
    let name = match rinx_parser::written_link_target(&text)? {
        MarkdownTarget::Name(name) => name,
        MarkdownTarget::Document(path) | MarkdownTarget::Path(path) => {
            path.fragment.unwrap_or(path.path)
        }
        // A namespace is searched like an inventory (`inv:extdocs#name`).
        MarkdownTarget::Inventory(filter) => filter.matcher().literal_name()?.to_string(),
        MarkdownTarget::File(_) => return None,
    };
    let angled = text.starts_with('<') && text.ends_with('>');
    let brackets = usize::from(angled);
    let within = brackets..chars.len().checked_sub(brackets)?;
    let hash = chars.iter().position(|(_, c)| *c == '#');
    let (range, form) = match hash {
        Some(hash) => (hash + 1..within.end, NameForm::Destination { angled }),
        None => (within, NameForm::BareDestination { angled }),
    };
    Some(NamePlace {
        written: name,
        ..place(chars, range, form)?
    })
}

/// How many blanks `chars` opens with.
fn blanks(chars: &[(Position, char)]) -> usize {
    chars.iter().take_while(|(_, c)| c.is_whitespace()).count()
}

/// How many blanks `chars` ends with.
fn blanks_before(chars: &[(Position, char)]) -> usize {
    chars
        .iter()
        .rev()
        .take_while(|(_, c)| c.is_whitespace())
        .count()
}

/// Why a rename is refused, said to the author as the request's error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameRefusal {
    /// A `:doc:` or a toctree entry, which names a document.
    Document,
    /// A section, which is named by its title.
    Section,
    /// A glossary term, which is its own text.
    Term,
    /// A domain object, which is named by the code it documents.
    DomainObject,
    /// A name several documents define, which leads nowhere.
    Ambiguous { name: String },
    /// A use leading to the definition `name` through an alias
    /// (`.. _docs: install_`), whose name the use writes instead.
    ThroughAlias { name: String },
    /// An entity id composed from attributes, generated or imported.
    UnwrittenId { id: String },
    /// A definition whose name's characters are unknown.
    UnknownSite { name: String },
    /// A use in a `conf.py` project's prolog or epilog, which no file holds.
    InPrologOrEpilog { name: String },
    /// A place in a file outside every workspace folder.
    OutsideWorkspace { path: PathBuf },
    /// A file that could not be read.
    Unreadable { path: PathBuf },
    /// A place whose text no longer names the definition.
    Stale {
        path: PathBuf,
        line: u32,
        name: String,
    },
    /// A place in a text written otherwise than it is read, of which only the
    /// start is known: an admonition in HTML, or what a substitution inserts.
    Unplaced {
        path: PathBuf,
        line: u32,
        name: String,
    },
    /// A place whose text writes the name with an escape.
    Escaped {
        path: PathBuf,
        line: u32,
        name: String,
    },
    /// A new name that cannot stand where the old one does.
    InvalidName { name: String, reason: &'static str },
    /// A new name that the text of a file cannot hold where the old one stands.
    Unwritable { path: PathBuf, name: String },
    /// A new name the project already defines.
    Taken { name: String },
    /// A new name with which a link would lead somewhere else than it does.
    ChangesLink { name: String, link: ChangedLink },
    /// An old name that others have too, where a link to it leads nowhere until this
    /// definition loses the name.
    EndsClash { name: String, link: ChangedLink },
    /// A new entity id its type's pattern refuses.
    IdPattern { id: String, pattern: String },
}

/// Where `link` is written, for a message.
fn place_of(link: &ChangedLink) -> String {
    link.path.as_ref().map_or_else(
        || "what the rst_prolog or rst_epilog holds".to_string(),
        |path| format!("line {} of {}", link.line, path.display()),
    )
}

impl fmt::Display for RenameRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document => f.write_str("a document is renamed by renaming its file"),
            Self::Section => {
                f.write_str("a section is named by its title; give it a label to rename that")
            }
            Self::Term => f.write_str("a glossary term is its own text; edit the glossary"),
            Self::DomainObject => f.write_str("a domain object is named by the code it documents"),
            Self::Ambiguous { name } => write!(
                f,
                "'{name}' is defined more than once in this project, so it names nothing"
            ),
            Self::ThroughAlias { name } => write!(
                f,
                "this leads to '{name}' through an alias, which cannot be renamed; rename \
                 '{name}' where it is written"
            ),
            Self::UnwrittenId { id } => write!(
                f,
                "the id '{id}' is composed, generated or imported; write it as the entity's \
                 `:id:` to rename it"
            ),
            Self::UnknownSite { name } => write!(f, "where '{name}' is defined is not known"),
            Self::InPrologOrEpilog { name } => write!(
                f,
                "'{name}' is used in the rst_prolog or rst_epilog, which a rename does not \
                 edit"
            ),
            Self::OutsideWorkspace { path } => {
                write!(f, "{} is outside every workspace folder", path.display())
            }
            Self::Unreadable { path } => write!(f, "{} could not be read", path.display()),
            Self::Stale { path, line, name } => write!(
                f,
                "line {line} of {} no longer reads as '{name}'; save it and try again",
                path.display()
            ),
            Self::Unplaced { path, line, name } => write!(
                f,
                "'{name}' is in what line {line} of {} writes in HTML or inserts by a \
                 substitution, which a rename does not edit; change it there by hand first",
                path.display()
            ),
            Self::Escaped { path, line, name } => write!(
                f,
                "'{name}' is written with an escape in what starts on line {line} of {}, which a \
                 rename does not edit; write it there without one first",
                path.display()
            ),
            Self::InvalidName { name, reason } => write!(f, "'{name}': {reason}"),
            Self::Unwritable { path, name } => write!(
                f,
                "'{name}' would not be read as a name in {}; choose one of letters, digits, \
                 `-` and `_`",
                path.display()
            ),
            Self::Taken { name } => write!(f, "'{name}' is already defined in this project"),
            Self::EndsClash { name, link } => write!(
                f,
                "'{name}' is defined more than once, so a link to it on {} leads nowhere now \
                 and would lead to {}",
                place_of(link),
                link.after.as_deref().unwrap_or("another")
            ),
            Self::ChangesLink { name, link } => {
                let place = place_of(link);
                match (&link.before, &link.after) {
                    (Some(before), _) => write!(
                        f,
                        "with the name '{name}', the link to {before} on {place} would no longer \
                         lead there"
                    ),
                    (None, after) => write!(
                        f,
                        "'{name}' is what a link on {place} names, which leads nowhere now and \
                         would lead to {}",
                        after.as_deref().unwrap_or("it")
                    ),
                }
            }
            Self::IdPattern { id, pattern } => {
                write!(f, "'{id}' does not match its type's id pattern '{pattern}'")
            }
        }
    }
}

#[cfg(test)]
mod tests;
