//! The `class` attribute of an element.

/// ` class="…"` with `classes`, or nothing if there are none. It goes directly
/// behind the name of the tag or another attribute.
pub(crate) fn class_attribute<'c>(classes: impl IntoIterator<Item = &'c str>) -> String {
    let mut attribute = String::new();
    for class in classes {
        attribute.push_str(if attribute.is_empty() {
            " class=\""
        } else {
            " "
        });
        attribute.push_str(&html_escape::encode_double_quoted_attribute(class));
    }
    if !attribute.is_empty() {
        attribute.push('"');
    }
    attribute
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_class_attribute_is_nothing_without_a_class_and_escapes_each() {
        // Given
        let cases: [(&[&str], &str); 3] = [
            (&[], ""),
            (&["a"], " class=\"a\""),
            (&["a", "b\"><"], " class=\"a b&quot;&gt;&lt;\""),
        ];

        for (classes, expected) in cases {
            // When
            let written = class_attribute(classes.iter().copied());

            // Then
            assert_eq!(written, expected);
        }
    }
}
