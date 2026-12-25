//! Twins written by hand, in `samples/`.
//!
//! A file holds any number of them, each a line `%%% ` with a title, the
//! reStructuredText, a line `%%%` and the Markdown. A later kind of markup gets a
//! file of its own or more twins in these. A sample with a
//! directive rinx does not know says "unknown directive" in its title.

use std::collections::BTreeSet;
use std::path::Path;

use crate::compare::{difference, holds_unknown_directive};
use rinx_ast::Domain;

use crate::support::{for_each_directive, for_each_role, schema, written_name};

/// One construct in both formats.
struct Sample {
    title: String,
    rst: String,
    myst: String,
}

/// The samples of each file in `samples/`, in order.
fn samples() -> Vec<Sample> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/twins/samples");
    let mut files: Vec<_> = std::fs::read_dir(directory)
        .expect("the samples")
        .map(|entry| entry.expect("a file").path())
        .filter(|path| path.extension().is_some_and(|suffix| suffix == "txt"))
        .collect();
    files.sort();
    files
        .iter()
        .flat_map(|path| {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let text = std::fs::read_to_string(path).expect("a readable sample");
            read_samples(&name, &text)
        })
        .collect()
}

/// The samples in `text`, the content of the file called `name`.
fn read_samples(name: &str, text: &str) -> Vec<Sample> {
    let mut parts = text.split("%%% ");
    parts.next();
    parts
        .map(|sample| {
            let (title, texts) = sample.split_once('\n').expect("a title");
            let (rst, myst) = texts
                .split_once("\n%%%\n")
                .unwrap_or_else(|| panic!("{name}: '{title}' has one text"));
            Sample {
                title: format!("{name}: {title}"),
                rst: format!("{rst}\n"),
                myst: myst.to_string(),
            }
        })
        .collect()
}

/// The names of the directives `sample` writes in both formats.
fn names_in(sample: &Sample) -> BTreeSet<String> {
    let in_rst = sample.rst.lines().filter_map(|line| {
        let (name, _) = line.trim_start().strip_prefix(".. ")?.split_once("::")?;
        Some(name.to_string())
    });
    let in_myst: BTreeSet<String> = sample
        .myst
        .lines()
        .filter_map(|line| {
            let fence = line.trim_start_matches(['`', '~', ' ', '>', '-', '*']);
            let (name, _) = fence.strip_prefix('{')?.split_once('}')?;
            Some(name.to_string())
        })
        .collect();
    in_rst.filter(|name| in_myst.contains(name)).collect()
}

/// The names of the roles `sample` writes in both formats.
fn roles_in(sample: &Sample) -> BTreeSet<String> {
    let before = |text: &str, end: &str| -> Vec<String> {
        let pieces: Vec<&str> = text.split(end).collect();
        let before = pieces.split_last().map_or(&[][..], |(_, before)| before);
        before.iter().map(ToString::to_string).collect()
    };
    let name_at_end = |text: &String| {
        let is_in_name =
            |character: char| character.is_alphanumeric() || "_-+:".contains(character);
        let start = text.trim_end_matches(is_in_name).len();
        text[start..].trim_start_matches(':').to_string()
    };
    let in_myst: BTreeSet<String> = before(&sample.myst, "}`").iter().map(name_at_end).collect();
    before(&sample.rst, ":`")
        .iter()
        .map(name_at_end)
        .filter(|name| in_myst.contains(name))
        .collect()
}

#[test]
fn test_samples_read_the_same_in_both_formats() {
    // Given
    let schema = schema();

    // When
    let differences: Vec<String> = samples()
        .iter()
        .filter_map(|sample| {
            let shown = difference(&sample.rst, &sample.myst, &schema)?;
            Some(format!("=== {}\n{shown}", sample.title))
        })
        .collect();

    // Then
    let count = differences.len();
    assert!(
        differences.is_empty(),
        "{count} differ:\n{}",
        differences.join("\n\n")
    );
}

#[test]
fn test_only_samples_about_them_hold_unknown_directives() {
    // Given
    let schema = schema();

    // When
    let undeclared: Vec<String> = samples()
        .into_iter()
        .filter(|sample| {
            holds_unknown_directive(&sample.rst, &schema)
                != sample.title.contains("unknown directive")
        })
        .map(|sample| sample.title)
        .collect();

    // Then
    assert!(undeclared.is_empty(), "{undeclared:?}");
}

#[test]
fn test_every_directive_has_a_sample() {
    // Given
    let written: BTreeSet<String> = samples().iter().flat_map(names_in).collect();

    // When
    let mut missing = Vec::new();
    for_each_directive(&schema(), |domain, spec| {
        let is_written =
            |name: &str| written.contains(name) || written.contains(&written_name(domain, name));
        if !spec.names.iter().any(|name| is_written(name)) {
            missing.push(written_name(domain, spec.names[0]));
        }
    });

    // Then
    assert!(
        missing.is_empty(),
        "no sample in tests/twins/samples: {missing:?}"
    );
}

#[test]
fn test_every_role_has_a_sample() {
    // Given
    let written: BTreeSet<String> = samples().iter().flat_map(roles_in).collect();

    // When
    let mut missing = Vec::new();
    for_each_role(&schema(), |names, domains, _| {
        let is_written = |name: &str| {
            let qualified = |domain: &Domain| written.contains(&written_name(Some(*domain), name));
            written.contains(name) || domains.iter().any(qualified)
        };
        if !names.iter().any(|name| is_written(name)) {
            missing.push(names[0].to_string());
        }
    });

    // Then
    assert!(
        missing.is_empty(),
        "no sample in tests/twins/samples: {missing:?}"
    );
}

#[test]
fn test_roles_in_finds_those_of_both_formats() {
    // Given
    let sample = Sample {
        title: String::new(),
        rst: "(:c:func:`a`) :b:`c` :d:`e`".to_string(),
        myst: "({c:func}`a`) {b}`c` :d:`e` {f}`g`".to_string(),
    };

    // When / Then
    assert_eq!(
        roles_in(&sample),
        BTreeSet::from(["b".to_string(), "c:func".to_string()])
    );
}

#[test]
fn test_read_samples_splits_a_file() {
    // Given
    let text = "About.\n%%% one\n.. a::\n%%%\n```{a}\n```\n%%% two\nx\n%%%\ny\n";

    // When
    let samples = read_samples("f", text);

    // Then
    assert_eq!(samples.len(), 2);
    assert_eq!(
        (samples[0].rst.as_str(), samples[0].myst.as_str()),
        (".. a::\n", "```{a}\n```\n")
    );
    assert_eq!(names_in(&samples[0]), BTreeSet::from(["a".to_string()]));
    assert_eq!(samples[1].title, "f: two");
}
