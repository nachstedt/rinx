//! What `assets/default.css` promises about lists written inside one another.

/// `selectors` without what is in parentheses, which names no element the rule
/// styles.
fn without_parentheses(selectors: &str) -> String {
    let mut depth = 0_usize;
    selectors
        .chars()
        .filter(|&c| {
            depth += usize::from(c == '(');
            let outside = depth == 0;
            depth = depth.saturating_sub(usize::from(c == ')'));
            outside
        })
        .collect()
}

/// The selectors of `css` that reach a `dt` or `dd` through any number of
/// elements, and so style a list nested inside as the one they name.
fn descendant_list_selectors(css: &str) -> Vec<String> {
    let mut code = String::new();
    let mut rest = css;
    while let Some((before, comment)) = rest.split_once("/*") {
        code.push_str(before);
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    code.push_str(rest);
    code.split('{')
        .filter_map(|block| block.rsplit(['}', ';']).next())
        .flat_map(|selectors| {
            without_parentheses(selectors)
                .split(',')
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|selector| {
            let parts: Vec<&str> = selector.split_whitespace().collect();
            parts.windows(2).any(|pair| {
                let element = pair[1].split([':', '.', '#', '[']).next();
                matches!(element, Some("dt" | "dd")) && !matches!(pair[0], ">" | "+" | "~")
            })
        })
        .map(|selector| selector.trim().to_string())
        .collect()
}

#[test]
fn test_without_parentheses_drops_nested_parentheses() {
    // Given
    let selectors = "dl:where(:not(.a, .b)) > dt, p";

    // When
    let stripped = without_parentheses(selectors);

    // Then
    assert_eq!(stripped, "dl:where > dt, p");
}

#[test]
fn test_descendant_list_selectors_finds_only_the_descendant_combinator() {
    // Given
    let css = "/* dl a dt */ dl.a dt, dl.b > dt:hover::after { x: 1 }\n\
               @media print { dl.c dd > p { x: 1 } }\n\
               dl:where(:not(.a, .b)) > dt + dd, dt { x: 1 }";

    // When
    let found = descendant_list_selectors(css);

    // Then
    assert_eq!(found, ["dl.a dt", "dl.c dd > p"]);
}

#[test]
fn test_default_css_styles_only_the_terms_and_definitions_of_the_list_it_names() {
    // Given
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/default.css");
    let css = std::fs::read_to_string(path).expect("assets/default.css must be readable");

    // When
    let found = descendant_list_selectors(&css);

    // Then
    assert_eq!(found, Vec::<String>::new());
}
