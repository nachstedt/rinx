//! The box every `<table>` is written in, so that a table wider than the text
//! scrolls in place. The box, rather than the table, is what scrolls: a table
//! given `display: block` stops filling the column, and some browsers no longer
//! announce it as a table.

/// Writes the table that `render_table` writes, inside its scrolling box.
pub(crate) fn render_in_table_wrapper(html: &mut String, render_table: impl FnOnce(&mut String)) {
    html.push_str("<div class=\"table-wrapper\">\n");
    render_table(html);
    html.push_str("</div>\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_in_table_wrapper_puts_the_table_inside_the_box() {
        // Given — a page with text before the table
        let mut html = String::from("<p>before</p>\n");

        // When
        render_in_table_wrapper(&mut html, |html| html.push_str("<table></table>\n"));

        // Then
        assert_eq!(
            html,
            "<p>before</p>\n<div class=\"table-wrapper\">\n<table></table>\n</div>\n"
        );
    }
}
