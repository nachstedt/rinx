//! The visible block a directive this build could not turn into content is
//! drawn as.
//!
//! Both [`rinx_ast::Directive::Unknown`] and
//! [`rinx_ast::Directive::Malformed`] render through here, because the
//! reason they exist is the same one: a directive that produced nothing at all
//! took every word written inside it off the page with it, and a reader had no
//! way to tell. Quoting the source back is what makes the loss visible, the way
//! `crate::math` shows LaTeX its backend could not read.
//!
//! The two differ only in what they say: an unknown name is named as unknown,
//! while a malformed directive prints the message its parse-time diagnostic
//! reported, so the page and the build log give one explanation.

use rinx_ast::Directive;

/// Renders the error block for `Unknown`, `Malformed` and
/// `RefusedSource`, or nothing for any other directive.
pub(super) fn render_directive_error(html: &mut String, directive: &Directive) {
    match directive {
        Directive::Unknown { name, source, .. } => {
            let message = format!("unknown directive type '{name}'");
            render_error_block(html, &message, Some(source));
        }
        Directive::Malformed {
            source, message, ..
        }
        | Directive::RefusedSource { source, message } => {
            render_error_block(html, message, Some(source));
        }
        _ => {}
    }
}

/// The visible error block itself: `message`, and the source it is about
/// quoted below it when there is one to quote.
///
/// Shared with the preview's failed diagrams
/// (`super::diagram_figure::render_diagram_failure`), which a page shows in
/// the same words and the same place a reader already knows.
pub(super) fn render_error_block(html: &mut String, message: &str, source: Option<&str>) {
    html.push_str("<div class=\"directive-error\">\n<p class=\"directive-error-message\">");
    html.push_str(&html_escape::encode_text(message));
    html.push_str("</p>\n");
    if let Some(source) = source {
        html.push_str("<pre class=\"directive-error-source\">");
        html.push_str(&html_escape::encode_text(source));
        html.push_str("</pre>\n");
    }
    html.push_str("</div>\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_directive_error_names_an_unknown_directive() {
        // Given
        let directive = Directive::Unknown {
            name: "mermaid".to_string(),
            argument: "flow".to_string(),
            body: "graph TD;".to_string(),
            source: "```{mermaid} flow\ngraph TD;\n```".to_string(),
        };
        let mut html = String::new();

        // When
        render_directive_error(&mut html, &directive);

        // Then
        assert!(html.contains("<div class=\"directive-error\">"));
        assert!(html.contains("unknown directive type 'mermaid'"));
        assert!(html.contains(">```{mermaid} flow\ngraph TD;\n```</pre>"));
    }

    #[test]
    fn test_render_directive_error_prints_a_malformed_directives_own_message() {
        // Given
        let directive = Directive::Malformed {
            name: "figure".to_string(),
            argument: String::new(),
            body: "A caption.".to_string(),
            source: ".. Figure::\n\n  A caption.".to_string(),
            message: "figure: the directive needs an image path".to_string(),
        };
        let mut html = String::new();

        // When
        render_directive_error(&mut html, &directive);

        // Then
        assert!(html.contains("figure: the directive needs an image path"));
        assert!(!html.contains("unknown directive type"));
        assert!(html.contains(">.. Figure::\n\n  A caption.</pre>"));
    }

    #[test]
    fn test_render_directive_error_quotes_a_malformed_substitution_definition_as_written() {
        // Given
        let directive = Directive::RefusedSource {
            source: ".. |a| <text>".to_string(),
            message: "substitution definition 'a' empty or invalid".to_string(),
        };
        let mut html = String::new();

        // When
        render_directive_error(&mut html, &directive);

        // Then
        assert!(html.contains("substitution definition 'a' empty or invalid"));
        assert!(html.contains(">.. |a| &lt;text&gt;</pre>"));
    }

    #[test]
    fn test_render_directive_error_escapes_the_source_it_quotes() {
        // Given
        let directive = Directive::Unknown {
            name: "raw".to_string(),
            argument: "html".to_string(),
            body: "<script>alert(\"x\")</script>".to_string(),
            source: ".. raw:: html\n\n   <script>alert(\"x\")</script>".to_string(),
        };
        let mut html = String::new();

        // When
        render_directive_error(&mut html, &directive);

        // Then
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn test_render_directive_error_ignores_any_other_directive() {
        // Given
        let directive = Directive::CNamespacePop;
        let mut html = String::new();

        // When
        render_directive_error(&mut html, &directive);

        // Then
        assert_eq!(html, "");
    }

    #[test]
    fn test_render_error_block_quotes_the_source_below_the_message() {
        // Given
        let mut html = String::new();

        // When
        render_error_block(&mut html, "it <broke>", Some("A -> B"));

        // Then
        assert_eq!(
            html,
            "<div class=\"directive-error\">\n<p class=\"directive-error-message\">it \
             &lt;broke&gt;</p>\n<pre class=\"directive-error-source\">A -&gt; B</pre>\n</div>\n"
        );
    }

    #[test]
    fn test_render_error_block_without_a_source_shows_only_the_message() {
        // Given
        let mut html = String::new();

        // When
        render_error_block(&mut html, "nothing matched", None);

        // Then
        assert!(!html.contains("<pre"), "{html}");
        assert!(html.contains("nothing matched"), "{html}");
    }
}
