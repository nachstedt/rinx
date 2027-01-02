//! `rinx init --from-sphinx`: a migration from the command line, of a
//! project nobody has open.
//!
//! It is the server's own discovery and scan, run once and in-process, so
//! the plan is the one the editor's source action makes of the same
//! project. Only the `conf.py` run differs: it is granted by `--python`
//! rather than asked of the editor.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::finding::MigrationFinding;
use super::plan::{MigrationOptions, MigrationPlan, plan_migration};
use crate::project::{
    CONF_RUN_TIMEOUT, ConfEvaluation, ConfEvaluations, Project, ProjectSource,
    discover_projects_with, read_conf_source, run_conf, scan_projects,
};

/// The file that makes a directory a Sphinx project.
const CONF_FILE: &str = "conf.py";

/// What `rinx init --from-sphinx` is told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InitOptions {
    /// The interpreter `conf.py` runs in, where reading it falls short.
    pub python: Option<PathBuf>,
    pub migration: MigrationOptions,
}

/// What migrating the Sphinx project whose `conf.py` is in `directory`
/// writes.
///
/// # Errors
///
/// When `directory` holds no `conf.py`.
pub fn init_from_sphinx(directory: &Path, options: &InitOptions) -> Result<MigrationPlan> {
    let conf = directory.join(CONF_FILE);
    if !conf.is_file() {
        bail!("{} holds no {CONF_FILE}", directory.display());
    }
    let mut run_failure = None;
    let mut evaluations = ConfEvaluations::new();
    if let Some(python) = &options.python {
        // The text discovery reads, so that it takes this run for the file's.
        let conf_text = read_conf_source(&conf).text;
        let outcome = run_conf(python, &conf, CONF_RUN_TIMEOUT);
        if let Err(failure) = &outcome {
            run_failure = Some(MigrationFinding::ConfRunFailed {
                message: failure.message.clone(),
            });
        }
        evaluations.insert(
            conf.clone(),
            ConfEvaluation {
                conf_text,
                interpreter: python.clone(),
                outcome,
            },
        );
    }
    let Some(mut discovered) = discover_projects_with(directory, &evaluations, Vec::new())
        .into_iter()
        .find(|project| {
            matches!(&project.model.source, ProjectSource::SphinxConf { conf: found } if *found == conf)
        })
    else {
        bail!("{} is no Sphinx project", directory.display());
    };
    if options.migration.jinja && discovered.model.settings.parse.jinja.is_none() {
        // Rendered as the build will render it, so the templates an
        // `{% include %}` reads are among the documents' reads.
        discovered.model.settings.parse.jinja = Some(Vec::new());
    }
    let Some(scanned) = scan_projects(vec![discovered], &|_, _| {}).pop() else {
        bail!("{} could not be scanned", directory.display());
    };
    let mut project = Project::new(0, scanned.discovered);
    project.record_scanned(scanned.documents);
    let Some(mut plan) = plan_migration(&mut project, &options.migration) else {
        bail!("{} is no Sphinx project", directory.display());
    };
    plan.findings.splice(0..0, run_failure);
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migration::plan::PlannedContent;
    use crate::migration::test_support::{created, temp_tree, written};
    #[cfg(unix)]
    use crate::test_scripts::write_executable_script;
    #[cfg(unix)]
    use std::fs;

    const INDEX: &str = "Home\n====\n\n.. toctree::\n\n   guide\n\n\
        .. include:: includes/snippet.rst\n\n\
        .. image:: _static/logo.png\n\n\
        :download:`data <data/a.csv>`\n";

    #[cfg(unix)]
    #[test]
    fn test_init_from_sphinx_takes_the_run_of_a_conf_py_it_cannot_decode() {
        // Given — a `conf.py` only Python reads, and an interpreter printing
        // what running it would
        let root = temp_tree("undecodable_conf", &[("index.rst", "Home\n====\n")]);
        fs::write(
            root.join("conf.py"),
            b"# coding: iso-8859-15\nproject = 'Caf\xe9'\n",
        )
        .expect("conf.py");
        let python = root.join("python");
        write_executable_script(
            &python,
            "#!/bin/sh\nprintf '{\"values\": {\"project\": \"%s\"}, \"imported\": []}' \"'Ran'\"\n",
        );
        let options = InitOptions {
            python: Some(python),
            ..InitOptions::default()
        };

        // When
        let plan = init_from_sphinx(&root, &options).expect("a plan");

        // Then
        let site = created(&plan, &root, "rinx.toml");
        assert!(site.contains("project = \"Ran\"\n"), "{site}");
        assert!(plan.findings.is_empty(), "{:?}", plan.findings);
    }

    #[test]
    fn test_init_from_sphinx_declares_what_the_documents_read_show_and_link() {
        // Given
        let root = temp_tree(
            "plain",
            &[
                (
                    "conf.py",
                    "project = 'Demo'\nrelease = '1.0'\n\
                     exclude_patterns = ['drafts', 'includes']\n\
                     rst_prolog = '.. |x| replace:: y'\n",
                ),
                ("index.rst", INDEX),
                ("guide.rst", "Guide\n=====\n"),
                ("includes/snippet.rst", "Snippet.\n"),
                ("drafts/old.rst", "Old\n===\n"),
                ("_static/logo.png", "png"),
                ("data/a.csv", "a,b\n"),
            ],
        );

        // When
        let plan = init_from_sphinx(&root, &InitOptions::default()).expect("a plan");

        // Then
        assert_eq!(
            written(&plan, &root),
            ["BUILD.bazel", "MODULE.bazel", "rinx.toml", "rst_prolog.txt"]
        );
        assert!(plan.findings.is_empty(), "{:?}", plan.findings);
        assert!(plan.conflicts().is_empty());
        let build = created(&plan, &root, "BUILD.bazel");
        for line in [
            "            \"bazel-*/**\",\n            \"drafts/**\",\n            \"includes/**\",\n",
            "    parse_data = [\"includes/snippet.rst\"],\n",
            "    images = [\"_static/logo.png\"],\n",
            "    downloads = [\"data/a.csv\"],\n",
            "    rst_prolog = \"rst_prolog.txt\",\n",
        ] {
            assert!(build.contains(line), "{line:?} missing from:\n{build}");
        }
        assert!(!build.contains("diagrams"), "{build}");
        assert_eq!(
            created(&plan, &root, "rst_prolog.txt"),
            ".. |x| replace:: y\n"
        );
        let site = created(&plan, &root, "rinx.toml");
        assert!(
            site.contains("project = \"Demo\"\nversion = \"1.0\"\n"),
            "{site}"
        );
        assert!(created(&plan, &root, "MODULE.bazel").contains("module(name = \"demo_docs\")"));
    }

    #[test]
    fn test_init_from_sphinx_turns_search_off_for_a_document_taking_its_page() {
        // Given — one project with a root `search.rst`, one without
        let taken = temp_tree(
            "search_taken",
            &[
                ("conf.py", "exclude_patterns = []\n"),
                ("index.rst", "Home\n====\n"),
                ("search.rst", "Search\n======\n"),
            ],
        );
        let free = temp_tree(
            "search_free",
            &[("conf.py", ""), ("index.rst", "Home\n====\n")],
        );

        // When
        let plan = |root: &Path| init_from_sphinx(root, &InitOptions::default()).expect("a plan");

        let without_search = plan(&taken);
        let with_search = plan(&free);

        // Then
        assert!(created(&without_search, &taken, "BUILD.bazel").contains("    search = False,\n"));
        assert_eq!(
            without_search.findings,
            [MigrationFinding::SearchPageTaken {
                path: taken.join("search.rst")
            }]
        );
        assert!(!created(&with_search, &free, "BUILD.bazel").contains("search ="));
        assert!(
            with_search.findings.is_empty(),
            "{:?}",
            with_search.findings
        );
    }

    #[test]
    fn test_init_from_sphinx_carries_parser_settings_over_without_a_parse_config() {
        // Given
        let index = ("index.rst", "Home\n====\n");
        let off = (
            "conf.py",
            "smartquotes = False\nadd_function_parentheses = False\n",
        );
        let bare = temp_tree("parser_settings", &[off, index]);
        let configured = temp_tree(
            "parser_settings_configured",
            &[off, index, ("rinx_parser.toml", "ignored_roles = []\n")],
        );

        // When
        let plan = |root: &Path| init_from_sphinx(root, &InitOptions::default()).expect("a plan");

        // Then — a file of the project's own is never written over
        assert_eq!(
            created(&plan(&bare), &bare, "rinx_parser.toml"),
            "smartquotes = false\nadd_function_parentheses = false\n"
        );
        assert!(
            !written(&plan(&configured), &configured).contains(&"rinx_parser.toml".to_string())
        );
        for root in [&bare, &configured] {
            assert!(
                created(&plan(root), root, "BUILD.bazel")
                    .contains("parse_config = \"rinx_parser.toml\"")
            );
        }
    }

    #[test]
    fn test_init_from_sphinx_extends_an_enclosing_module_and_names_documents_from_its_root() {
        // Given — CPython's shape: the workspace above, conf.py in `Doc/`
        let workspace = temp_tree(
            "enclosing",
            &[
                ("MODULE.bazel", "module(name = \"bench\")\n"),
                ("Doc/conf.py", "root_doc = 'contents'\n"),
                ("Doc/contents.rst", "Contents\n========\n"),
            ],
        );
        let root = workspace.join("Doc");

        // When
        let plan = init_from_sphinx(&root, &InitOptions::default()).expect("a plan");

        // Then
        let module = plan
            .files
            .iter()
            .find(|file| file.path == workspace.join("MODULE.bazel"))
            .expect("the module is extended");
        let PlannedContent::Append(appended) = &module.content else {
            panic!("appended, not {module:?}");
        };
        assert!(appended.starts_with("\n# Added by"), "{appended}");
        assert!(created(&plan, &root, "rinx.toml").contains("root_doc = \"Doc/contents\"\n"));
        assert!(!created(&plan, &root, "BUILD.bazel").contains("bazel-*"));
    }

    #[test]
    fn test_init_from_sphinx_leaves_a_module_depending_on_rinx_alone() {
        // Given
        let root = temp_tree(
            "depends",
            &[
                (
                    "MODULE.bazel",
                    "bazel_dep(name = \"rinx\", version = \"0.1.0\")\n",
                ),
                ("conf.py", ""),
                ("index.rst", "Home\n====\n"),
            ],
        );

        // When
        let plan = init_from_sphinx(&root, &InitOptions::default()).expect("a plan");

        // Then
        assert_eq!(written(&plan, &root), ["BUILD.bazel", "rinx.toml"]);
    }

    #[test]
    fn test_init_from_sphinx_writes_the_entity_schema_of_a_needs_project() {
        // Given
        let root = temp_tree(
            "needs",
            &[
                (
                    "conf.py",
                    "extensions = ['sphinx_needs']\n\
                     needs_types = [{'directive': 'req', 'title': 'Requirement', \
                     'prefix': 'R_', 'color': '#BFD8D2', 'style': 'node'}]\n",
                ),
                ("index.rst", "Home\n====\n\n.. req:: Login\n   :id: R_1\n"),
            ],
        );

        // When
        let plan = init_from_sphinx(&root, &InitOptions::default()).expect("a plan");

        // Then
        let schema = created(&plan, &root, "entities.toml");
        assert!(schema.contains("req"), "{schema}");
        assert_eq!(
            created(&plan, &root, "BUILD.bazel")
                .matches("entity_schema = \"entities.toml\"")
                .count(),
            2
        );
    }

    #[test]
    fn test_init_from_sphinx_reports_what_it_cannot_carry_over() {
        // Given
        let outside = temp_tree("outside_file", &[("shared.txt", "shared\n")]);
        let root = temp_tree(
            "findings",
            &[
                (
                    "conf.py",
                    "extensions = ['sphinx.ext.intersphinx']\n\
                     intersphinx_mapping = {'python': ('https://docs.python.org/3', None)}\n\
                     version = get_version()\n",
                ),
                (
                    "index.rst",
                    "Home\n====\n\n.. literalinclude:: ../rinx_lsp_init_outside_file/shared.txt\n\n\
                     .. image:: missing.png\n",
                ),
            ],
        );

        // When
        let plan = init_from_sphinx(&root, &InitOptions::default()).expect("a plan");

        // Then
        assert_eq!(
            plan.findings,
            [
                MigrationFinding::UnreadSetting {
                    setting: "version".to_string(),
                    path: root.join("conf.py"),
                    line: Some(3),
                    is_item: false,
                },
                MigrationFinding::Inventory {
                    name: "python".to_string(),
                    base_url: "https://docs.python.org/3".to_string(),
                },
                MigrationFinding::OutsideSourceRoot {
                    path: outside.join("shared.txt"),
                    label: None,
                },
                MigrationFinding::MissingFile {
                    path: root.join("missing.png")
                },
            ]
        );
    }

    #[test]
    fn test_init_from_sphinx_lists_the_types_intersphinx_finds() {
        // Given
        const EVERY_TYPE: &str =
            "unprefixed_types = [\"c\", \"cpp\", \"js\", \"py\", \"rst\", \"std\"]\n";
        let mapping = "extensions = ['sphinx.ext.intersphinx']\n\
                       intersphinx_mapping = {'python': ('https://docs.python.org/3', None)}\n";
        let all_but_pages = "unprefixed_types = [\"c\", \"cpp\", \"js\", \"py\", \"rst\", \
                             \"std:cmdoption\", \"std:confval\", \"std:envvar\", \"std:label\", \
                             \"std:term\", \"std:token\"]\n";
        for (name, conf, expected) in [
            ("types_default", mapping.to_string(), Some(all_but_pages)),
            (
                "types_disabled",
                format!("{mapping}intersphinx_disabled_reftypes = ['std:*', 'py:*']\n"),
                Some("unprefixed_types = [\"c\", \"cpp\", \"js\", \"rst\"]\n"),
            ),
            (
                "types_none",
                format!("{mapping}intersphinx_disabled_reftypes = ['*']\n"),
                None,
            ),
            ("types_without_mapping", String::new(), None),
            (
                "types_of_links",
                mapping.replace("['", "['myst_parser', '"),
                Some(EVERY_TYPE),
            ),
            (
                "types_of_links_disabled",
                format!(
                    "{}intersphinx_disabled_reftypes = ['std:doc', 'py:*', '*']\n",
                    mapping.replace("['", "['myst_parser', '")
                ),
                Some(EVERY_TYPE),
            ),
            (
                // Of no domain of Sphinx's own, or no type: the list has neither
                "types_of_links_unlisted",
                format!(
                    "{}intersphinx_disabled_reftypes = ['cmake:*', 'py:obj']\n",
                    mapping.replace("['", "['myst_parser', '")
                ),
                Some(EVERY_TYPE),
            ),
        ] {
            let root = temp_tree(name, &[("conf.py", &conf), ("index.rst", "Home\n====\n")]);

            // When
            let plan = init_from_sphinx(&root, &InitOptions::default()).expect("a plan");

            // Then
            let toml = created(&plan, &root, "rinx.toml");
            match expected {
                Some(line) => assert!(toml.contains(line), "{toml}"),
                None => assert!(!toml.contains("unprefixed_types"), "{toml}"),
            }
            let enabled = plan.findings.iter().filter_map(|finding| match finding {
                MigrationFinding::EnabledTypes { types, line, .. } => Some((types.clone(), *line)),
                _ => None,
            });
            let of_roles = ["*", "py:*"].map(str::to_string).to_vec();
            let told: &[_] = if name == "types_of_links_disabled" {
                &[(of_roles, Some(3))]
            } else {
                &[]
            };
            assert_eq!(enabled.collect::<Vec<_>>(), told, "{name}");
        }
    }

    #[test]
    fn test_init_from_sphinx_renders_templates_when_told_to() {
        // Given — a `source-read` hook, which reading conf.py cannot see
        let root = temp_tree(
            "jinja",
            &[
                ("conf.py", ""),
                ("index.rst", "Home\n====\n\n{% include \"snippet.txt\" %}\n"),
                ("snippet.txt", "Included.\n"),
            ],
        );
        let options = InitOptions {
            migration: MigrationOptions { jinja: true },
            ..InitOptions::default()
        };

        // When
        let plan = init_from_sphinx(&root, &options).expect("a plan");

        // Then
        let build = created(&plan, &root, "BUILD.bazel");
        assert!(build.contains("    jinja = True,\n"), "{build}");
        assert!(
            build.contains("    parse_data = [\"snippet.txt\"],\n"),
            "{build}"
        );
    }

    #[test]
    fn test_init_from_sphinx_names_the_files_it_would_overwrite() {
        // Given
        let root = temp_tree(
            "conflict",
            &[
                ("conf.py", ""),
                ("index.rst", "Home\n====\n"),
                ("BUILD.bazel", ""),
            ],
        );

        // When
        let plan = init_from_sphinx(&root, &InitOptions::default()).expect("a plan");

        // Then
        assert_eq!(plan.conflicts(), [root.join("BUILD.bazel").as_path()]);
    }

    #[test]
    fn test_init_from_sphinx_refuses_a_directory_without_conf_py() {
        // Given
        let root = temp_tree("no_conf", &[("index.rst", "Home\n====\n")]);

        // When
        let error = init_from_sphinx(&root, &InitOptions::default()).unwrap_err();

        // Then
        assert!(error.to_string().contains("holds no conf.py"), "{error}");
    }
}
