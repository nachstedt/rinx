//! No link or image of Markdown leads to a script, a local file or a page made
//! of data, however its destination is written.

use rinx_analyzer::{IndexSettings, build_project_index_reporting};
use rinx_entity::EntitySchema;
use rinx_parser::{ParseCtx, load_parser_config};

/// What `source` renders to, with the parser's configuration `config`.
fn page(source: &str, config: &str) -> String {
    let config = load_parser_config(config).expect("valid");
    let ctx = ParseCtx::default().with_parser_config(&config);
    let document = rinx_parser::parse("index.md", source, &ctx).document;
    let settings = IndexSettings::new("index");
    let documents = [document];
    let built = build_project_index_reporting(&documents, &settings, &EntitySchema::default());
    rinx_renderer::render(&documents[0], &built.index, "index").html
}

/// The value of each `href` and `src` of `html`, without its escaping.
fn addresses(html: &str) -> Vec<String> {
    [" href=\"", " src=\""]
        .iter()
        .flat_map(|attribute| html.split(attribute).skip(1))
        .filter_map(|rest| rest.split('"').next())
        .map(|value| {
            [
                ("&lt;", "<"),
                ("&gt;", ">"),
                ("&quot;", "\""),
                ("&amp;", "&"),
            ]
            .iter()
            .fold(value.to_string(), |value, (from, to)| {
                value.replace(from, to)
            })
        })
        .collect()
}

/// `address` as a browser reads it (<https://url.spec.whatwg.org/#url-parsing>):
/// without control characters and spaces around it and tabs and line endings
/// anywhere, and with its scheme in lower case.
fn as_browsers_read(address: &str) -> String {
    let read: String = address
        .trim_matches(|character| character <= ' ')
        .chars()
        .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
        .collect();
    match read.split_once(':') {
        Some((scheme, rest)) => format!("{}:{rest}", scheme.to_ascii_lowercase()),
        None => read,
    }
}

/// Whether a browser following `address` runs a script, or opens a local file
/// or a page made of data.
fn is_dangerous(address: &str) -> bool {
    let read = as_browsers_read(address);
    ["javascript:", "vbscript:", "file:", "data:"]
        .iter()
        .any(|scheme| read.starts_with(scheme))
}

/// Each way to write `scheme`, which is `before` and `after` in one, so that a
/// parser may take it for something else.
fn disguises(before: &str, after: &str) -> Vec<String> {
    let mut written = Vec::new();
    for hidden in [
        "",
        "\t",
        "\n",
        "\r",
        "\0",
        "\u{1}",
        "&#9;",
        "&#10;",
        "&#13;",
        "&#0;",
        "&#1;",
        "&Tab;",
        "&NewLine;",
        "%09",
        "%0A",
        "%0d",
        "%00",
        "%01",
        "%20",
        "&#37;09",
        "\\\t",
        "\u{ad}",
        "\u{200b}",
    ] {
        written.extend([
            format!("{before}{hidden}{after}"),
            format!("{hidden}{before}{after}"),
            format!("{before}{after}{hidden}"),
            format!("{hidden}{hidden}{before}{hidden}{after}"),
        ]);
    }
    let scheme = format!("{before}{after}");
    let first = scheme.as_bytes()[0];
    let rest = &scheme[1..];
    written.extend([
        scheme.to_uppercase(),
        format!("{}{rest}", char::from(first).to_ascii_uppercase()),
        format!("&#{first};{rest}"),
        format!("&#x{first:x};{rest}"),
        format!("%{first:x}{rest}"),
        format!("&#37;{first:x}{rest}"),
        format!("%25{first:x}{rest}"),
        format!(" {scheme}"),
        format!("&nbsp;{scheme}"),
        format!("&#32;{scheme}"),
        format!("./{scheme}"),
        format!("\\{scheme}"),
    ]);
    written
}

#[test]
fn test_a_browser_reads_an_address_without_what_hides_its_scheme() {
    // Given
    let dangerous = [
        "javascript:a",
        " \u{1}JavaScript:a",
        "java\tscr\nipt:a",
        "data\r:text/html,a",
    ];
    let harmless = [
        "java%09script:a",
        "#javascript:a",
        "./javascript:a",
        "a",
        "",
    ];

    // When / Then
    assert!(dangerous.into_iter().all(is_dangerous));
    assert!(!harmless.into_iter().any(is_dangerous));
}

#[test]
fn test_addresses_reads_links_and_images() {
    // Given
    let html = "<a class=\"x\" href=\"a&amp;b\">c</a><img src=\"d\" />";

    // When / Then
    assert_eq!(addresses(html), ["a&b", "d"]);
}

#[test]
fn test_no_destination_becomes_an_address_that_a_browser_should_not_follow() {
    // Given
    let schemes = [
        ("java", "script:", "alert(1)"),
        ("vb", "script:", "alert(1)"),
        ("data", ":", "text/html,a"),
        ("data", ":", "image/svg+xml;base64,a"),
        ("fi", "le:", "///etc/passwd"),
    ];
    let configs = ["", "[myst]\nall_links_external = true\n"];

    for (before, after, rest) in schemes {
        for destination in disguises(before, after) {
            let destination = destination + rest;
            // When — every way of Markdown to write a destination
            let source = format!(
                "[t]({destination}) [t](<{destination}>) [](<{destination}>) [r]\n\n\
                 <{destination}> <{destination}@e.org>\n\n\
                 ![t]({destination}) ![t](<{destination}>)\n\n\
                 [t](<#{destination}>) [t](<project:{destination}>) \
                 [t](<path:{destination}>) [t](<inv:{destination}>)\n\n\
                 <project:{destination}> <path:{destination}> <inv:{destination}>\n\n\
                 ![r]\n\n[r]: <{destination}>\n"
            );
            for config in configs {
                let html = page(&source, config);

                // Then
                for address in addresses(&html) {
                    assert!(!is_dangerous(&address), "{destination:?}: {address:?}");
                }
            }
        }
    }
}

#[test]
fn test_a_disguised_script_stays_the_relative_address_it_is() {
    // Given / When / Then — as with Sphinx
    for (destination, address) in [
        ("java&#9;script:alert(1)", "java%09script:alert(1)"),
        ("java%09script:alert(1)", "java%09script:alert(1)"),
        ("java%0Ascript:alert(1)", "java%0Ascript:alert(1)"),
        ("%01javascript:alert(1)", "%01javascript:alert(1)"),
        ("%20javascript:alert(1)", "%20javascript:alert(1)"),
        ("java%73cript:alert(1)", "java%73cript:alert(1)"),
    ] {
        let html = page(&format!("[t]({destination})"), "");
        assert_eq!(addresses(&html), [address]);
    }
}
