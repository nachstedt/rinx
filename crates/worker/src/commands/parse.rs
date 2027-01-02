//! The `parse` subcommand: RST text to a serialized `ast::Document`.

use anyhow::{Context, Result, anyhow};
use rinx_ast as ast;
use rinx_parser as parser;
use std::fs;
use std::path::Path;

use super::build_warning::{BuildWarning, print_warnings, write_warnings_sidecar};
use super::cli_args::{flag_value, flag_value_opt};
use super::diagnostics::{WarningOrigin, format_error_diagnostic};
use super::entity_schema::{import_keys_from_args, load_entity_schema};
use super::parse_files::DocumentRelativeFiles;
use super::parse_inputs::{
    ParseInputs, default_role_from_args, jinja_from_args, parser_config_from_args,
    splices_from_args,
};
use super::relocated_files::RelocatedFiles;
use super::shown_paths::{ShownPaths, paths_in_modules};

/// Whether the library a document belongs to opted in to diagrams.
///
/// An enum rather than a `bool` so a call site reads as the decision it is.
/// Diagram compilation is opt-in because Bazel cannot know which documents
/// hold a diagram before reading them: without the opt-in, every document of
/// every project would pay for a pipeline most of them never use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiagramSupport {
    Enabled,
    Disabled,
}

impl DiagramSupport {
    /// Reads the `--diagrams` flag `rinx_library` passes when its
    /// `diagrams` attribute is set. Absent means disabled, matching the
    /// attribute's default.
    pub(super) fn from_args(args: &[String]) -> Self {
        if args.iter().any(|arg| arg == "--diagrams") {
            Self::Enabled
        } else {
            Self::Disabled
        }
    }
}

/// A document parsed, and what the caller reports about it.
#[derive(Debug)]
pub(super) struct ParsedDocument {
    /// The `.ast`. It holds no diagnostic: where one was found moves with the
    /// lines above it, which must not reach the key of a later action.
    pub json: String,
    /// What the document's own `.. noqa:` comments leave of the diagnostics.
    pub warnings: Vec<BuildWarning>,
    /// An `error:` line for each diagram of a library without diagrams. Any
    /// fails the build.
    pub disabled_diagrams: Vec<String>,
    /// An `error:` line for each picture and download whose path no build follows.
    /// Any fails the build.
    pub refused_assets: Vec<String>,
}

/// `parse_files` is injected rather than built here so this stays the pure,
/// I/O-free half of the subcommand: a test can hand in a loader that reads
/// nothing, while `cmd_parse` hands in the real filesystem one.
///
/// # Errors
///
/// Fails when the document cannot be serialized.
pub(super) fn process_parse(
    path: &str,
    rst_content: &str,
    inputs: &ParseInputs<'_>,
    diagrams: DiagramSupport,
    shown: &ShownPaths,
) -> Result<ParsedDocument> {
    let parser::Parsed {
        document: mut doc,
        source_map,
        ..
    } = parser::parse(path, rst_content, &inputs.ctx());
    // A glossary term, equation label, domain object or entity id written
    // twice: found by the analysis, whose scope qualification the parser
    // lacks, and placed with this parse's source map, which no later
    // phase has.
    let duplicates = rinx_analyzer::report_duplicate_definitions(&doc, &source_map);
    doc.diagnostics.extend(duplicates);
    for diagnostic in &mut doc.diagnostics {
        let files = paths_in_modules(&diagnostic.message);
        diagnostic.files = files.into_iter().map(str::to_string).collect();
    }
    // Stamped here rather than inside the parser: it identifies the *build's*
    // schema, and only the worker knows which file that came from. The index
    // phase compares it against its own.
    doc.entity_schema_hash = inputs.schema_hash();
    doc.site_module = inputs.files.site_module().cloned().into();
    doc.namespace = inputs.namespace.clone();
    // The document's own `.. noqa:` comments decide what is worth showing.
    let origin = WarningOrigin::new(path, &doc.source_files, shown);
    let warnings = ast::retain_reportable(&doc.diagnostics, &doc.suppressions)
        .map(|diagnostic| origin.warning(diagnostic))
        .collect();
    // Not subject to `.. noqa:`: a suppressed opt-in check would still leave
    // the page pointing at an SVG nothing compiled.
    let errors = |found: Vec<ast::Diagnostic>| {
        found
            .iter()
            .map(|diagnostic| format_error_diagnostic(&origin, diagnostic))
            .collect()
    };
    let disabled_diagrams = match diagrams {
        DiagramSupport::Enabled => Vec::new(),
        DiagramSupport::Disabled => errors(rinx_analyzer::disabled_diagrams(&doc)),
    };
    let refused_assets = errors(rinx_analyzer::refused_assets(&doc, &|_| false));
    doc.diagnostics.clear();
    Ok(ParsedDocument {
        json: serde_json::to_string(&doc).context("Serialization error")?,
        warnings,
        disabled_diagrams,
        refused_assets,
    })
}

/// Fails the build over `errors`, if any, each printed first; `failure` says of
/// how many what is wrong.
///
/// That is strict where the parser is resilient, for the reason an unreadable
/// file is: the alternative ships a page with a picture missing.
fn refuse(doc_path: &str, errors: &[String], failure: &str) -> Result<()> {
    if errors.is_empty() {
        return Ok(());
    }
    for error in errors {
        eprintln!("{error}");
    }
    Err(anyhow!("{doc_path}: {} {failure}", errors.len()))
}

/// What fails the build over the diagrams of a library without diagrams.
const DISABLED_DIAGRAMS: &str = "diagram(s) in a library without `diagrams = True`";

/// Parses the optional `--default-domain` flag, defaulting to `py` — this is
/// how `rinx_library`'s Bazel attribute reaches the `parse` subcommand (see
/// `rules/library.bzl`, whose `default_domain` attribute restricts to the
/// same two values via `values = ["py", "c"]`).
///
/// Deliberately narrower than `ast::Domain::FromStr`, which also accepts
/// `"std"` (needed so `ObjectType`'s `"std:cmdoption:..."` keys round-trip):
/// `default_domain` is the domain a *bare* directive/role resolves to, and
/// several bare-role code paths (e.g. `handle_func_match`'s
/// `.expect("every domain defines a 'func' role")`) assume it is always `py`
/// or `c` — `std`-domain constructs (`.. option::`, `:option:`, ...) are
/// recognized unconditionally instead, never via `default_domain` (see
/// `resolve_domain_object_type`/`try_parse_scope_directive` in
/// `rinx_parser`), so accepting `"std"` here would only invite a
/// runtime panic with no corresponding feature.
pub(super) fn parse_default_domain_flag(args: &[String]) -> Result<ast::Domain> {
    match flag_value_opt(args, "--default-domain") {
        Some(s) => match s.parse::<ast::Domain>() {
            Ok(domain @ (ast::Domain::Py | ast::Domain::C)) => Ok(domain),
            _ => Err(anyhow!(
                "Invalid --default-domain '{s}', expected 'py' or 'c'"
            )),
        },
        None => Ok(ast::Domain::Py),
    }
}

/// Writes the Jinja-rendered source to `--dump-rendered`, when asked.
///
/// A debugging aid, passed by no Bazel rule: the rendered text is otherwise
/// never materialized — it lives inside the parse action and dies with it — so
/// this is how somebody reproduces a surprising page by hand. `-` writes to
/// standard output.
///
/// # Errors
///
/// Fails when the named file cannot be written.
fn dump_rendered_source(args: &[String], rst: &str, inputs: &ParseInputs<'_>) -> Result<()> {
    let Some(path) = flag_value_opt(args, "--dump-rendered") else {
        return Ok(());
    };
    let rendered = parser::rendered_source(rst, &inputs.ctx()).unwrap_or_else(|| rst.to_string());
    if path == "-" {
        print!("{rendered}");
        return Ok(());
    }
    fs::write(&path, rendered).with_context(|| format!("Error writing '{path}'"))
}

/// The module that `--site-module` says has its files at the source root.
///
/// # Errors
///
/// Fails for a name that no module can have.
pub(super) fn site_module_from_args(args: &[String]) -> Result<Option<ast::ModuleName>> {
    flag_value_opt(args, "--site-module")
        .map(|name| ast::ModuleName::new(&name).context("Invalid --site-module"))
        .transpose()
}

/// The namespace that `--namespace` puts the document's names in, without which it
/// is the one without a name.
///
/// # Errors
///
/// Fails for a name that could not be a prefix.
fn namespace_from_args(args: &[String]) -> Result<ast::Namespace> {
    let name = flag_value_opt(args, "--namespace").unwrap_or_default();
    ast::Namespace::try_from(name).context("Invalid --namespace")
}

pub(crate) fn cmd_parse(args: &[String]) -> Result<()> {
    let input = flag_value(args, "--input")?;
    let output = flag_value(args, "--output")?;
    let default_domain = parse_default_domain_flag(args)?;

    let rst = fs::read_to_string(&input).with_context(|| format!("Error reading '{input}'"))?;
    let relocated = RelocatedFiles::from_args(args, "--parse-file")?;
    // The document's name everywhere from here on, and what the paths its
    // directives name resolve against. A generated one lies elsewhere.
    let doc_path = relocated
        .project_path_of(Path::new(&input))
        .to_string_lossy()
        .into_owned();
    let schema = load_entity_schema(args)?;
    let import_keys = import_keys_from_args(args, &schema, &relocated);
    let jinja = jinja_from_args(args)?;
    let default_role = default_role_from_args(args, &schema)?;
    let splices = splices_from_args(args, &relocated)?;
    let parse_files = DocumentRelativeFiles::for_document(&doc_path, relocated)
        .in_site_of(site_module_from_args(args)?);
    let config = parser_config_from_args(args)?;
    let inputs = ParseInputs {
        default_domain,
        default_role: &default_role,
        files: &parse_files,
        schema: &schema,
        jinja: jinja.as_deref(),
        import_keys: &import_keys,
        splices: &splices,
        config: &config,
        namespace: &namespace_from_args(args)?,
    };
    dump_rendered_source(args, &rst, &inputs)?;
    let shown = ShownPaths::from_args(args)?;
    let diagrams = DiagramSupport::from_args(args);
    let parsed = process_parse(&doc_path, &rst, &inputs, diagrams, &shown)?;
    let shown_path = shown.of(&doc_path);
    print_warnings(&parsed.warnings);
    refuse(&shown_path, &parsed.disabled_diagrams, DISABLED_DIAGRAMS)?;
    refuse(
        &shown_path,
        &parsed.refused_assets,
        "image(s) or download(s) whose path the build does not follow",
    )?;

    // A file that could not be read means a whole table or section is missing
    // from the page, so the build fails rather than shipping the gap — the
    // same stance `validate_assets` takes on a missing diagram. The parser
    // itself stays resilient (it degrades the directive and carries on), which
    // is what the language server needs; only this subcommand is strict.
    let failures = parse_files.failures();
    if !failures.is_empty() {
        for failure in &failures {
            let files = paths_in_modules(failure);
            let failure = shown.in_message(failure, &files);
            eprintln!("error: {shown_path}: {failure}");
        }
        return Err(anyhow!(
            "{shown_path}: {} file(s) named by a directive could not be read",
            failures.len()
        ));
    }

    write_warnings_sidecar(args, &parsed.warnings)?;
    fs::write(&output, parsed.json).with_context(|| format!("Error writing '{output}'"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::parse_inputs::DocumentSplices;
    use rinx_parser::ParserConfig;
    use std::collections::BTreeMap;

    /// A loader rooted at a directory holding no CSV files, for the tests
    /// whose input has no `:file:` option.
    fn no_parse_files() -> DocumentRelativeFiles {
        DocumentRelativeFiles::for_document("index.rst", RelocatedFiles::default())
    }

    #[test]
    fn test_process_parse_writes_the_namespace_only_where_it_has_a_name() {
        let parsed = |args: &[&str]| {
            // Given
            let args: Vec<String> = args.iter().map(ToString::to_string).collect();

            // When
            process_parse(
                "a.rst",
                "A\n",
                &ParseInputs {
                    default_domain: ast::Domain::Py,
                    default_role: &rinx_parser::DefaultRole::TITLE_REFERENCE,
                    files: &no_parse_files(),
                    schema: &rinx_entity::EntitySchema::empty(),
                    jinja: None,
                    import_keys: &BTreeMap::new(),
                    splices: &DocumentSplices::default(),
                    config: ParserConfig::empty_ref(),
                    namespace: &namespace_from_args(&args).unwrap(),
                },
                DiagramSupport::Disabled,
                &ShownPaths::default(),
            )
            .unwrap()
            .json
        };

        // Then
        let named = parsed(&["--namespace", "extdocs"]);
        assert!(named.contains(r#""namespace":"extdocs""#), "{named}");
        assert!(!parsed(&[]).contains("namespace"));
    }

    #[test]
    fn test_namespace_from_args_refuses_what_could_not_be_a_prefix() {
        // Given
        let args = ["--namespace", "ext:docs"].map(str::to_string);

        // When
        let refused = namespace_from_args(&args).unwrap_err();

        // Then
        let message = format!("{refused:#}");
        assert!(
            message.contains("'ext:docs' is not a valid namespace"),
            "{message}"
        );
    }

    #[test]
    fn test_process_parse_returns_serialized_ast() {
        // Given
        let rst = "Title\n=====";

        // When
        let json = process_parse(
            "team_a/index.rst",
            rst,
            &ParseInputs {
                default_domain: ast::Domain::Py,
                default_role: &rinx_parser::DefaultRole::TITLE_REFERENCE,
                files: &no_parse_files(),
                schema: &rinx_entity::EntitySchema::empty(),
                jinja: None,
                import_keys: &BTreeMap::new(),
                splices: &DocumentSplices::default(),
                config: ParserConfig::empty_ref(),
                namespace: &ast::Namespace::UNNAMED,
            },
            DiagramSupport::Enabled,
            &ShownPaths::default(),
        )
        .unwrap()
        .json;

        // Then
        assert!(json.contains("Title"));
        assert!(json.contains(r#""path":"team_a/index.rst""#));
    }

    /// Parses `rst` with diagrams switched as `diagrams` says, and fails as the
    /// subcommand does.
    fn parse_with_diagrams(rst: &str, diagrams: DiagramSupport) -> Result<ParsedDocument> {
        let parsed = process_parse(
            "index.rst",
            rst,
            &ParseInputs {
                default_domain: ast::Domain::Py,
                default_role: &rinx_parser::DefaultRole::TITLE_REFERENCE,
                files: &no_parse_files(),
                schema: &rinx_entity::EntitySchema::empty(),
                jinja: None,
                import_keys: &BTreeMap::new(),
                splices: &DocumentSplices::default(),
                config: ParserConfig::empty_ref(),
                namespace: &ast::Namespace::UNNAMED,
            },
            diagrams,
            &ShownPaths::default(),
        )?;
        refuse("index.rst", &parsed.disabled_diagrams, DISABLED_DIAGRAMS)?;
        Ok(parsed)
    }

    #[test]
    fn test_process_parse_shows_where_a_file_of_another_module_is_but_in_the_ast() {
        // Given a document that includes itself
        let args = ["--repository", "_external/extdocs/", "external/extdocs+/"];
        let shown = ShownPaths::from_args(&args.map(str::to_string)).unwrap();
        let dir = std::env::temp_dir().join(format!("rinx_shown_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.rst").to_string_lossy().into_owned();
        let text = "A\n=\n\n.. include:: a.rst\n";
        fs::write(&file, text).unwrap();
        let path = "_external/extdocs/a.rst";
        let relocated = ["--parse-file".to_string(), path.to_string(), file];
        let relocated = RelocatedFiles::from_args(&relocated, "--parse-file").unwrap();

        // When
        let parsed = process_parse(
            path,
            text,
            &ParseInputs {
                default_domain: ast::Domain::Py,
                default_role: &rinx_parser::DefaultRole::TITLE_REFERENCE,
                files: &DocumentRelativeFiles::for_document(path, relocated),
                schema: &rinx_entity::EntitySchema::empty(),
                jinja: None,
                import_keys: &BTreeMap::new(),
                splices: &DocumentSplices::default(),
                config: ParserConfig::empty_ref(),
                namespace: &ast::Namespace::UNNAMED,
            },
            DiagramSupport::Disabled,
            &shown,
        )
        .unwrap();
        fs::remove_dir_all(&dir).unwrap();

        // Then
        assert_eq!(
            parsed.warnings[0].to_string(),
            "warning: external/extdocs+/a.rst:4:1: include.cycle: include: 'a.rst' includes \
             itself: external/extdocs+/a.rst -> external/extdocs+/a.rst"
        );
        assert!(!parsed.json.contains("extdocs+"), "{}", parsed.json);
    }

    #[test]
    fn test_process_parse_refuses_pictures_and_downloads_above_the_root_despite_noqa() {
        // Given — `index.rst` lies at the source root
        let rst = ".. noqa: image.above-source-root, download.above-source-root\n\n\
                   .. image:: ../logo.png\n\n:download:`a <../a.csv>`\n";

        // When
        let parsed = parse_with_diagrams(rst, DiagramSupport::Disabled).unwrap();

        // Then
        let errors = &parsed.refused_assets;
        assert_eq!(errors.len(), 2, "{errors:?}");
        for (error, parts) in errors.iter().zip([
            ["index.rst:3", " image.above-source-root: ", "'../logo.png'"],
            ["index.rst:5", " download.above-source-root: ", "'../a.csv'"],
        ]) {
            assert!(parts.iter().all(|part| error.contains(part)), "{error}");
        }
        assert!(refuse("index.rst", errors, "x").is_err());
        assert!(refuse("index.rst", &[], "x").is_ok());
    }

    #[test]
    fn test_process_parse_warns_about_a_glossary_term_defined_twice() {
        // Given
        let rst = ".. glossary::\n\n   foo\n      First.\n\n   foo\n      Second.\n";

        // When
        let parsed = parse_with_diagrams(rst, DiagramSupport::Disabled).unwrap();

        // Then
        let codes: Vec<_> = parsed.warnings.iter().map(|w| w.code).collect();
        assert_eq!(codes, [Some(ast::DiagnosticCode::GlossaryDuplicateTerm)]);
    }

    #[test]
    fn test_process_parse_keeps_a_warning_that_only_moved_out_of_the_ast() {
        // Given one warning, in two places
        let above = "Intro.\n\n.. nonsense::\n";
        let below = "Intro.\n\n\n\n.. nonsense::\n";

        // When
        let [above, below] =
            [above, below].map(|rst| parse_with_diagrams(rst, DiagramSupport::Disabled).unwrap());

        // Then
        assert_eq!(above.warnings.len(), 1);
        assert_ne!(above.warnings, below.warnings);
        assert_eq!(above.json, below.json);
    }

    #[test]
    fn test_process_parse_leaves_out_a_warning_the_document_suppresses() {
        // Given
        let rst = ".. noqa: directive.unknown\n.. nonsense::\n";

        // When
        let parsed = parse_with_diagrams(rst, DiagramSupport::Disabled).unwrap();

        // Then
        assert_eq!(parsed.warnings, []);
    }

    #[test]
    fn test_diagram_support_is_enabled_only_by_the_flag() {
        // Given / When / Then — absent means disabled, matching the library
        // attribute's default
        let enabled = vec!["--input".to_string(), "--diagrams".to_string()];
        let disabled = vec!["--input".to_string()];
        assert_eq!(DiagramSupport::from_args(&enabled), DiagramSupport::Enabled);
        assert_eq!(
            DiagramSupport::from_args(&disabled),
            DiagramSupport::Disabled
        );
    }

    #[test]
    fn test_a_diagram_in_a_library_without_diagrams_fails_the_parse() {
        // Given
        let rst = ".. plantuml::\n\n   A -> B\n";

        // When
        let result = parse_with_diagrams(rst, DiagramSupport::Disabled);

        // Then — failing here, rather than shipping a page whose picture no
        // action ever compiled
        let error = result.expect_err("the opt-in is enforced");
        assert!(error.to_string().contains("diagrams = True"), "{error}");
    }

    #[test]
    fn test_a_diagram_in_a_library_with_diagrams_parses() {
        // Given
        let rst = ".. plantuml::\n\n   A -> B\n";

        // When / Then
        assert!(parse_with_diagrams(rst, DiagramSupport::Enabled).is_ok());
    }

    #[test]
    fn test_a_document_without_diagrams_parses_whatever_the_setting() {
        // Given — the whole point: a library that draws nothing pays nothing,
        // including no obligation to opt in
        let rst = "Title\n=====\n\nProse.\n";

        // When / Then
        assert!(parse_with_diagrams(rst, DiagramSupport::Disabled).is_ok());
    }

    #[test]
    fn test_a_flowchart_needs_the_same_opt_in_under_its_own_code() {
        // Given — a generated picture is compiled by the same action a written
        // one is, so a library that creates no diagram actions has nowhere to
        // put it either
        let rst = ".. entity-flow::\n";

        // When / Then
        assert!(
            parse_with_diagrams(rst, DiagramSupport::Disabled).is_err(),
            "a flowchart in a library without the opt-in must fail the parse"
        );
        assert!(parse_with_diagrams(rst, DiagramSupport::Enabled).is_ok());
    }

    #[test]
    fn test_process_parse_resolves_bare_directive_via_default_domain() {
        // Given
        let rst = ".. function:: greet(name)\n\n   Greets the given name.";

        // When
        let json = process_parse(
            "api.rst",
            rst,
            &ParseInputs {
                default_domain: ast::Domain::C,
                default_role: &rinx_parser::DefaultRole::TITLE_REFERENCE,
                files: &no_parse_files(),
                schema: &rinx_entity::EntitySchema::empty(),
                jinja: None,
                import_keys: &BTreeMap::new(),
                splices: &DocumentSplices::default(),
                config: ParserConfig::empty_ref(),
                namespace: &ast::Namespace::UNNAMED,
            },
            DiagramSupport::Enabled,
            &ShownPaths::default(),
        )
        .unwrap()
        .json;

        // Then
        assert!(json.contains(r#""CFunction""#));
    }

    /// Writes `rst` into a fresh directory and returns the `cmd_parse` flags
    /// for it, so the `:file:`-resolution tests exercise the real I/O path.
    fn parse_args_for(dir_name: &str, rst: &str) -> Vec<String> {
        let dir = std::env::temp_dir().join(dir_name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let input = dir.join("doc.rst");
        std::fs::write(&input, rst).expect("write rst");
        vec![
            "--input".to_string(),
            input.to_str().expect("utf-8 temp path").to_string(),
            "--output".to_string(),
            dir.join("doc.ast")
                .to_str()
                .expect("utf-8 temp path")
                .to_string(),
        ]
    }

    #[test]
    fn test_cmd_parse_reads_a_csv_table_file_beside_the_document() {
        // Given
        let args = parse_args_for(
            "rinx_cmd_parse_csv_ok",
            ".. csv-table::\n   :file: fruits.csv\n",
        );
        let dir = std::path::Path::new(&args[1])
            .parent()
            .expect("input has a directory");
        std::fs::write(dir.join("fruits.csv"), "Apple, Red\n").expect("write csv");

        // When
        let result = cmd_parse(&args);

        // Then
        assert!(result.is_ok(), "{result:?}");
        let ast = std::fs::read_to_string(&args[3]).expect("read ast");
        assert!(ast.contains("Apple"), "{ast}");
    }

    #[test]
    fn test_cmd_parse_reads_bare_text_with_the_libraries_default_role() {
        // Given
        let args = parse_args_for("rinx_cmd_parse_default_role", "See `intro`.\n");
        let args = [args, vec!["--default-role".to_string(), "ref".to_string()]].concat();

        // When
        let result = cmd_parse(&args);

        // Then
        assert!(result.is_ok(), "{result:?}");
        let ast = std::fs::read_to_string(&args[3]).expect("read ast");
        assert!(ast.contains(r#""Reference""#), "{ast}");
    }

    #[test]
    fn test_cmd_parse_parses_the_librarys_prolog_with_the_document() {
        // Given
        let args = parse_args_for("rinx_cmd_parse_rst_prolog", "About |project|.\n");
        let prolog = std::path::Path::new(&args[1]).with_file_name("prolog.rst");
        std::fs::write(&prolog, ".. |project| replace:: Rinx Project\n").expect("write prolog");
        let prolog = prolog.to_str().expect("utf-8 temp path").to_string();
        let args = [args, vec!["--rst-prolog".to_string(), prolog.clone()]].concat();

        // When
        let result = cmd_parse(&args);

        // Then
        assert!(result.is_ok(), "{result:?}");
        let ast = std::fs::read_to_string(&args[3]).expect("read ast");
        assert!(ast.contains("Rinx Project"), "{ast}");
        assert!(!ast.contains("substitution.undefined"), "{ast}");
    }

    #[test]
    fn test_cmd_parse_shows_a_role_the_parse_config_ignores_as_its_text() {
        // Given
        let args = parse_args_for("rinx_cmd_parse_parse_config", "See :issue:`123`.\n");
        let config = std::path::Path::new(&args[1]).with_file_name("rinx_parser.toml");
        std::fs::write(&config, "ignored_roles = [\"issue\"]\n").expect("write config");
        let config = config.to_str().expect("utf-8 temp path").to_string();
        let args = [args, vec!["--parse-config".to_string(), config]].concat();

        // When
        let result = cmd_parse(&args);

        // Then
        assert!(result.is_ok(), "{result:?}");
        let ast = std::fs::read_to_string(&args[3]).expect("read ast");
        assert!(ast.contains("\"123\""), "{ast}");
        assert!(!ast.contains(":issue:"), "{ast}");
    }

    #[test]
    fn test_cmd_parse_fails_when_the_prolog_is_missing() {
        // Given
        let args = parse_args_for("rinx_cmd_parse_rst_prolog_missing", "Text.\n");
        let args = [
            args,
            vec![
                "--rst-prolog".to_string(),
                "/nonexistent/prolog.rst".to_string(),
            ],
        ]
        .concat();

        // When
        let result = cmd_parse(&args);

        // Then
        let error = result.expect_err("a missing prolog must fail the parse");
        assert!(error.to_string().contains("rst_prolog"), "{error}");
    }

    #[test]
    fn test_a_warning_in_the_prolog_names_the_prolog_file_and_its_line() {
        // Given
        let splices = DocumentSplices {
            prolog: Some(crate::commands::parse_inputs::SplicedFile {
                path: "docs/prolog.rst".to_string(),
                text: "\n.. nonsense::\n".to_string(),
            }),
            epilog: None,
        };
        let files = no_parse_files();
        let inputs = ParseInputs {
            default_domain: ast::Domain::Py,
            default_role: &rinx_parser::DefaultRole::TITLE_REFERENCE,
            files: &files,
            schema: &rinx_entity::EntitySchema::empty(),
            jinja: None,
            import_keys: &BTreeMap::new(),
            splices: &splices,
            config: ParserConfig::empty_ref(),
            namespace: &ast::Namespace::UNNAMED,
        };
        let doc = parser::parse("docs/doc.rst", "Text.\n", &inputs.ctx()).document;

        // When
        let warning = WarningOrigin::new(&doc.path, &doc.source_files, &ShownPaths::default())
            .warning(&doc.diagnostics[0])
            .to_string();

        // Then
        assert!(
            warning.starts_with("warning: docs/prolog.rst:2:1 (included from docs/doc.rst):"),
            "{warning}"
        );
    }

    #[test]
    fn test_a_directive_whose_content_is_refused_is_reported_on_its_marker_line() {
        // Given — a `.. table::` on line 3 whose content, after the blank
        // line, is no table
        let doc = parser::parse(
            "docs/doc.rst",
            "Intro.\n\n.. table::\n\n   asdgad\n",
            &parser::ParseCtx::default(),
        )
        .document;

        // When
        let warning = WarningOrigin::new(&doc.path, &doc.source_files, &ShownPaths::default())
            .warning(&doc.diagnostics[0])
            .to_string();

        // Then — the directive's line, not the blank line below it
        assert!(
            warning.starts_with("warning: docs/doc.rst:3:1: table.directive.not-a-table:"),
            "{warning}"
        );
    }

    #[test]
    fn test_cmd_parse_fails_on_an_unknown_default_role() {
        // Given
        let args = parse_args_for("rinx_cmd_parse_default_role_unknown", "See `intro`.\n");
        let args = [args, vec!["--default-role".to_string(), "nope".to_string()]].concat();

        // When
        let result = cmd_parse(&args);

        // Then
        let error = result.expect_err("an unknown default role must fail the parse");
        assert!(error.to_string().contains("default_role"), "{error}");
    }

    #[test]
    fn test_cmd_parse_fails_when_a_csv_table_file_is_missing() {
        // Given — no `fruits.csv` beside the document, which is what an
        // undeclared `csv_data` file looks like inside a Bazel sandbox.
        let args = parse_args_for(
            "rinx_cmd_parse_csv_missing",
            ".. csv-table::\n   :file: fruits.csv\n",
        );

        // When
        let result = cmd_parse(&args);

        // Then
        let error = result.expect_err("a missing :file: must fail the parse");
        assert!(error.to_string().contains("could not be read"), "{error}");
        assert!(
            !std::path::Path::new(&args[3]).exists(),
            "no .ast should be written when the parse fails"
        );
    }

    #[test]
    fn test_cmd_parse_renders_the_source_as_a_template() {
        // Given a document opening the way the sphinx-needs demo's do.
        // The `{% include %}` half is exercised where it can be: against a
        // stub loader in `rinx_parser::templating`, and against a real
        // source root in `tests/test_jinja.sh` — a template name resolves from
        // the source root, which for an ad-hoc run is the working directory,
        // and a unit test must not depend on that.
        let args = parse_args_for(
            "rinx_cmd_parse_jinja_ok",
            "{% set page=\"doc.rst\" %}\nSource of {{ page }}, release {{ release }}.\n",
        );
        let args = [
            args,
            vec![
                "--jinja".to_string(),
                "--jinja-context".to_string(),
                "release=0.1".to_string(),
            ],
        ]
        .concat();

        // When
        let result = cmd_parse(&args);

        // Then
        assert!(result.is_ok(), "{result:?}");
        let ast = std::fs::read_to_string(&args[3]).expect("read ast");
        assert!(ast.contains("Source of doc.rst, release 0.1."), "{ast}");
    }

    #[test]
    fn test_cmd_parse_leaves_a_template_alone_without_the_opt_in() {
        // Given the same document, in a library that did not ask for Jinja
        let args = parse_args_for(
            "rinx_cmd_parse_jinja_off",
            "{% set page=\"doc.rst\" %}\n\nBody\n",
        );

        // When
        let result = cmd_parse(&args);

        // Then the markup is the text it literally is, and nothing is read
        assert!(result.is_ok(), "{result:?}");
        let ast = std::fs::read_to_string(&args[3]).expect("read ast");
        assert!(ast.contains("{% set page="), "{ast}");
    }

    #[test]
    fn test_cmd_parse_writes_the_rendered_source_when_asked() {
        // Given
        let args = parse_args_for(
            "rinx_cmd_parse_jinja_dump",
            "{% set page=\"doc.rst\" %}\nSource of {{ page }}.\n",
        );
        let dump = std::path::Path::new(&args[1])
            .parent()
            .expect("input has a directory")
            .join("rendered.rst");
        let args = [
            args,
            vec![
                "--jinja".to_string(),
                "--dump-rendered".to_string(),
                dump.to_str().expect("utf-8 temp path").to_string(),
            ],
        ]
        .concat();

        // When
        cmd_parse(&args).expect("parses");

        // Then the file holds exactly what the parser saw
        let rendered = std::fs::read_to_string(&dump).expect("read dump");
        assert_eq!(rendered, "\nSource of doc.rst.\n");
    }

    #[test]
    fn test_parse_default_domain_flag_defaults_to_py_when_absent() {
        // Given
        let args: Vec<String> = vec![];

        // When
        let result = parse_default_domain_flag(&args).unwrap();

        // Then
        assert_eq!(result, ast::Domain::Py);
    }

    #[test]
    fn test_parse_default_domain_flag_parses_explicit_c() {
        // Given
        let args = vec!["--default-domain".to_string(), "c".to_string()];

        // When
        let result = parse_default_domain_flag(&args).unwrap();

        // Then
        assert_eq!(result, ast::Domain::C);
    }

    #[test]
    fn test_parse_default_domain_flag_rejects_invalid_value() {
        // Given
        let args = vec!["--default-domain".to_string(), "rust".to_string()];

        // When
        let result = parse_default_domain_flag(&args);

        // Then
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid --default-domain")
        );
    }

    #[test]
    fn test_parse_default_domain_flag_rejects_std() {
        // Given — `std` is a valid `ast::Domain` (needed for `ObjectType`
        // keys), but not a valid *default* domain: several bare-role code
        // paths assume `default_domain` is always `py` or `c`.
        let args = vec!["--default-domain".to_string(), "std".to_string()];

        // When
        let result = parse_default_domain_flag(&args);

        // Then
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid --default-domain")
        );
    }
}
