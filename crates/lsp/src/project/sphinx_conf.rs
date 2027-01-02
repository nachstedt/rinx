//! A Sphinx project's settings, read from its `conf.py` without running it
//! (ADR-038 §4).
//!
//! [`rinx_pyconf`] says what the module binds; this says what those bindings
//! mean to Sphinx, setting by setting, and reports — as a diagnostic in
//! `conf.py` itself — every setting it could not take as written:
//!
//! - a value that is no literal keeps the setting's default
//!   (`conf.unread-setting`);
//! - of a dict, list, tuple or set some of which is no literal, the entries or
//!   items that are apply, and each of the others is reported;
//! - a literal changed afterwards keeps the literal, and the change is
//!   reported where it is made (`conf.modified-setting`) — Python's own
//!   documentation appends to its `exclude_patterns` inside an `if`, and
//!   dropping the whole literal for that would index every file it excludes;
//! - a value of the wrong kind, or one rinx does not support, keeps the
//!   default or loses the entry (`conf.invalid-value`).
//!
//! Only the settings the server uses are read, so only they are reported: a
//! computed `html_theme` changes nothing the editor shows.
//!
//! Where the workspace allows running `conf.py` (see [`super::conf_eval`]),
//! what running it found is authoritative instead: every setting is the value
//! it computed, read through the same checks, and positioned on the line that
//! assigns it — so none of the three findings above is made, while a value of
//! the wrong kind still is.

use rinx_ast::{
    Diagnostic, DiagnosticCode, Domain, Position, ResolvedLanguage, SourceFormat, Span,
};
use rinx_index::UnprefixedTypes;
use rinx_parser::{
    DefaultRole, MystConfig, MystSetting, MystSettingValue, ParseCtx, ParserConfig,
    RejectParseFiles, is_refused_myst_default, myst_setting_names, read_myst_settings,
    refused_myst_setting_names,
};
use rinx_pyconf::{
    BoundValue, EntryValue, ModuleReading, PartialDict, PartialSequence, PartialValue,
    SequenceItem, SequenceKind, Span as PySpan, Value, ValueKind, read_module,
};
use rinx_renderer::config::SiteLanguage;
use rinx_template::UnreadValues;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::conf_eval::{ConfValues, ExecutedValue, executed_partial, served_settings};
use super::conf_facts::read_conf_facts;
use super::strictness::EXTLINKS_EXTENSION;

use super::exclusion::{Exclusion, INCLUDE_EVERYTHING};
use super::intersphinx::{
    DEFAULT_CACHE_LIMIT_DAYS, DEFAULT_DISABLED_REFTYPES, IntersphinxSettings, read_mapping,
};
use super::known_items::known_items;
use super::model::{ParseSettings, ProjectSettings, Splice};
use super::myst_conf::{
    MARKDOWN_EXTENSIONS, MARKDOWN_FILETYPES, MYST_NB, MYST_PREFIX, MYST_SUBSTITUTIONS,
    NOTEBOOK_SUFFIX, SUPPRESSED_WARNINGS, conf_name, is_myst_warning, myst_setting,
    readable_substitutions,
};
use super::needs::{NEEDS_EXTENSIONS, NeedsDeclaration, conf_setting_names, read_declaration};
use super::source_suffix::{SourceSuffix, default_suffixes, read_source_suffixes};
use super::strictness::Strictness;

/// What reading one `conf.py` found: the settings, and every way the reading
/// fell short of running it.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfReading {
    pub settings: ProjectSettings,
    /// The project's sphinx-needs configuration, when `extensions` declares
    /// sphinx-needs — to be resolved against the files it names.
    pub needs: Option<NeedsDeclaration>,
    /// In source order, each positioned in `conf.py`.
    pub findings: Vec<Diagnostic>,
    /// Whether reading `conf.py` without running it fell short for a setting
    /// the server reads — which running it would make exact.
    pub falls_short: bool,
}

/// The settings `text`, a `conf.py`, configures, read without running it.
#[cfg(test)]
#[must_use]
pub fn read_sphinx_conf(text: &str) -> ConfReading {
    read_conf(text, None, None)
}

/// The settings `text`, a `conf.py`, configures: as running it found them to be,
/// if it ran and gave `executed`.
///
/// A `parser_config` from the file beside it decides what it says, so what
/// `conf.py` has for that is not looked at.
#[must_use]
pub(super) fn read_conf(
    text: &str,
    executed: Option<&ConfValues>,
    parser_config: Option<ParserConfig>,
) -> ConfReading {
    let module = read_module(text);
    let falls_short = falls_short(&module, parser_config.is_some());
    let executed = executed.map(|values| anchored_values(&module, values));
    let mut reader = Reader {
        module: &module,
        executed: executed.as_ref(),
        findings: Vec::new(),
        asked: Vec::new(),
        parser_config,
    };
    let extensions = reader.strings("extensions").unwrap_or_default();
    let reads_markdown = reader.reads_markdown(&extensions);
    reader.report_notebooks();
    let (mut settings, needs) = reader.settings(&extensions, reads_markdown);
    settings.conf_facts = Some(read_conf_facts(&module, executed.as_ref()));
    let mut findings = reader.findings;
    // What a run found does not depend on what reading the text could see.
    if executed.is_none() {
        findings.extend(static_reading_limits(&module));
    }
    findings.sort_by_key(|finding| finding.span.map(|span| span.start));
    ConfReading {
        settings,
        needs,
        findings,
        falls_short,
    }
}

/// Where reading `module` without running it had to stop or guess: each
/// wildcard import, and the syntax error it stopped at.
fn static_reading_limits(module: &ModuleReading) -> Vec<Diagnostic> {
    let mut findings: Vec<Diagnostic> = module
        .wildcard_imports
        .iter()
        .map(|span| {
            Diagnostic::new(
                DiagnosticCode::ConfWildcardImport,
                "`from … import *` may set settings rinx cannot see",
                to_span(*span),
            )
        })
        .collect();
    if let Some(error) = &module.error {
        findings.push(Diagnostic::new(
            DiagnosticCode::ConfSyntaxError,
            format!(
                "rinx stopped reading `conf.py` here ({}); every setting after it keeps its default",
                error.kind
            ),
            to_span(error.span),
        ));
    }
    findings
}

/// Whether reading `module` without running it falls short for a setting
/// the server reads: one computed or changed afterwards, or a wildcard
/// import or syntax error that may hide any. Those of the parse configuration do
/// not count if `has_parser_config`, a file that decides them.
fn falls_short(module: &ModuleReading, has_parser_config: bool) -> bool {
    let is_decided = |name: &str| {
        has_parser_config && (name.starts_with(MYST_PREFIX) || PARSER_SETTINGS.contains(&name))
    };
    !module.wildcard_imports.is_empty()
        || module.error.is_some()
        || served_settings()
            .iter()
            .filter(|name| !is_decided(name))
            .any(|name| {
                module.binding(name).is_some_and(|binding| {
                    let is_unread = match &binding.value {
                        BoundValue::Literal(_) => false,
                        BoundValue::Partial {
                            value: PartialValue::Dict(dict),
                            ..
                        } => name != EXTLINKS || !dict.unknown.is_empty(),
                        BoundValue::Partial { .. } | BoundValue::Unread(_) => true,
                    };
                    is_unread || !binding.modifications.is_empty()
                })
            })
}

/// The settings besides those of MyST-Parser that a `rinx_parser.toml` decides.
const PARSER_SETTINGS: [&str; 2] = ["smartquotes", "add_function_parentheses"];

/// The setting of which only the keys are read, the names of roles.
const EXTLINKS: &str = "extlinks";

/// The settings of MyST-Parser and sphinx-needs that mean something else if one
/// item is missing: a pair, a path of keys and all the values that are allowed.
const WHOLE_SETTINGS: [&str; 3] = [
    "myst_sub_delimiters",
    "needs_from_toml_table",
    "needs_statuses",
];

/// Whether `module` says all that is in `extensions`. If not, one that is not seen
/// there may be there all the same.
pub(super) fn lists_all_extensions(module: &ModuleReading) -> bool {
    let binding = module.binding("extensions");
    binding.map_or(module.wildcard_imports.is_empty(), |binding| {
        matches!(binding.value, BoundValue::Literal(_)) && binding.modifications.is_empty()
    })
}

/// A setting bound to a display not all of which is a literal.
struct PartialSetting<T = PartialValue> {
    value: T,
    /// Where it is written.
    place: PySpan,
    /// What the parts of it that could not be read are reported as.
    code: DiagnosticCode,
}

/// `values`, each positioned where `module` assigns it — or at the start of
/// `conf.py` when the assignment is not one the reader sees.
fn anchored_values(module: &ModuleReading, values: &ConfValues) -> BTreeMap<String, ExecutedValue> {
    values
        .values
        .iter()
        .map(|(name, value)| {
            let value = match value {
                ExecutedValue::Literal(value) => {
                    ExecutedValue::Literal(anchored(value, anchor(module, name)))
                }
                ExecutedValue::Unrepresentable(spelling) => {
                    ExecutedValue::Unrepresentable(spelling.clone())
                }
            };
            (name.clone(), value)
        })
        .collect()
}

/// Where `module` assigns `name`, or the start of `conf.py`.
pub(super) fn anchor(module: &ModuleReading, name: &str) -> rinx_pyconf::Span {
    module.binding(name).map_or(
        rinx_pyconf::Span {
            start: rinx_pyconf::Position::START,
            end: rinx_pyconf::Position::START,
        },
        |binding| binding.target,
    )
}

/// `value`, and everything in it, positioned at `span`.
fn anchored(value: &Value, span: rinx_pyconf::Span) -> Value {
    let all = |items: &[Value]| items.iter().map(|item| anchored(item, span)).collect();
    let kind = match &value.kind {
        ValueKind::List(items) => ValueKind::List(all(items)),
        ValueKind::Tuple(items) => ValueKind::Tuple(all(items)),
        ValueKind::Set(items) => ValueKind::Set(all(items)),
        ValueKind::Dict(entries) => ValueKind::Dict(
            entries
                .iter()
                .map(|(key, item)| (anchored(key, span), anchored(item, span)))
                .collect(),
        ),
        other => other.clone(),
    };
    Value { kind, span }
}

/// What a dict or a list is taken to have where it cannot be read. A page must not be called
/// wrong for want of an entry that may well be there.
#[derive(Default)]
struct AssumedEntries {
    /// The keys it has by default, each with the meaning of `None`, or the items.
    defaults: Vec<String>,
    /// Whether an entry means something by its key alone, whatever its value.
    keeps_every_key: bool,
    /// Which dicts within it are taken with those of their entries that are
    /// literals.
    dicts_within: DictsWithin,
}

/// Which of the dicts within a setting mean something without some of their
/// entries.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum DictsWithin {
    #[default]
    None,
    /// The items of a list that have this key, whose value names them.
    Named(&'static str),
    /// The values of a dict, which are named by their keys.
    Values,
}

impl DictsWithin {
    /// Those of the setting `needs_<setting>`. A need type, a field or a link is
    /// there whatever else is said of it, and its use must not be called wrong.
    fn of_needs(setting: &str) -> Self {
        match setting {
            "types" => Self::Named("directive"),
            "extra_options" => Self::Named("name"),
            "extra_links" => Self::Named("option"),
            "fields" | "links" => Self::Values,
            _ => Self::None,
        }
    }

    /// Whether `item`, one of a list, is taken.
    fn takes_item(self, item: &PartialDict) -> bool {
        let Self::Named(name) = self else {
            return false;
        };
        item.entries.iter().any(|(key, value)| {
            let is_text = matches!(value, EntryValue::Literal(value) if value.as_str().is_some());
            is_text && key.as_str() == Some(name)
        })
    }
}

impl AssumedEntries {
    /// Whether the entry `key` is kept although its value is not known.
    fn has(&self, key: &str) -> bool {
        self.keeps_every_key || self.defaults.iter().any(|it| it == key)
    }

    /// What is done about a part that may hold anything, as a finding says it.
    fn outcome(&self) -> String {
        if self.defaults.is_empty() {
            return "leaves it out".to_string();
        }
        let defaults = self.defaults.iter().map(|it| format!("`{it}`"));
        let defaults = defaults.collect::<Vec<_>>().join(", ");
        format!("assumes the default there: {defaults}")
    }
}

/// `value`, and everything in it, positioned at `span`.
pub(super) fn anchored_partial(value: &PartialValue, span: PySpan) -> PartialValue {
    match value {
        PartialValue::Dict(dict) => {
            let entries = dict.entries.iter();
            let entries =
                entries.map(|(key, value)| (anchored(key, span), anchored_entry(value, span)));
            PartialValue::Dict(PartialDict {
                entries: entries.collect(),
                unknown: vec![span; dict.unknown.len()],
            })
        }
        PartialValue::Sequence(sequence) => {
            let items = sequence.items.iter().map(|item| match item {
                SequenceItem::One { value, .. } => SequenceItem::One {
                    value: anchored_entry(value, span),
                    span,
                },
                SequenceItem::Unknown(_) => SequenceItem::Unknown(span),
            });
            PartialValue::Sequence(PartialSequence {
                kind: sequence.kind,
                items: items.collect(),
            })
        }
    }
}

/// `value`, and everything in it, positioned at `span`.
fn anchored_entry(value: &EntryValue, span: PySpan) -> EntryValue {
    match value {
        EntryValue::Literal(value) => EntryValue::Literal(anchored(value, span)),
        EntryValue::Call { name, arguments } => EntryValue::Call {
            name: name.clone(),
            arguments: arguments.iter().map(|it| anchored(it, span)).collect(),
        },
        EntryValue::Partial(value) => EntryValue::Partial(anchored_partial(value, span)),
        EntryValue::Unread => EntryValue::Unread,
    }
}

/// The extension whose settings say which other sites a project links into.
const INTERSPHINX: &str = "sphinx.ext.intersphinx";

struct Reader<'a> {
    module: &'a ModuleReading,
    /// What running `conf.py` found, when it ran: then the only source of
    /// values.
    executed: Option<&'a BTreeMap<String, ExecutedValue>>,
    findings: Vec<Diagnostic>,
    /// Every setting asked for, in order.
    asked: Vec<String>,
    /// What the `rinx_parser.toml` beside `conf.py` says, if there is one.
    parser_config: Option<ParserConfig>,
}

impl<'a> Reader<'a> {
    fn settings(
        &mut self,
        extensions: &[String],
        reads_markdown: bool,
    ) -> (ProjectSettings, Option<NeedsDeclaration>) {
        let defaults = ProjectSettings::default();
        let root_doc = self
            .string("root_doc")
            .or_else(|| self.string("master_doc"))
            .unwrap_or(defaults.root_doc);
        let domain = self.primary_domain();
        let default_role = self.default_role(domain);
        let needs = self.needs(extensions);
        let settings = ProjectSettings {
            root_doc,
            source_suffixes: self.source_suffixes(reads_markdown),
            exclusion: self.exclusion(),
            parse: ParseSettings {
                domain,
                default_role,
                prolog: self.text("rst_prolog").map(Splice::unnamed),
                epilog: self.text("rst_epilog").map(Splice::unnamed),
                config: self.parser_config(reads_markdown),
                ..ParseSettings::default()
            },
            numfig: self.boolean("numfig").unwrap_or(defaults.numfig),
            numfig_secnum_depth: self
                .count("numfig_secnum_depth")
                .unwrap_or(defaults.numfig_secnum_depth),
            highlight_language: self
                .highlight_language()
                .unwrap_or(defaults.highlight_language),
            language: self.language().unwrap_or(defaults.language),
            intersphinx: self.intersphinx(extensions),
            unprefixed_types: self.unprefixed_types(extensions),
            strictness: Strictness::legacy(extensions).with_extlinks(self.extlinks(extensions)),
            ..defaults
        };
        (settings, needs)
    }

    /// Whether the project uses one of the extensions `names`: `extensions` has it,
    /// or may have it, since they could not all be read, and `conf.py` binds one of
    /// `settings`, which nothing else reads.
    fn uses_extension(&self, extensions: &[String], names: &[&str], settings: &[&str]) -> bool {
        extensions.iter().any(|name| names.contains(&name.as_str()))
            || (self.executed.is_none()
                && !lists_all_extensions(self.module)
                && settings.iter().any(|it| self.module.binding(it).is_some()))
    }

    /// The literal `needs_*` settings — read only when the project uses
    /// sphinx-needs, as Sphinx ignores them otherwise.
    fn needs(&mut self, extensions: &[String]) -> Option<NeedsDeclaration> {
        let names: Vec<_> = conf_setting_names().collect();
        let mut settings: Vec<_> = names.iter().map(|(_, name)| &**name).collect();
        settings.push("needs_from_toml");
        if !self.uses_extension(extensions, NEEDS_EXTENSIONS, &settings) {
            return None;
        }
        let read = names
            .iter()
            .filter_map(|(setting, name)| {
                let dicts_within = DictsWithin::of_needs(setting);
                let assumed = AssumedEntries {
                    keeps_every_key: dicts_within == DictsWithin::Values,
                    dicts_within,
                    ..AssumedEntries::default()
                };
                Some((*setting, self.readable(name, &assumed)?))
            })
            .collect::<Vec<_>>();
        let literals: Vec<(&str, &Value)> = read.iter().map(|(name, it)| (*name, &**it)).collect();
        let from_toml = self.string("needs_from_toml");
        let toml_root = self.strings("needs_from_toml_table").unwrap_or_default();
        let anchor = self
            .module
            .binding("needs_from_toml")
            .or_else(|| self.module.binding("extensions"))
            .map(|binding| to_span(binding.target));
        let findings = &mut self.findings;
        Some(read_declaration(
            &literals,
            from_toml,
            toml_root,
            anchor,
            |value, message| {
                findings.push(Diagnostic::new(
                    DiagnosticCode::ConfInvalidValue,
                    message,
                    to_span(value.span),
                ));
            },
        ))
    }

    /// The literal `name` is bound to, reporting each change made to it
    /// afterwards — or `None`, reported, when it is bound to something else,
    /// and `None` silently when it is not bound at all.
    fn literal(&mut self, name: &str) -> Option<&'a Value> {
        self.asked.push(name.to_string());
        if let Some(executed) = self.executed {
            return match executed.get(name)? {
                ExecutedValue::Literal(value) => Some(value),
                ExecutedValue::Unrepresentable(spelling) => {
                    self.findings.push(Diagnostic::new(
                        DiagnosticCode::ConfUnrepresentableValue,
                        format!(
                            "running `conf.py` makes `{name}` {}, which no literal spells, so rinx uses its default",
                            abbreviated(spelling)
                        ),
                        to_span(anchor(self.module, name)),
                    ));
                    None
                }
            };
        }
        let binding = self.module.binding(name)?;
        match &binding.value {
            BoundValue::Literal(value) => {
                self.report_modifications(name, &binding.modifications);
                Some(value)
            }
            BoundValue::Partial { span, .. } | BoundValue::Unread(span) => {
                self.findings.push(Diagnostic::new(
                    DiagnosticCode::ConfUnreadSetting,
                    format!("`{name}` is not a literal, so rinx uses its default"),
                    to_span(*span),
                ));
                None
            }
        }
    }

    /// Reports each change made to `name` after its binding, which the
    /// reader does not apply.
    fn report_modifications(&mut self, name: &str, modifications: &[rinx_pyconf::Span]) {
        for modification in modifications {
            self.findings.push(Diagnostic::new(
                DiagnosticCode::ConfModifiedSetting,
                format!(
                    "`{name}` is changed here by code rinx does not run, so the change is not applied"
                ),
                to_span(*modification),
            ));
        }
    }

    /// The keys of the dict `name` is bound to, whether or not their values are
    /// literals — all a setting keyed by name, as `extlinks` is, needs. An entry
    /// with unknown keys is reported, anything else as [`Self::literal`] reports
    /// it, and a literal of another kind as `expected`.
    fn dict_keys(&mut self, name: &str, expected: &str) -> Option<Vec<Value>> {
        if let Some(partial) = self.partial_dict(name) {
            self.report_unknown_keys(name, &partial, &AssumedEntries::default());
            let entries = partial.value.entries.into_iter();
            return Some(entries.map(|(key, _)| key).collect());
        }
        let value = self.literal(name)?;
        if let ValueKind::Dict(items) = &value.kind {
            return Some(items.iter().map(|(key, _)| key.clone()).collect());
        }
        self.invalid(value, format!("`{name}` must be {expected}"));
        None
    }

    fn invalid(&mut self, value: &Value, message: String) {
        self.findings.push(Diagnostic::new(
            DiagnosticCode::ConfInvalidValue,
            message,
            to_span(value.span),
        ));
    }

    fn string(&mut self, name: &str) -> Option<String> {
        let value = self.literal(name)?;
        if let Some(text) = value.as_str() {
            return Some(text.to_string());
        }
        self.invalid(value, format!("`{name}` must be a string"));
        None
    }

    /// A string setting whose empty value means none, as Sphinx's
    /// `if prolog:` reads `rst_prolog`.
    fn text(&mut self, name: &str) -> Option<String> {
        self.string(name).filter(|text| !text.is_empty())
    }

    /// The parse configuration: that of the `rinx_parser.toml`, or else what
    /// `conf.py` itself sets.
    fn parser_config(&mut self, reads_markdown: bool) -> ParserConfig {
        if let Some(config) = self.parser_config.take() {
            return config;
        }
        let myst = if reads_markdown {
            self.report_suppressed_warnings();
            self.myst_config()
        } else {
            MystConfig::default()
        };
        let defaults = ParserConfig::default();
        ParserConfig {
            smartquotes: self.boolean("smartquotes").unwrap_or(defaults.smartquotes),
            add_function_parentheses: self
                .boolean("add_function_parentheses")
                .unwrap_or(defaults.add_function_parentheses),
            myst,
            ..defaults
        }
    }

    /// The literal `name` is certain to be bound to, if there is one. Nothing is
    /// reported.
    fn known(&self, name: &str) -> Option<&'a Value> {
        if let Some(executed) = self.executed {
            return match executed.get(name)? {
                ExecutedValue::Literal(value) => Some(value),
                ExecutedValue::Unrepresentable(_) => None,
            };
        }
        let binding = self.module.binding(name)?;
        match &binding.value {
            BoundValue::Literal(value) if binding.modifications.is_empty() => Some(value),
            _ => None,
        }
    }

    /// Reports what a project with MyST-NB does not get: its pages are read, but
    /// not its notebooks.
    fn report_notebooks(&mut self) {
        let name = |value: &&Value| value.as_str() == Some(MYST_NB);
        let extensions = known_items(self.module, self.executed, "extensions").unwrap_or_default();
        if let Some(extension) = extensions.values.iter().find(name) {
            let message = format!(
                "rinx reads the pages of `{MYST_NB}` as MyST Markdown, but runs no code cells \
                 and reads no notebooks (`{NOTEBOOK_SUFFIX}`)"
            );
            self.invalid(extension, message);
        }
    }

    /// Reports the warnings of MyST-Parser that `conf.py` suppresses by their
    /// names there.
    fn report_suppressed_warnings(&mut self) {
        let suppressed = known_items(self.module, self.executed, SUPPRESSED_WARNINGS);
        for item in &suppressed.unwrap_or_default().values {
            if let Some(name) = item.as_str().filter(|name| is_myst_warning(name)) {
                let message = format!(
                    "`{SUPPRESSED_WARNINGS}` names `{name}`, which rinx does not have; a comment \
                     `% noqa: code` above a block suppresses its diagnostics"
                );
                self.invalid(item, message);
            }
        }
    }

    /// The display that `name` is bound to where not all of it is a literal, or
    /// `None` for anything else, of which nothing is reported. Changes made to it
    /// afterwards are.
    fn partial(&mut self, name: &str) -> Option<PartialSetting> {
        let partial = if let Some(executed) = self.executed {
            let ExecutedValue::Unrepresentable(spelling) = executed.get(name)? else {
                return None;
            };
            let place = anchor(self.module, name);
            PartialSetting {
                value: anchored_partial(&executed_partial(spelling)?, place),
                place,
                code: DiagnosticCode::ConfUnrepresentableValue,
            }
        } else {
            let binding = self.module.binding(name)?;
            let BoundValue::Partial { value, span } = &binding.value else {
                return None;
            };
            self.report_modifications(name, &binding.modifications);
            PartialSetting {
                value: value.clone(),
                place: *span,
                code: DiagnosticCode::ConfUnreadSetting,
            }
        };
        self.asked.push(name.to_string());
        Some(partial)
    }

    /// The same where it is a dict, and nothing is reported of any other.
    fn partial_dict(&mut self, name: &str) -> Option<PartialSetting<PartialDict>> {
        if !self.is_partial_dict(name) {
            return None;
        }
        let PartialSetting { value, place, code } = self.partial(name)?;
        match value {
            PartialValue::Dict(value) => Some(PartialSetting { value, place, code }),
            PartialValue::Sequence(_) => None,
        }
    }

    /// Whether `name` is bound to a dict not all of which is a literal.
    fn is_partial_dict(&self, name: &str) -> bool {
        if let Some(executed) = self.executed {
            return matches!(
                executed.get(name),
                Some(ExecutedValue::Unrepresentable(spelling))
                    if matches!(executed_partial(spelling), Some(PartialValue::Dict(_)))
            );
        }
        let value = self.module.binding(name).map(|binding| &binding.value);
        matches!(
            value,
            Some(BoundValue::Partial {
                value: PartialValue::Dict(_),
                ..
            })
        )
    }

    /// The literal `name` is bound to, as [`Self::literal`] has it, or of a display
    /// not all of which is one the parts that are, along with what `assumed` has for
    /// the others, which are reported.
    fn readable(&mut self, name: &str, assumed: &AssumedEntries) -> Option<Cow<'a, Value>> {
        if WHOLE_SETTINGS.contains(&name) {
            return self.literal(name).map(Cow::Borrowed);
        }
        let Some(PartialSetting { value, place, code }) = self.partial(name) else {
            return self.literal(name).map(Cow::Borrowed);
        };
        let kind = match value {
            PartialValue::Dict(value) => {
                let dict = PartialSetting { value, place, code };
                ValueKind::Dict(self.readable_entries(name, &dict, assumed))
            }
            PartialValue::Sequence(value) => {
                let kind = value.kind;
                let sequence = PartialSetting { value, place, code };
                let items = self.readable_items(name, sequence, assumed);
                match kind {
                    SequenceKind::List => ValueKind::List(items),
                    SequenceKind::Tuple => ValueKind::Tuple(items),
                    SequenceKind::Set => ValueKind::Set(items),
                }
            }
        };
        Some(Cow::Owned(Value { kind, span: place }))
    }

    /// The entries of `partial`, the dict `name` is bound to, that are literals, and
    /// those that `assumed` has. The others are reported.
    fn readable_entries(
        &mut self,
        name: &str,
        partial: &PartialSetting<PartialDict>,
        assumed: &AssumedEntries,
    ) -> Vec<(Value, Value)> {
        let takes_dicts = assumed.dicts_within == DictsWithin::Values;
        let (nothing, shown_nothing) = if takes_dicts {
            (ValueKind::Dict(Vec::new()), "{}")
        } else {
            (ValueKind::None, "None")
        };
        let nothing = |span| Value {
            kind: nothing.clone(),
            span,
        };
        let mut entries = Vec::new();
        for (key, value) in &partial.value.entries {
            if let EntryValue::Literal(value) = value {
                entries.push((key.clone(), value.clone()));
                continue;
            }
            if let EntryValue::Partial(PartialValue::Dict(dict)) = value
                && takes_dicts
            {
                let value = self.known_part(name, dict, key.span, partial.code);
                entries.push((key.clone(), value));
                continue;
            }
            let shown = key.as_str().map(|key| format!("the value of `{key}`"));
            let shown = shown.unwrap_or_else(|| "this value".to_string());
            let outcome = if key.as_str().is_some_and(|key| assumed.has(key)) {
                entries.push((key.clone(), nothing(key.span)));
                format!("takes it for `{shown_nothing}`")
            } else {
                "leaves this entry out".to_string()
            };
            self.findings.push(Diagnostic::new(
                partial.code,
                format!("rinx cannot read {shown} in `{name}`, so it {outcome}"),
                to_span(key.span),
            ));
        }
        if !partial.value.unknown.is_empty() {
            for default in &assumed.defaults {
                let is_default = |key: &Value| key.as_str() == Some(default);
                if !(partial.value.entries.iter()).any(|(key, _)| is_default(key)) {
                    let key = Value {
                        kind: ValueKind::Str(default.clone()),
                        span: partial.place,
                    };
                    entries.push((key, nothing(partial.place)));
                }
            }
        }
        self.report_unknown_keys(name, partial, assumed);
        entries
    }

    /// `dict`, which is at `place` within the setting `name`, with those of its
    /// entries that are literals. The others are reported as `code`. A list or dict
    /// among them that is known in part is left out as a whole: a field with some of
    /// its allowed values would call the others wrong.
    fn known_part(
        &mut self,
        name: &str,
        dict: &PartialDict,
        place: PySpan,
        code: DiagnosticCode,
    ) -> Value {
        let dict = PartialSetting {
            value: dict.clone(),
            place,
            code,
        };
        let entries = self.readable_entries(name, &dict, &AssumedEntries::default());
        Value {
            kind: ValueKind::Dict(entries),
            span: place,
        }
    }

    /// The items of `partial`, the list, tuple or set `name` is bound to, that are
    /// literals, and those of `assumed` that are not among them. The others are
    /// reported.
    fn readable_items(
        &mut self,
        name: &str,
        partial: PartialSetting<PartialSequence>,
        assumed: &AssumedEntries,
    ) -> Vec<Value> {
        let mut items = Vec::new();
        for item in partial.value.items {
            let (what, place) = match item {
                SequenceItem::One {
                    value: EntryValue::Literal(value),
                    ..
                } => {
                    items.push(value);
                    continue;
                }
                SequenceItem::One {
                    value: EntryValue::Partial(PartialValue::Dict(dict)),
                    span,
                } if assumed.dicts_within.takes_item(&dict) => {
                    items.push(self.known_part(name, &dict, span, partial.code));
                    continue;
                }
                SequenceItem::One { span, .. } => ("read this item of", span),
                SequenceItem::Unknown(span) => ("tell which items this adds to", span),
            };
            self.findings.push(Diagnostic::new(
                partial.code,
                format!("rinx cannot {what} `{name}`, so it {}", assumed.outcome()),
                to_span(place),
            ));
        }
        for default in &assumed.defaults {
            if !items.iter().any(|item| item.as_str() == Some(default)) {
                items.push(Value {
                    kind: ValueKind::Str(default.clone()),
                    span: partial.place,
                });
            }
        }
        items
    }

    /// Reports each entry of `partial`, the dict `name` is bound to, whose keys
    /// are not known, and for which `assumed` has some.
    fn report_unknown_keys(
        &mut self,
        name: &str,
        partial: &PartialSetting<PartialDict>,
        assumed: &AssumedEntries,
    ) {
        for place in &partial.value.unknown {
            self.findings.push(Diagnostic::new(
                partial.code,
                format!(
                    "rinx cannot tell what this adds to `{name}` or replaces in it, so it {}",
                    assumed.outcome()
                ),
                to_span(*place),
            ));
        }
    }

    /// `myst_substitutions` where it is a dict not all of which is a literal: what
    /// could be read, and what is known of the rest, which is reported. `None` for
    /// anything else, of which nothing is reported.
    fn partial_substitutions(&mut self) -> Option<(MystSetting<PySpan>, UnreadValues)> {
        let PartialSetting { value, place, code } = self.partial_dict(MYST_SUBSTITUTIONS)?;
        let (value, unread, parts) = readable_substitutions(&value, self.executed.is_some());
        let findings = parts
            .iter()
            .map(|part| Diagnostic::new(code, part.message(), to_span(part.place())));
        self.findings.extend(findings);
        Some((MystSetting { value, place }, unread))
    }

    /// Whether `conf.py` may give `name`, a dict, entries besides those that its
    /// display has.
    fn may_have_more(&self, name: &str) -> bool {
        if let Some(executed) = self.executed {
            return match executed.get(name) {
                Some(ExecutedValue::Unrepresentable(spelling)) => {
                    executed_partial(spelling).is_none()
                }
                Some(ExecutedValue::Literal(_)) | None => false,
            };
        }
        let error = self.module.error.as_ref().map(|error| error.span);
        let hiding = || self.module.wildcard_imports.iter().copied().chain(error);
        self.module.binding(name).map_or_else(
            || hiding().next().is_some(),
            |binding| {
                matches!(binding.value, BoundValue::Unread(_))
                    || !binding.modifications.is_empty()
                    // An import replaces only what stands above it.
                    || hiding().any(|span| span.start > binding.target.start)
            },
        )
    }

    /// Whether the project's Markdown is read: MyST-Parser, or MyST-NB, is among
    /// `extensions`, or may be, since they could not all be read, and
    /// `source_suffix` names its format, which nothing else reads.
    fn reads_markdown(&self, extensions: &[String]) -> bool {
        let mut extensions = extensions.iter();
        if extensions.any(|name| MARKDOWN_EXTENSIONS.contains(&name.as_str())) {
            return true;
        }
        if self.executed.is_some() || lists_all_extensions(self.module) {
            return false;
        }
        let is_markdown = |parser: &Value| {
            let name = parser.as_str();
            name.is_some_and(|name| MARKDOWN_FILETYPES.contains(&name))
        };
        match self.module.binding("source_suffix").map(|it| &it.value) {
            Some(BoundValue::Partial {
                value: PartialValue::Dict(dict),
                ..
            }) => dict.entries.iter().any(
                |(_, parser)| matches!(parser, EntryValue::Literal(parser) if is_markdown(parser)),
            ),
            Some(BoundValue::Literal(value)) => match &value.kind {
                ValueKind::Dict(suffixes) => suffixes.iter().any(|(_, parser)| is_markdown(parser)),
                _ => false,
            },
            _ => false,
        }
    }

    /// How Markdown is read by what `conf.py` says in its `myst_*` settings.
    /// Each one that is refused or wrong is a finding.
    fn myst_config(&mut self) -> MystConfig {
        let mut settings = Vec::new();
        let mut unread_substitutions = UnreadValues::default();
        let schemes = AssumedEntries {
            defaults: MystConfig::default()
                .url_schemes
                .names()
                .map(str::to_string)
                .collect(),
            keeps_every_key: true,
            ..AssumedEntries::default()
        };
        for name in myst_setting_names() {
            let conf_name = conf_name(name);
            let assumed = if name == "url_schemes" {
                &schemes
            } else {
                &AssumedEntries::default()
            };
            if conf_name == MYST_SUBSTITUTIONS
                && let Some((setting, unread)) = self.partial_substitutions()
            {
                settings.push((name, setting.place, setting));
                unread_substitutions = unread;
            } else if let Some(value) = self.readable(&conf_name, assumed) {
                settings.push((name, anchor(self.module, &conf_name), myst_setting(&value)));
            }
        }
        for name in refused_myst_setting_names() {
            let conf_name = conf_name(name);
            let is_set = match self.executed {
                Some(executed) => executed.contains_key(&conf_name),
                None => self.module.binding(&conf_name).is_some(),
            };
            let is_default = self.known(&conf_name).is_some_and(|value| {
                let value = myst_setting(value).value;
                is_refused_myst_default(name, &value)
            });
            if is_set && !is_default {
                // Whatever its value, which need not be a literal.
                let place = anchor(self.module, &conf_name);
                let value = MystSettingValue::Other;
                settings.push((name, place, MystSetting { value, place }));
            }
        }
        unread_substitutions.may_have_more |= self.may_have_more(MYST_SUBSTITUTIONS);
        let (mut config, faults) = read_myst_settings(settings.into_iter());
        config.unread_substitutions = unread_substitutions;
        for fault in faults {
            self.findings.push(Diagnostic::new(
                DiagnosticCode::ConfInvalidValue,
                fault.message(MYST_PREFIX),
                to_span(fault.place),
            ));
        }
        config
    }

    fn boolean(&mut self, name: &str) -> Option<bool> {
        let value = self.literal(name)?;
        if let ValueKind::Bool(flag) = value.kind {
            return Some(flag);
        }
        self.invalid(value, format!("`{name}` must be `True` or `False`"));
        None
    }

    fn count(&mut self, name: &str) -> Option<usize> {
        let value = self.literal(name)?;
        if let ValueKind::Int(number) = value.kind
            && let Ok(count) = usize::try_from(number)
        {
            return Some(count);
        }
        self.invalid(value, format!("`{name}` must be a whole number, 0 or more"));
        None
    }

    fn uses_intersphinx(&self, extensions: &[String]) -> bool {
        self.uses_extension(extensions, &[INTERSPHINX], &["intersphinx_mapping"])
    }

    /// What `intersphinx_disabled_reftypes` leaves — read under the same
    /// condition as the mapping.
    fn unprefixed_types(&mut self, extensions: &[String]) -> UnprefixedTypes {
        if !self.uses_intersphinx(extensions) {
            return UnprefixedTypes::default();
        }
        let name = "intersphinx_disabled_reftypes";
        let disabled = self
            .readable(name, &AssumedEntries::default())
            .and_then(|value| {
                let mut value = value.into_owned();
                // Sphinx takes a set here as well.
                if let ValueKind::Set(items) = value.kind {
                    value.kind = ValueKind::List(items);
                }
                self.strings_in(&value, name)
            });
        match disabled {
            Some(disabled) => UnprefixedTypes::not_disabled(&disabled),
            None => UnprefixedTypes::not_disabled(DEFAULT_DISABLED_REFTYPES),
        }
    }

    /// `intersphinx_mapping` and `intersphinx_cache_limit` — read only when the
    /// project uses intersphinx, as Sphinx ignores them otherwise.
    fn intersphinx(&mut self, extensions: &[String]) -> IntersphinxSettings {
        if !self.uses_intersphinx(extensions) {
            return IntersphinxSettings::default();
        }
        let entries = match self.readable("intersphinx_mapping", &AssumedEntries::default()) {
            Some(mapping) => {
                let findings = &mut self.findings;
                read_mapping(
                    &mapping,
                    |value| to_span(value.span),
                    |value, message| {
                        findings.push(Diagnostic::new(
                            DiagnosticCode::ConfInvalidValue,
                            message,
                            to_span(value.span),
                        ));
                    },
                )
            }
            None => Vec::new(),
        };
        IntersphinxSettings {
            entries,
            cache_limit_days: self
                .whole_number("intersphinx_cache_limit")
                .unwrap_or(DEFAULT_CACHE_LIMIT_DAYS),
        }
    }

    /// The role names `extlinks` defines, its keys — read only when the project
    /// uses the extension, as Sphinx ignores it otherwise.
    /// In lower case, as docutils registers a role.
    /// What each links to is not read, so a value that is no literal, as
    /// the `SOURCE_URI` of `CPython`'s is, costs nothing: the roles are only told
    /// apart from mistakes.
    fn extlinks(&mut self, extensions: &[String]) -> BTreeSet<String> {
        if !self.uses_extension(extensions, &[EXTLINKS_EXTENSION], &[EXTLINKS]) {
            return BTreeSet::new();
        }
        let Some(keys) = self.dict_keys(EXTLINKS, "a dict from a role name to `(url, caption)`")
        else {
            return BTreeSet::new();
        };
        let mut names = BTreeSet::new();
        for key in &keys {
            match key.as_str() {
                Some(name) => {
                    names.insert(name.to_lowercase());
                }
                None => self.invalid(
                    key,
                    "an `extlinks` key must be a string naming the role; this entry is left out"
                        .to_string(),
                ),
            }
        }
        names
    }

    fn whole_number(&mut self, name: &str) -> Option<i64> {
        let value = self.literal(name)?;
        if let ValueKind::Int(number) = value.kind {
            return Some(number);
        }
        self.invalid(value, format!("`{name}` must be a whole number"));
        None
    }

    /// The strings of the list or tuple `name` is bound to, each other
    /// element reported and left out.
    fn strings(&mut self, name: &str) -> Option<Vec<String>> {
        self.strings_or(name, &AssumedEntries::default())
    }

    /// The same, with what `assumed` has where an item cannot be read.
    fn strings_or(&mut self, name: &str, assumed: &AssumedEntries) -> Option<Vec<String>> {
        let value = self.readable(name, assumed)?;
        self.strings_in(&value, name)
    }

    /// The strings of `value`, the list or tuple `name` is bound to.
    fn strings_in(&mut self, value: &Value, name: &str) -> Option<Vec<String>> {
        let Some(items) = value.as_sequence() else {
            self.invalid(value, format!("`{name}` must be a list of strings"));
            return None;
        };
        let mut strings = Vec::new();
        for item in items {
            match item.as_str() {
                Some(text) => strings.push(text.to_string()),
                None => self.invalid(
                    item,
                    format!("`{name}` must hold strings only; this entry is left out"),
                ),
            }
        }
        Some(strings)
    }

    /// `source_suffix`, `reads_markdown` being whether the project uses
    /// MyST-Parser.
    fn source_suffixes(&mut self, reads_markdown: bool) -> Vec<SourceSuffix> {
        // The one of Markdown is added where it is not named.
        let assumed = AssumedEntries {
            defaults: vec![SourceFormat::Rst.suffix().to_string()],
            ..AssumedEntries::default()
        };
        let suffixes = self.readable("source_suffix", &assumed);
        let suffixes = suffixes.and_then(|value| {
            // Of one that says nothing for certain, the default is as good.
            let is_unread = matches!(&value, Cow::Owned(Value { kind: ValueKind::Dict(entries), .. })
                if entries.is_empty());
            if is_unread {
                return None;
            }
            read_source_suffixes(&value, reads_markdown, &mut |value, message| {
                self.invalid(value, message);
            })
        });
        suffixes.unwrap_or_else(|| default_suffixes(reads_markdown))
    }

    /// What Sphinx's `Environment.find_files` leaves out: `exclude_patterns`,
    /// plus `templates_path` and the HTML builder's asset paths, all read as
    /// patterns — and lets in: `include_patterns`.
    fn exclusion(&mut self) -> Exclusion {
        let mut excluded = Vec::new();
        for name in [
            "exclude_patterns",
            "templates_path",
            "html_static_path",
            "html_extra_path",
        ] {
            excluded.extend(self.strings(name).unwrap_or_default());
        }
        // Of a file that may be a document, a link to it must not be called wrong.
        let everything = AssumedEntries {
            defaults: vec![INCLUDE_EVERYTHING.to_string()],
            ..AssumedEntries::default()
        };
        let included = self
            .strings_or("include_patterns", &everything)
            .unwrap_or(everything.defaults);
        Exclusion::sphinx(&excluded, &included)
    }

    /// `primary_domain`, one of the two domains rinx can make the default.
    fn primary_domain(&mut self) -> Domain {
        let default = ParseSettings::default().domain;
        let Some(value) = self.literal("primary_domain") else {
            return default;
        };
        match &value.kind {
            ValueKind::Str(name) if name == "py" || name == "c" => name.parse().unwrap_or(default),
            ValueKind::Str(name) => {
                self.invalid(
                    value,
                    format!("rinx has no `{name}` domain to make the default, so `py` is used"),
                );
                default
            }
            ValueKind::None => {
                self.invalid(
                    value,
                    "rinx always has a default domain, so `py` is used".to_string(),
                );
                default
            }
            _ => {
                self.invalid(value, "`primary_domain` must be a string".to_string());
                default
            }
        }
    }

    /// `default_role`, which must name a role rinx knows under `domain`.
    fn default_role(&mut self, domain: Domain) -> DefaultRole {
        let default = ParseSettings::default().default_role;
        let Some(value) = self.literal("default_role") else {
            return default;
        };
        match &value.kind {
            ValueKind::None => default,
            ValueKind::Str(name) => {
                let ctx = ParseCtx::new(domain, &RejectParseFiles);
                DefaultRole::parse(name, &ctx).unwrap_or_else(|_| {
                    self.invalid(
                        value,
                        format!("`default_role` names no role rinx knows: `{name}`"),
                    );
                    default
                })
            }
            _ => {
                self.invalid(
                    value,
                    "`default_role` must be a string or `None`".to_string(),
                );
                default
            }
        }
    }

    /// `language`, whose `None` Sphinx takes for its default: its quickstart
    /// used to write that.
    fn language(&mut self) -> Option<SiteLanguage> {
        let value = self.literal("language")?;
        if value.kind == ValueKind::None {
            return None;
        }
        let Some(code) = value.as_str() else {
            self.invalid(value, "`language` must be a string".to_string());
            return None;
        };
        match SiteLanguage::parse(code) {
            Ok(language) => Some(language),
            Err(error) => {
                self.invalid(value, format!("`language` is not a language: {error}"));
                None
            }
        }
    }

    fn highlight_language(&mut self) -> Option<ResolvedLanguage> {
        let value = self.literal("highlight_language")?;
        let Some(name) = value.as_str() else {
            self.invalid(value, "`highlight_language` must be a string".to_string());
            return None;
        };
        match ResolvedLanguage::parse(name) {
            Ok(language) => Some(language),
            Err(error) => {
                self.invalid(
                    value,
                    format!("`highlight_language` is not a language: {error}"),
                );
                None
            }
        }
    }
}

/// The longest `repr` a finding quotes whole.
const QUOTED_SPELLING: usize = 60;

/// `spelling`, quoted, cut short when long.
fn abbreviated(spelling: &str) -> String {
    if spelling.chars().count() <= QUOTED_SPELLING {
        return format!("`{spelling}`");
    }
    let start: String = spelling.chars().take(QUOTED_SPELLING).collect();
    format!("`{start}…`")
}

/// `span` as a diagnostic's span: the same lines and character columns.
pub(super) fn to_span(span: rinx_pyconf::Span) -> Span {
    let point = |position: rinx_pyconf::Position| {
        Position::new(
            u32::try_from(position.line).unwrap_or(u32::MAX),
            u32::try_from(position.column).unwrap_or(u32::MAX),
        )
    };
    Span::new(point(span.start), point(span.end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rinx_ast::Domain;

    /// The codes `text` is reported with, each with its line.
    fn findings(text: &str) -> Vec<(&'static str, u32)> {
        read_sphinx_conf(text)
            .findings
            .iter()
            .map(|finding| {
                (
                    finding.code.as_str(),
                    finding.span.map_or(0, |span| span.start.line),
                )
            })
            .collect()
    }

    fn settings(text: &str) -> ProjectSettings {
        read_sphinx_conf(text).settings
    }

    fn considers(settings: &ProjectSettings, file: &str) -> bool {
        settings.exclusion.considers_file(file)
    }

    #[test]
    fn test_read_sphinx_conf_defaults_every_setting_sphinx_defaults() {
        // When
        let settings = settings("project = 'P'\n");

        // Then
        assert_eq!(settings.root_doc, "index");
        assert_eq!(suffixes(&settings), [(".rst", false)]);
        assert_eq!(settings.parse, ParseSettings::default());
        assert!(!settings.numfig);
        assert_eq!(settings.highlight_language, ResolvedLanguage::default());
        assert!(settings.search, "Sphinx always writes a search page");
        assert!(considers(&settings, "guide.rst"));
        assert!(settings.exclusion.excludes_directory("a/_sources"));
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_root_document_under_either_name() {
        // When / Then
        assert_eq!(settings("root_doc = 'contents'\n").root_doc, "contents");
        assert_eq!(settings("master_doc = 'contents'\n").root_doc, "contents");
        assert_eq!(
            settings("master_doc = 'old'\nroot_doc = 'new'\n").root_doc,
            "new"
        );
    }

    /// The suffixes of `settings` for documents, a Markdown one marked.
    fn suffixes(settings: &ProjectSettings) -> Vec<(&str, bool)> {
        let suffixes = settings.source_suffixes.iter();
        suffixes
            .map(|it| (it.suffix.as_str(), it.format == SourceFormat::Markdown))
            .collect()
    }

    #[test]
    fn test_read_sphinx_conf_reads_markdown_with_myst_parser_alone() {
        // Given
        let set = "source_suffix = {\n    '.txt': None,\n    '.md': 'markdown',\n}\n";
        let with = "extensions = ['myst_parser']\n";

        // When / Then
        assert_eq!(suffixes(&settings("")), [(".rst", false)]);
        assert_eq!(suffixes(&settings(with)), [(".rst", false), (".md", true)]);
        assert_eq!(
            suffixes(&settings(&format!("{with}{set}"))),
            [(".txt", false), (".md", true)]
        );
        assert_eq!(suffixes(&settings(set)), [(".txt", false)]);
        assert_eq!(findings(set), [("conf.invalid-value", 3)]);
    }

    #[test]
    fn test_read_sphinx_conf_keeps_the_default_for_suffixes_of_the_wrong_kind() {
        // Given
        let text = "source_suffix = 3\n";

        // When / Then
        assert_eq!(findings(text), [("conf.invalid-value", 1)]);
        assert_eq!(suffixes(&settings(text)), [(".rst", false)]);
    }

    #[test]
    fn test_read_sphinx_conf_excludes_patterns_and_the_implicit_paths() {
        // Given
        let settings = settings(
            "exclude_patterns = ['_build', 'drafts/*']\ntemplates_path = ['_templates']\nhtml_static_path = ['_static']\nhtml_extra_path = ['extra']\n",
        );

        // When / Then
        assert!(settings.exclusion.excludes_directory("_build"));
        assert!(!considers(&settings, "drafts/a.rst"));
        assert!(settings.exclusion.excludes_directory("_templates"));
        assert!(settings.exclusion.excludes_directory("_static"));
        assert!(settings.exclusion.excludes_directory("extra"));
        assert!(considers(&settings, "guide.rst"));
    }

    #[test]
    fn test_read_sphinx_conf_includes_only_the_include_patterns() {
        // When
        let settings = settings("include_patterns = ['guide/**']\n");

        // Then
        assert!(considers(&settings, "guide/a.rst"));
        assert!(!considers(&settings, "other.rst"));
    }

    #[test]
    fn test_read_sphinx_conf_keeps_a_modified_literal_and_reports_the_change() {
        // Given — the shape of CPython's `Doc/conf.py`
        let text = "exclude_patterns = ['includes/*.rst']\nvenvdir = os.getenv('VENVDIR')\nif venvdir is not None:\n    exclude_patterns.append(venvdir + '/*')\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert!(!considers(&reading.settings, "includes/a.rst"));
        assert_eq!(findings(text), [("conf.modified-setting", 4)]);
        assert!(reading.findings[0].message.contains("`exclude_patterns`"));
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_computed_setting_and_keeps_its_default() {
        // Given
        let text = "import os\nroot_doc = os.getenv('ROOT')\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert_eq!(reading.settings.root_doc, "index");
        assert_eq!(findings(text), [("conf.unread-setting", 2)]);
    }

    #[test]
    fn test_read_sphinx_conf_does_not_report_settings_it_does_not_read() {
        // When / Then
        assert!(
            findings("import os\nhtml_theme = os.getenv('T')\nnitpick_ignore += ['x']\n")
                .is_empty()
        );
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_declared_extensions() {
        // Given
        let text = "extensions = ['sphinx.ext.autodoc', 'my_ext']\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then — what the table models is not named as unmodelled
        assert_eq!(
            reading.settings.strictness.unmodelled_extensions(),
            ["my_ext"]
        );
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_intersphinx_settings_of_a_project_declaring_it() {
        // Given
        let text = "extensions = ['sphinx.ext.intersphinx']\nintersphinx_mapping = {'python': ('https://docs.python.org/3', None)}\nintersphinx_cache_limit = -1\n";

        // When
        let settings = settings(text);

        // Then
        assert_eq!(settings.intersphinx.entries.len(), 1);
        assert_eq!(settings.intersphinx.entries[0].name.as_str(), "python");
        assert_eq!(settings.intersphinx.cache_limit_days, -1);
        assert!(findings(text).is_empty());
    }

    /// Whether `settings` read an unknown role named `name` as one
    /// `extlinks` defines.
    fn extlinks_defines(settings: &ProjectSettings, name: &str) -> bool {
        let diagnostic = Diagnostic::new(
            DiagnosticCode::InterpretedUnknownRole,
            format!("unknown interpreted text role '{name}'"),
            Span::new(Position::new(1, 1), Position::new(1, 2)),
        )
        .about(rinx_ast::DiagnosticSubject::Role(name.to_string()));
        settings.strictness.judge(&diagnostic).severity
            == lsp_types::DiagnosticSeverity::INFORMATION
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_roles_extlinks_defines() {
        // Given — CPython's, one of whose values names a variable
        let text = "extensions = ['sphinx.ext.extlinks']
extlinks = {
    'pypi': ('https://pypi.org/project/%s/', '%s'),
    'source': (SOURCE_URI, '%s'),
}
";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert_eq!(findings(text), []);
        assert!(extlinks_defines(&reading.settings, "pypi"));
        assert!(extlinks_defines(&reading.settings, "source"));
        assert!(!extlinks_defines(&reading.settings, "gh"));
    }

    #[test]
    fn test_read_sphinx_conf_ignores_extlinks_without_the_extension() {
        // Given
        let text = "extlinks = {'pypi': ('https://pypi.org/project/%s/', '%s')}
";

        // When / Then
        assert!(!extlinks_defines(&settings(text), "pypi"));
    }

    #[test]
    fn test_read_sphinx_conf_reports_extlinks_of_the_wrong_kind() {
        // Given
        let text = "extensions = ['sphinx.ext.extlinks']
extlinks = ['pypi']
x = 1
extlinks2 = 0
";
        let keyed = "extensions = ['sphinx.ext.extlinks']
extlinks = {1: ('u', 'c'), 'pypi': ('u', 'c')}
";

        // When / Then
        assert_eq!(findings(text), [("conf.invalid-value", 2)]);
        assert_eq!(findings(keyed), [("conf.invalid-value", 2)]);
        assert!(extlinks_defines(&settings(keyed), "pypi"));
    }

    #[test]
    fn test_read_sphinx_conf_allows_the_types_intersphinx_does_not_disable() {
        // Given
        let allowed = |setting: &str| {
            let extensions = "extensions = ['sphinx.ext.intersphinx']";
            let types = settings(&format!("{extensions}\n{setting}\n")).unprefixed_types;
            ["std:doc", "std:label", "py:class"].map(|it| types.allows(it))
        };

        // When / Then
        assert_eq!(allowed(""), [false, true, true]);
        assert_eq!(
            allowed("intersphinx_disabled_reftypes = []"),
            [true, true, true]
        );
        assert_eq!(
            allowed("intersphinx_disabled_reftypes = ['py:*', 'std:label']"),
            [true, false, false]
        );
        assert_eq!(
            allowed("intersphinx_disabled_reftypes = {'*'}"),
            [false, false, false]
        );
        // What it says cannot be read, so Sphinx's default is assumed.
        assert_eq!(
            allowed("intersphinx_disabled_reftypes = types()"),
            [false, true, true]
        );
    }

    #[test]
    fn test_read_sphinx_conf_ignores_intersphinx_settings_without_the_extension() {
        // Given — Sphinx ignores the mapping when the extension is not loaded
        let text = "intersphinx_mapping = {'python': ('https://docs.python.org/3', None)}\nintersphinx_cache_limit = 'x'\n";

        // When / Then
        assert!(settings(text).intersphinx.entries.is_empty());
        assert!(findings(text).is_empty());
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_malformed_intersphinx_entry_where_it_is_written() {
        // Given
        let text = "extensions = ['sphinx.ext.intersphinx']\nintersphinx_mapping = {\n    'ok': ('https://ok.org', None),\n    'https://old.org': None,\n}\nintersphinx_cache_limit = 1.5\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert_eq!(reading.settings.intersphinx.entries.len(), 1);
        assert_eq!(reading.settings.intersphinx.entries[0].span.start.line, 3);
        assert_eq!(reading.settings.intersphinx.cache_limit_days, 5);
        assert_eq!(
            findings(text),
            [("conf.invalid-value", 4), ("conf.invalid-value", 6)]
        );
    }

    #[test]
    fn test_read_sphinx_conf_declares_no_extensions_by_default() {
        // When
        let reading = read_sphinx_conf("project = 'x'\n");

        // Then
        assert_eq!(reading.settings.strictness, Strictness::default());
    }

    #[test]
    fn test_read_sphinx_conf_reports_values_of_the_wrong_kind() {
        // When / Then
        assert_eq!(findings("root_doc = 1\n"), [("conf.invalid-value", 1)]);
        assert_eq!(findings("numfig = 'yes'\n"), [("conf.invalid-value", 1)]);
        assert_eq!(
            findings("numfig_secnum_depth = -1\n"),
            [("conf.invalid-value", 1)]
        );
        assert_eq!(
            findings("exclude_patterns = 'x'\n"),
            [("conf.invalid-value", 1)]
        );
        assert_eq!(
            findings("exclude_patterns = ['a', 2]\n"),
            [("conf.invalid-value", 1)]
        );
        assert_eq!(
            findings("highlight_language = 3\n"),
            [("conf.invalid-value", 1)]
        );
        assert_eq!(
            findings("highlight_language = ''\n"),
            [("conf.invalid-value", 1)]
        );
        assert_eq!(findings("default_role = 3\n"), [("conf.invalid-value", 1)]);
        assert_eq!(
            findings("primary_domain = 3\n"),
            [("conf.invalid-value", 1)]
        );
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_rendering_settings() {
        // When
        let settings =
            settings("numfig = True\nnumfig_secnum_depth = 2\nhighlight_language = 'python3'\n");

        // Then
        assert!(settings.numfig);
        assert_eq!(settings.numfig_secnum_depth, 2);
        assert_ne!(settings.highlight_language, ResolvedLanguage::default());
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_language() {
        // When / Then
        assert_eq!(settings("language = 'zh_CN'\n").language.as_str(), "zh-CN");
        assert_eq!(settings("").language.as_str(), "en");
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_language_it_cannot_use() {
        // When / Then — `None` is what Sphinx's quickstart used to write
        assert_eq!(
            findings("language = 'german'\n"),
            [("conf.invalid-value", 1)]
        );
        assert_eq!(findings("language = 3\n"), [("conf.invalid-value", 1)]);
        assert_eq!(findings("language = None\n"), []);
    }

    #[test]
    fn test_read_sphinx_conf_reads_smartquotes() {
        // When / Then
        let smartquotes = |text| settings(text).parse.config.smartquotes;
        assert!(smartquotes(""));
        assert!(!smartquotes("smartquotes = False\n"));
        assert_eq!(
            findings("smartquotes = 'no'\n"),
            [("conf.invalid-value", 1)]
        );
    }

    #[test]
    fn test_read_sphinx_conf_reads_add_function_parentheses() {
        // When / Then
        let added = |text| settings(text).parse.config.add_function_parentheses;
        assert!(added(""));
        assert!(!added("add_function_parentheses = False\n"));
        assert_eq!(
            findings("add_function_parentheses = 'no'\n"),
            [("conf.invalid-value", 1)]
        );
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_primary_domain() {
        // When / Then
        assert_eq!(settings("primary_domain = 'c'\n").parse.domain, Domain::C);
        assert_eq!(settings("primary_domain = 'py'\n").parse.domain, Domain::Py);
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_domain_it_cannot_make_the_default() {
        // When / Then
        for text in [
            "primary_domain = 'cpp'\n",
            "primary_domain = None\n",
            "primary_domain = 'std'\n",
        ] {
            assert_eq!(settings(text).parse.domain, Domain::Py, "{text}");
            assert_eq!(findings(text), [("conf.invalid-value", 1)], "{text}");
        }
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_default_role_under_the_primary_domain() {
        // When
        let role = settings("primary_domain = 'c'\ndefault_role = 'func'\n")
            .parse
            .default_role;

        // Then
        assert_ne!(role, DefaultRole::TITLE_REFERENCE);
        assert_eq!(
            settings("default_role = None\n").parse.default_role,
            DefaultRole::TITLE_REFERENCE
        );
        assert_ne!(
            settings("default_role = 'any'\n").parse.default_role,
            DefaultRole::TITLE_REFERENCE
        );
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_default_role_rinx_does_not_know() {
        // Given
        let text = "default_role = 'nonsense'\n";

        // When / Then
        assert_eq!(
            settings(text).parse.default_role,
            DefaultRole::TITLE_REFERENCE
        );
        assert_eq!(findings(text), [("conf.invalid-value", 1)]);
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_wildcard_import_and_a_syntax_error_in_order() {
        // Given
        let text = "from base import *\nroot_doc = 'a'\nbroken = (\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert_eq!(reading.settings.root_doc, "a");
        assert_eq!(
            findings(text),
            [("conf.wildcard-import", 1), ("conf.syntax-error", 3)]
        );
    }

    #[test]
    fn test_read_sphinx_conf_reads_the_prolog_and_the_epilog() {
        // When
        let parse = settings(
            "rst_prolog = '.. |a| replace:: A'\nrst_epilog = '''\n.. _b: https://b\n'''\n",
        )
        .parse;

        // Then
        assert_eq!(
            parse.prolog.as_ref().map(|splice| splice.text.as_str()),
            Some(".. |a| replace:: A")
        );
        assert_eq!(
            parse.epilog.as_ref().map(|splice| splice.text.as_str()),
            Some("\n.. _b: https://b\n")
        );
    }

    #[test]
    fn test_read_sphinx_conf_reads_an_empty_prolog_as_none() {
        // When / Then
        assert_eq!(settings("rst_prolog = ''\n").parse.prolog, None);
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_computed_epilog_and_reads_none() {
        // Given
        let text = "version = '1'\nrst_epilog = f'.. |v| replace:: {version}'\n";

        // When / Then
        assert_eq!(settings(text).parse.epilog, None);
        assert_eq!(findings(text), [("conf.unread-setting", 2)]);
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_change_to_the_prolog() {
        // Given
        let text = "rst_prolog = 'A'\nif x:\n    rst_prolog += 'B'\n";

        // When / Then
        assert_eq!(
            settings(text)
                .parse
                .prolog
                .as_ref()
                .map(|splice| splice.text.as_str()),
            Some("A")
        );
        assert_eq!(findings(text), [("conf.modified-setting", 3)]);
    }

    #[test]
    fn test_read_sphinx_conf_reports_a_prolog_of_the_wrong_kind() {
        // When / Then
        assert_eq!(findings("rst_prolog = 3\n"), [("conf.invalid-value", 1)]);
    }

    #[test]
    fn test_read_sphinx_conf_reads_cpythons_conf_py() {
        // Given
        let text = include_str!("../../../pyconf/testdata/cpython-3.14.2-conf.py");

        // When
        let reading = read_sphinx_conf(text);

        // Then
        assert_eq!(reading.settings.root_doc, "contents");
        assert!(!considers(
            &reading.settings,
            "includes/tzinfo-examples.rst"
        ));
        assert!(!considers(&reading.settings, "README.rst"));
        assert!(
            reading
                .settings
                .exclusion
                .excludes_directory("tools/templates")
        );
        assert!(considers(&reading.settings, "library/os.rst"));
        // The optional extensions appended on line 51; `nitpick_ignore`
        // changes too, but is not read. `rst_epilog` is an f-string over an
        // imported `version`.
        assert_eq!(
            findings(text),
            [
                ("conf.modified-setting", 51),
                ("conf.unread-setting", 79),
                ("conf.modified-setting", 119)
            ]
        );
        assert_eq!(
            reading.settings.strictness.unmodelled_extensions(),
            [
                "audit_events",
                "availability",
                "c_annotations",
                "changes",
                "glossary_search",
                "grammar_snippet",
                "implementation_detail",
                "issue_role",
                "lexers",
                "misc_news",
                "pydoc_topics",
                "pyspecific",
            ]
        );
    }

    /// What running a `conf.py` found: each of `values`, a name and the
    /// `repr` it printed.
    fn read_executed_sphinx_conf(text: &str, values: &ConfValues) -> ConfReading {
        read_conf(text, Some(values), None)
    }

    #[test]
    fn test_a_run_decides_which_settings_of_myst_parser_there_are() {
        // Given — refused settings, one of which the run did not come to
        let text = "extensions = ['myst_parser']\nif x:\n    myst_gfm_only = f()\nelse:\n    \
                    myst_words_per_minute = 3\nmyst_html_meta = g()\n";
        let values = executed(&[
            ("extensions", "['myst_parser']"),
            ("myst_gfm_only", "True"),
            ("myst_html_meta", "{}"),
        ]);

        // When
        let findings = read_executed_sphinx_conf(text, &values).findings;

        // Then
        let lines: Vec<_> = findings
            .iter()
            .filter_map(|finding| Some(finding.span?.start.line))
            .collect();
        assert_eq!(lines, [3], "{findings:?}");
    }

    #[test]
    fn test_a_run_without_myst_parser_leaves_markdown_out() {
        // Given
        let text = "extensions = found()\nsource_suffix = {'.rst': None, '.md': 'markdown'}\n";
        let suffix = ("source_suffix", "{'.rst': None, '.md': 'markdown'}");
        let values = executed(&[("extensions", "['sphinx.ext.math']"), suffix]);

        // When
        let run = read_executed_sphinx_conf(text, &values).settings;

        // Then
        assert_eq!(suffixes(&run), [(".rst", false)]);
        assert_eq!(suffixes(&settings(text)), [(".rst", false), (".md", true)]);
    }

    #[test]
    fn test_a_run_gives_the_substitutions_it_can() {
        // Given
        let text = "extensions = ['myst_parser']\n\nmyst_substitutions = load()\n";
        let spelling = "{'day': datetime.date(2026, 1, 2), 'n': nan, 'w': 'x'}";
        let values = executed(&[
            ("extensions", "['myst_parser']"),
            ("myst_substitutions", spelling),
        ]);

        // When
        let reading = read_executed_sphinx_conf(text, &values);

        // Then
        let config = &reading.settings.parse.config.myst;
        assert_eq!(
            config.substitutions.keys().collect::<Vec<_>>(),
            ["day", "w"]
        );
        assert!(config.unread_substitutions.names.contains("n"));
        let [finding] = &reading.findings[..] else {
            panic!("one finding: {:?}", reading.findings);
        };
        assert_eq!(finding.code, DiagnosticCode::ConfUnrepresentableValue);
        assert_eq!(finding.span.map(|span| span.start.line), Some(3));
    }

    #[test]
    fn test_a_dict_keeps_the_entries_that_can_be_read() {
        // Given
        let text = "extensions = ['sphinx.ext.intersphinx', 'sphinx.ext.extlinks']\n\
                    intersphinx_mapping = {\n    'a': ('https://a.org', None),\n    \
                    'b': (B, None),\n    **more,\n}\n\
                    extlinks = {\n    'issue': (ISSUES, None),\n    **more,\n}\n\
                    source_suffix = {\n    '.txt': None,\n    '.x': parser,\n}\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        let entries = &reading.settings.intersphinx.entries;
        let names: Vec<_> = entries.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["a"]);
        assert_eq!(suffixes(&reading.settings), [(".txt", false)]);
        assert!(extlinks_defines(&reading.settings, "issue"));
        let unread = [4, 5, 9, 13].map(|line| ("conf.unread-setting", line));
        assert_eq!(findings(text), unread);
        assert!(
            reading.findings[0]
                .message
                .contains("the value of `b` in `intersphinx_mapping`")
        );
        assert!(reading.falls_short);
        let unread = settings("source_suffix = {name: None}\n");
        assert_eq!(suffixes(&unread), [(".rst", false)]);
    }

    #[test]
    fn test_a_list_keeps_the_items_that_can_be_read() {
        // Given
        let text = "extensions = [\n    'sphinx.ext.autodoc',\n    MINE,\n    *more,\n]\n\
                    exclude_patterns = ['drafts/*', VENV + '/*']\n\
                    templates_path = ('_templates/*', f())\n\
                    html_static_path = ['_static/*'] + theme.static\n\
                    html_extra_path = [f()]\n";

        // When
        let reading = read_sphinx_conf(text);

        // Then
        let declared = reading.settings.strictness.declared_extensions();
        assert_eq!(declared, [("sphinx.ext.autodoc", true)]);
        for file in ["drafts/a.rst", "_templates/a.rst", "_static/a.rst"] {
            assert!(!considers(&reading.settings, file), "{file}");
        }
        assert!(considers(&reading.settings, "a.rst"));
        let unread = [3, 4, 6, 7, 8, 9].map(|line| ("conf.unread-setting", line));
        assert_eq!(findings(text), unread);
        assert_eq!(
            reading.findings[0].message,
            "rinx cannot read this item of `extensions`, so it leaves it out"
        );
        assert_eq!(
            reading.findings[1].message,
            "rinx cannot tell which items this adds to `extensions`, so it leaves it out"
        );
        assert!(reading.falls_short);
    }

    #[test]
    fn test_a_list_changed_afterwards_keeps_the_items_that_can_be_read() {
        // Given
        let text = "exclude_patterns = ['drafts/*', X]\nexclude_patterns += ['a']\n\
                    exclude_patterns.append('b')\nexclude_patterns.extend(Y)\n";

        // When / Then
        assert!(!considers(&settings(text), "drafts/a.rst"));
        let modified = "conf.modified-setting";
        assert_eq!(
            findings(text),
            [
                ("conf.unread-setting", 1),
                (modified, 2),
                (modified, 3),
                (modified, 4)
            ]
        );
    }

    #[test]
    fn test_no_file_is_left_out_that_an_unread_pattern_may_include() {
        for written in ["['docs/**', X]", "['docs/**'] + X", "[X]"] {
            // When
            let text = format!("include_patterns = {written}\n");

            // Then
            assert!(considers(&settings(&text), "other.rst"), "{written}");
            let [finding] = &read_sphinx_conf(&text).findings[..] else {
                panic!("one finding: {written}");
            };
            assert!(finding.message.ends_with("assumes the default there: `**`"));
        }
    }

    #[test]
    fn test_an_extension_that_is_not_seen_may_be_there() {
        // Given — settings that nothing but an extension reads
        let settings = "intersphinx_mapping = {'a': ('https://a.org', None)}\n\
                        extlinks = {'issue': ('https://a.org/%s', None)}\n\
                        needs_types = [{'directive': 'req'}]\n\
                        source_suffix = {'.rst': None, '.md': 'markdown'}\n";
        let uses = |extensions: &str| {
            let reading = read_sphinx_conf(&format!("{extensions}\n{settings}"));
            [
                !reading.settings.intersphinx.entries.is_empty(),
                extlinks_defines(&reading.settings, "issue"),
                reading.needs.is_some(),
                suffixes(&reading.settings).contains(&(".md", true)),
            ]
        };

        // When / Then
        for unknown in [
            "extensions = ['sphinx.ext.autodoc', X]",
            "extensions = ['sphinx.ext.autodoc'] + X",
            "extensions = X",
            "extensions = []\nextensions.append(X)",
        ] {
            assert_eq!(uses(unknown), [true; 4], "{unknown}");
        }
        assert_eq!(uses("extensions = ['sphinx.ext.autodoc']"), [false; 4]);
        let none = read_sphinx_conf("extensions = [X]\n");
        assert!(none.needs.is_none() && none.settings.intersphinx.entries.is_empty());
    }

    #[test]
    fn test_the_needs_settings_keep_what_can_be_read() {
        // Given — the values allowed for a status are known all together or not
        let text = "extensions = ['sphinx_needs']\n\
                    needs_types = [\n    {'directive': 'req'},\n    dict(directive='spec'),\n]\n\
                    needs_fields = {'a': {}, 'b': {'schema': f()}}\n\
                    needs_statuses = [{'name': 'open'}, DONE]\n\
                    needs_from_toml_table = ['tool', X]\n";

        // When
        let needs = read_sphinx_conf(text).needs.expect("sphinx-needs");

        // Then
        let types: Vec<_> = needs.config.types.iter().map(|it| &*it.directive).collect();
        assert_eq!(types, ["req"]);
        assert!(needs.config.all_fields().contains_key("a"));
        assert!(needs.config.all_fields().contains_key("b"));
        assert!(needs.config.statuses.is_empty());
        assert!(needs.toml_root.is_empty());
        let unread = [4, 6, 7, 8].map(|line| ("conf.unread-setting", line));
        assert_eq!(findings(text), unread);
    }

    #[test]
    fn test_a_run_keeps_the_items_of_a_list_that_it_can_read() {
        // Given
        let text = "extensions = found()\n\nexclude_patterns = found()\n";
        let values = executed(&[
            ("extensions", "['sphinx.ext.autodoc', <E at 0x1>]"),
            ("exclude_patterns", "['drafts/*', PosixPath('venv')]"),
        ]);

        // When
        let reading = read_executed_sphinx_conf(text, &values);

        // Then
        assert!(!considers(&reading.settings, "drafts/a.rst"));
        let declared = reading.settings.strictness.declared_extensions();
        assert_eq!(declared, [("sphinx.ext.autodoc", true)]);
        let found: Vec<_> = reading
            .findings
            .iter()
            .map(|it| (it.code, it.span.map(|span| span.start.line)))
            .collect();
        let code = DiagnosticCode::ConfUnrepresentableValue;
        assert_eq!(found, [(code, Some(1)), (code, Some(3))]);
    }

    #[test]
    fn test_no_default_suffix_is_missing_that_may_be_there() {
        // Given
        let (rst, md, other) = ((".rst", false), (".md", true), (".txt", false));
        let cases = [
            ("{**base, '.txt': 'restructuredtext'}", vec![other, rst, md]),
            ("{'.rst': RST, '.md': 'markdown'}", vec![rst, md]),
            ("{'.txt': None, '.md': f()}", vec![other, md]),
            ("{'.txt': None, '.x': parser}", vec![other, md]),
            ("{'.x': parser}", vec![rst, md]),
            ("{'.rst': None, name: None}", vec![rst, md]),
            ("['.txt', X]", vec![other, rst, md]),
            ("['.rst', X]", vec![rst, md]),
            ("['.txt'] + X", vec![other, rst, md]),
            ("[X]", vec![rst, md]),
        ];

        for (written, expected) in cases {
            // When
            let text = format!("extensions = ['myst_parser']\nsource_suffix = {written}\n");
            let settings = settings(&text);

            // Then
            assert_eq!(suffixes(&settings), expected, "{written}");
            assert_eq!(findings(&text), [("conf.unread-setting", 2)], "{written}");
        }
    }

    #[test]
    fn test_a_run_keeps_the_entries_of_a_dict_that_it_can_read() {
        // Given
        let text = "extensions = ['sphinx.ext.intersphinx']\nintersphinx_mapping = make()\n";
        let mapping = "{'a': ('https://a.org', None), 'b': (<B at 0x1>, None)}";
        let values = executed(&[
            ("extensions", "['sphinx.ext.intersphinx']"),
            ("intersphinx_mapping", mapping),
        ]);

        // When
        let reading = read_executed_sphinx_conf(text, &values);

        // Then
        assert_eq!(reading.settings.intersphinx.entries.len(), 1);
        let [finding] = &reading.findings[..] else {
            panic!("one finding: {:?}", reading.findings);
        };
        assert_eq!(finding.code, DiagnosticCode::ConfUnrepresentableValue);
        assert_eq!(finding.span.map(|span| span.start.line), Some(2));
    }

    #[test]
    fn test_a_run_says_whether_there_are_other_substitutions() {
        // Given
        let read = |spelling| {
            let values = executed(&[
                ("extensions", "['myst_parser']"),
                ("myst_substitutions", spelling),
            ]);
            let reading = read_executed_sphinx_conf("myst_substitutions = load()\n", &values);
            reading.settings.parse.config.myst
        };

        // When / Then
        assert!(!read("{'a': 1}").unread_substitutions.may_have_more);
        assert!(!read("{'a': <A>}").unread_substitutions.may_have_more);
        assert!(read("<Table>").unread_substitutions.may_have_more);
        let nested = read("{'in': {'day': datetime.date(2026, 1, 2), 'none': set(), 'v': <V>}}");
        assert_eq!(
            nested.substitutions["in"].to_python_text().as_deref(),
            Some("{'day': 2026-01-02, 'none': set(), 'v': …}")
        );
    }

    #[test]
    fn test_nothing_is_said_of_what_the_parser_config_decides() {
        // Given
        let text = "extensions = ['myst_parser']\nsmartquotes = 3\n\
                    add_function_parentheses = f()\nmyst_enable_extensions = ['fieldlist']\n\
                    myst_substitutions = {'v': release}\nmyst_gfm_only = True\n\
                    suppress_warnings = ['myst.header']\n";
        let config = ParserConfig {
            smartquotes: false,
            ..ParserConfig::default()
        };

        // When
        let alone = read_conf(text, None, None);
        let beside = read_conf(text, None, Some(config.clone()));

        // Then
        assert_eq!(alone.findings.len(), 6, "{:?}", alone.findings);
        assert!(alone.falls_short);
        assert_eq!(beside.findings, []);
        assert_eq!(beside.settings.parse.config, config);
        assert!(!beside.falls_short);
        assert!(read_conf("numfig = f()\n", None, Some(config)).falls_short);
    }

    fn executed(values: &[(&str, &str)]) -> ConfValues {
        let output = serde_json::json!({
            "values": values.iter().copied().collect::<BTreeMap<&str, &str>>(),
        });
        super::super::conf_eval::read_output_for_tests(&output.to_string())
    }

    #[test]
    fn test_read_executed_sphinx_conf_takes_the_computed_values() {
        // Given
        let text = "version = '3.14'\nrst_epilog = f'|v| {version}'\nextensions = []\nextensions += ['x']\n";
        let values = executed(&[("rst_epilog", "'|v| 3.14'"), ("extensions", "['x']")]);

        // When
        let reading = read_executed_sphinx_conf(text, &values);

        // Then nothing is reported unread or unapplied
        assert_eq!(
            reading
                .settings
                .parse
                .epilog
                .as_ref()
                .map(|splice| splice.text.as_str()),
            Some("|v| 3.14")
        );
        assert_eq!(reading.settings.strictness.unmodelled_extensions(), ["x"]);
        assert_eq!(reading.findings, []);
        assert!(reading.falls_short);
    }

    #[test]
    fn test_read_executed_sphinx_conf_keeps_the_default_of_a_setting_conf_py_did_not_bind() {
        // Given a setting bound only on a path the run did not take
        let text = "import os\nif os.environ.get('NUMFIG'):\n    numfig = True\n";

        // When
        let reading = read_executed_sphinx_conf(text, &executed(&[]));

        // Then
        assert!(!reading.settings.numfig);
        assert_eq!(reading.findings, []);
    }

    #[test]
    fn test_read_executed_sphinx_conf_does_not_report_what_reading_could_not_see() {
        // Given a wildcard import and a line the reader stops at
        let text = "from settings import *\nproject = (\n";

        // When
        let reading = read_executed_sphinx_conf(text, &executed(&[]));

        // Then
        assert_eq!(reading.findings, []);
        assert_eq!(
            findings(text),
            [("conf.wildcard-import", 1), ("conf.syntax-error", 2)]
        );
    }

    #[test]
    fn test_read_executed_sphinx_conf_reports_a_wrong_value_where_it_is_assigned() {
        // Given
        let text = "\nnumfig = compute()\n";

        // When
        let reading = read_executed_sphinx_conf(text, &executed(&[("numfig", "'yes'")]));

        // Then
        let codes: Vec<(&str, u32)> = reading
            .findings
            .iter()
            .map(|finding| {
                (
                    finding.code.as_str(),
                    finding.span.map_or(0, |span| span.start.line),
                )
            })
            .collect();
        assert_eq!(codes, [("conf.invalid-value", 2)]);
    }

    #[test]
    fn test_read_executed_sphinx_conf_reports_a_value_no_literal_spells() {
        // Given
        let text = "rst_epilog = make()\n";

        // When
        let reading =
            read_executed_sphinx_conf(text, &executed(&[("rst_epilog", "<Epilog at 0x1>")]));

        // Then
        assert_eq!(reading.settings.parse.epilog, None);
        assert_eq!(reading.findings.len(), 1);
        assert_eq!(
            reading.findings[0].code,
            DiagnosticCode::ConfUnrepresentableValue
        );
        assert!(
            reading.findings[0].message.contains("`<Epilog at 0x1>`"),
            "{}",
            reading.findings[0].message
        );
    }

    #[test]
    fn test_read_sphinx_conf_says_whether_reading_fell_short() {
        // When / Then
        assert!(!read_sphinx_conf("project = 'P'\nnumfig = True\n").falls_short);
        assert!(!read_sphinx_conf("html_theme = pick()\n").falls_short);
        assert!(read_sphinx_conf("numfig = pick()\n").falls_short);
        assert!(read_sphinx_conf("extensions = []\nextensions.append('x')\n").falls_short);
        assert!(read_sphinx_conf("from x import *\n").falls_short);
        assert!(read_sphinx_conf("numfig = (\n").falls_short);
    }

    #[test]
    fn test_a_run_is_asked_for_every_setting_the_reader_reads() {
        // Given a `conf.py` declaring every extension whose settings are read
        let module = read_module(
            "extensions = ['sphinx.ext.intersphinx', 'sphinx_needs']\nneeds_from_toml = 'u.toml'\n",
        );
        let mut reader = Reader {
            module: &module,
            executed: None,
            findings: Vec::new(),
            asked: Vec::new(),
            parser_config: None,
        };

        // When
        let extensions = reader.strings("extensions").expect("a list");
        reader.settings(&extensions, true);

        // Then
        let asked_for = served_settings();
        let missing: Vec<&String> = reader
            .asked
            .iter()
            .filter(|name| !asked_for.contains(name))
            .collect();
        assert_eq!(missing, Vec::<&String>::new());
    }

    #[test]
    fn test_anchored_positions_a_value_and_everything_in_it() {
        // Given
        let module = read_module("\n\nexclude_patterns = compute()\n");
        let ExecutedValue::Literal(value) =
            super::super::conf_eval::executed_value_for_tests("{'a': ['b']}")
        else {
            panic!("a literal");
        };

        // When
        let span = anchor(&module, "exclude_patterns");
        let value = anchored(&value, span);

        // Then
        assert_eq!(span.start.line, 3);
        let ValueKind::Dict(entries) = &value.kind else {
            panic!("a dict");
        };
        let (key, item) = &entries[0];
        assert_eq!([value.span, key.span, item.span], [span; 3]);
        assert_eq!(item.as_sequence().map(|items| items[0].span), Some(span));
        assert_eq!(
            anchor(&module, "numfig").start,
            rinx_pyconf::Position::START
        );
    }

    #[test]
    fn test_abbreviated_cuts_a_long_spelling_short() {
        // When / Then
        assert_eq!(abbreviated("<x>"), "`<x>`");
        let long = "x".repeat(QUOTED_SPELLING + 5);
        assert_eq!(
            abbreviated(&long),
            format!("`{}…`", "x".repeat(QUOTED_SPELLING))
        );
    }
}
