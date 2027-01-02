//! Every subcommand of `rinx` and the flags it knows — the one list the
//! command line is checked against and the usage text is written from.

use anyhow::Result;

use super::{
    cmd_diagnostic_codes_rst, cmd_embed_assets, cmd_entity_json_schema, cmd_extract_doctests,
    cmd_genindex, cmd_index, cmd_init, cmd_inventory, cmd_lsp, cmd_merge_warnings, cmd_modindex,
    cmd_needs_schema, cmd_parse, cmd_rename_document, cmd_render, cmd_search_page,
    cmd_search_symbols, cmd_validate_assets, cmd_validate_toctree,
};

/// One flag a subcommand knows.
pub(crate) struct Flag {
    pub(super) name: &'static str,
    /// The values that follow it, as the usage text names them: one word for
    /// each, none for a switch. A name ending in `...` stands for any number
    /// of values.
    pub(super) value: &'static str,
    required: bool,
    pub(super) repeatable: bool,
}

impl Flag {
    const fn required(name: &'static str, value: &'static str) -> Self {
        Self {
            name,
            value,
            required: true,
            repeatable: false,
        }
    }

    const fn optional(name: &'static str, value: &'static str) -> Self {
        Self {
            name,
            value,
            required: false,
            repeatable: false,
        }
    }

    const fn repeated(name: &'static str, value: &'static str) -> Self {
        Self {
            name,
            value,
            required: false,
            repeatable: true,
        }
    }

    fn usage(&self) -> String {
        let written = format!("{} {}", self.name, self.value);
        let written = written.trim_end();
        match (self.required, self.repeatable) {
            (true, _) => written.to_string(),
            (false, false) => format!("[{written}]"),
            (false, true) => format!("[{written}]..."),
        }
    }
}

/// One subcommand: its name, the flags it knows and what runs it.
pub(crate) struct Subcommand {
    pub(crate) name: &'static str,
    pub(super) flags: &'static [Flag],
    pub(crate) run: fn(&[String]) -> Result<()>,
}

impl Subcommand {
    /// The line of the usage text naming this subcommand and its flags.
    pub(crate) fn usage(&self, program: &str) -> String {
        std::iter::once(format!("{program} {}", self.name))
            .chain(self.flags.iter().map(Flag::usage))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

const INPUT: Flag = Flag::required("--input", "<file>");
const OUTPUT: Flag = Flag::required("--output", "<file>");
const INDEX: Flag = Flag::required("--index", "<project.index>");
const CONFIG: Flag = Flag::required("--config", "<config.toml>");
const TEMPLATE: Flag = Flag::required("--template", "<template.html>");
const INPUTS: Flag = Flag::required("--inputs", "<file.ast>...");
const ENTITY_SCHEMA: Flag = Flag::optional("--entity-schema", "<entities.toml>");
/// Where the phase writes the warnings it prints, for `merge_warnings`.
const WARNINGS_SIDECAR: Flag = Flag::optional("--warnings-sidecar", "<warnings.json>");
/// Where a repository's files are, for naming them in a message.
const REPOSITORY: Flag = Flag::repeated("--repository", "<project_root> <directory>");
/// What every page of the site's own is written from.
const SITE_PAGE: &[Flag] = &[INDEX, OUTPUT, CONFIG, TEMPLATE];

pub(crate) const SUBCOMMANDS: &[Subcommand] = &[
    Subcommand {
        name: "parse",
        flags: &[
            INPUT,
            OUTPUT,
            Flag::optional("--default-domain", "<py|c>"),
            Flag::optional("--default-role", "<role>"),
            ENTITY_SCHEMA,
            Flag::optional("--diagrams", ""),
            Flag::optional("--jinja", ""),
            Flag::optional("--jinja-context", "<name=value>..."),
            Flag::optional("--rst-prolog", "<file>"),
            Flag::optional("--rst-epilog", "<file>"),
            Flag::optional("--parse-config", "<parse.toml>"),
            Flag::repeated("--parse-file", "<project_path> <file>"),
            Flag::optional("--dump-rendered", "<file>"),
            Flag::optional("--site-module", "<module>"),
            Flag::optional("--namespace", "<name>"),
            REPOSITORY,
            WARNINGS_SIDECAR,
        ],
        run: cmd_parse,
    },
    Subcommand {
        name: "extract_doctests",
        flags: &[INPUT, OUTPUT],
        run: cmd_extract_doctests,
    },
    Subcommand {
        name: "embed_assets",
        flags: &[
            INPUT,
            OUTPUT,
            Flag::repeated("--image", "<project_path> <file>"),
        ],
        run: cmd_embed_assets,
    },
    Subcommand {
        name: "rename_document",
        flags: &[
            INPUT,
            OUTPUT,
            Flag::required("--embeds", "<embeds.json>"),
            Flag::required("--embeds-output", "<embeds.json>"),
            Flag::optional("--site-module", "<module>"),
        ],
        run: cmd_rename_document,
    },
    Subcommand {
        name: "validate_toctree",
        flags: &[
            INPUT,
            OUTPUT,
            Flag::optional("--allowed", "<path>..."),
            REPOSITORY,
        ],
        run: cmd_validate_toctree,
    },
    Subcommand {
        name: "index",
        flags: &[
            INPUTS,
            OUTPUT,
            Flag::optional("--config", "<config.toml>"),
            ENTITY_SCHEMA,
            Flag::repeated("--inventory", "<name> <base_url> <objects.inv>"),
            Flag::repeated("--domain-index", "<name>"),
            Flag::repeated("--download", "<path>"),
            Flag::optional("--search", ""),
            REPOSITORY,
            WARNINGS_SIDECAR,
        ],
        run: cmd_index,
    },
    Subcommand {
        name: "render",
        flags: &[
            INPUT,
            INDEX,
            Flag::required("--doc-path", "<rel_path>"),
            OUTPUT,
            CONFIG,
            TEMPLATE,
            ENTITY_SCHEMA,
            Flag::optional("--entity-templates", "<file>..."),
            Flag::optional("--embeds", "<file.embeds.json>"),
            Flag::optional("--diagram-outdir", "<puml_dir>"),
            Flag::optional("--search-output", "<file.html>"),
            Flag::optional("--strict-links", ""),
            Flag::optional("--warnings-output", "<file.warnings.json>"),
            REPOSITORY,
            WARNINGS_SIDECAR,
        ],
        run: cmd_render,
    },
    Subcommand {
        name: "genindex",
        flags: SITE_PAGE,
        run: cmd_genindex,
    },
    Subcommand {
        name: "modindex",
        flags: &[INDEX, OUTPUT, CONFIG, TEMPLATE, WARNINGS_SIDECAR],
        run: cmd_modindex,
    },
    Subcommand {
        name: "search_page",
        flags: SITE_PAGE,
        run: cmd_search_page,
    },
    Subcommand {
        name: "inventory",
        flags: &[INDEX, OUTPUT, CONFIG],
        run: cmd_inventory,
    },
    Subcommand {
        name: "search_symbols",
        flags: &[INDEX, OUTPUT, ENTITY_SCHEMA],
        run: cmd_search_symbols,
    },
    Subcommand {
        name: "validate_assets",
        flags: &[
            INPUTS,
            Flag::optional("--output", "<file>"),
            Flag::optional("--image-dir", "<dir>"),
            Flag::optional("--download-dir", "<dir>"),
            Flag::optional("--diagram-dirs", "<puml_dir>..."),
            REPOSITORY,
        ],
        run: cmd_validate_assets,
    },
    Subcommand {
        name: "merge_warnings",
        flags: &[Flag::required("--inputs", "<warnings.json>..."), OUTPUT],
        run: cmd_merge_warnings,
    },
    // The language server, for an editor rather than a build phase.
    Subcommand {
        name: "lsp",
        flags: &[
            Flag::optional("--stdio", ""),
            Flag::optional("--check", "<folder>"),
            Flag::optional("--python", "<exe>"),
            Flag::repeated("--manifest", "<file>"),
            Flag::repeated("--preview", "<document>"),
            Flag::repeated("--references", "<document>:<line>:<column>"),
            Flag::repeated("--rename", "<document>:<line>:<column>=<name>"),
            Flag::repeated("--symbols", "<query>"),
            Flag::repeated("--semantic-tokens", "<document>"),
        ],
        run: cmd_lsp,
    },
    // Migration aids, not pipeline phases: a Sphinx project's whole build,
    // and the entity schema a sphinx-needs `ubproject.toml` describes.
    Subcommand {
        name: "init",
        flags: &[
            Flag::required("--from-sphinx", "<dir>"),
            Flag::optional("--python", "<exe>"),
            Flag::optional("--jinja", ""),
            Flag::optional("--dry-run", ""),
        ],
        run: cmd_init,
    },
    Subcommand {
        name: "needs_schema",
        flags: &[
            Flag::required("--ubproject", "<ubproject.toml>"),
            Flag::optional("--schemas", "<schemas.json>"),
            OUTPUT,
        ],
        run: cmd_needs_schema,
    },
    // Developer tooling: the checked-in JSON Schema that editors validate an
    // `entities.toml` against, and `docs/diagnostics.rst`.
    Subcommand {
        name: "entity_json_schema",
        flags: &[],
        run: |_| {
            cmd_entity_json_schema();
            Ok(())
        },
    },
    Subcommand {
        name: "diagnostic_codes_rst",
        flags: &[],
        run: |_| {
            cmd_diagnostic_codes_rst();
            Ok(())
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    #[test]
    fn test_usage_brackets_what_may_be_left_out() {
        // Given
        let embed = SUBCOMMANDS
            .iter()
            .find(|subcommand| subcommand.name == "embed_assets")
            .unwrap();

        // When
        let usage = embed.usage("rinx");

        // Then
        assert_eq!(
            usage,
            "rinx embed_assets --input <file> --output <file> [--image <project_path> <file>]..."
        );
    }

    #[test]
    fn test_every_flag_the_bazel_rules_write_is_known() {
        // Given every `"--flag"` literal of the rules that run `rinx`
        // (`doctest.bzl` writes the doctest runner's flags instead)
        let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules");
        let written: BTreeSet<String> = ["library.bzl", "site.bzl", "project_path.bzl"]
            .iter()
            .flat_map(|file| {
                let text = std::fs::read_to_string(rules.join(file)).unwrap();
                text.split('"')
                    .filter(|literal| {
                        literal.strip_prefix("--").is_some_and(|name| {
                            !name.is_empty()
                                && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                        })
                    })
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect();

        // When
        let unknown: Vec<&String> = written
            .iter()
            .filter(|written| {
                !SUBCOMMANDS
                    .iter()
                    .flat_map(|subcommand| subcommand.flags)
                    .any(|flag| flag.name == written.as_str())
            })
            .collect();

        // Then
        assert!(written.contains("--strict-links"), "{written:?}");
        assert!(unknown.is_empty(), "{unknown:?}");
    }
}
