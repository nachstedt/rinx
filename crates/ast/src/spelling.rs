//! Finding the name an author meant in another letter case.
//!
//! docutils and Sphinx lower a directive's, a role's and an option's name
//! before they look it up, so `.. Note::` is `.. note::`. A schema may declare
//! names holding capitals, which that would never find, so a name written
//! exactly as it is declared always means itself.

/// Which of `names` `written` spells: the one written exactly so, else the
/// lower-case one docutils would look up, else the only one differing from it
/// in letter case alone. `None` when there is none, or when several differ so
/// and nothing says which is meant.
#[must_use]
pub fn find_spelling<'a>(
    written: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let lowered = written.to_lowercase();
    let mut in_lower_case = None;
    let mut in_another_case = None;
    let mut several = false;
    for name in names {
        if name == written {
            return Some(name);
        }
        if name == lowered {
            in_lower_case = Some(name);
        } else if name.to_lowercase() == lowered {
            several |= in_another_case.is_some_and(|found| found != name);
            in_another_case = Some(name);
        }
    }
    in_lower_case.or(in_another_case.filter(|_| !several))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_spelling_ignores_case() {
        // Given / When / Then
        assert_eq!(find_spelling("Note", ["tip", "note"]), Some("note"));
        assert_eq!(find_spelling("NOTE", ["tip", "note"]), Some("note"));
        assert_eq!(find_spelling("req", ["Req", "Req"]), Some("Req"));
        assert_eq!(find_spelling("notes", ["note"]), None);
    }

    #[test]
    fn test_find_spelling_prefers_the_exact_name_then_the_lower_case_one() {
        // Given
        let names = ["req", "Req", "REQ"];

        // When / Then
        assert_eq!(find_spelling("Req", names), Some("Req"));
        assert_eq!(find_spelling("REQ", names), Some("REQ"));
        assert_eq!(find_spelling("rEq", names), Some("req"));
    }

    #[test]
    fn test_find_spelling_picks_none_of_several() {
        // Given / When / Then
        assert_eq!(find_spelling("req", ["Req", "REQ"]), None);
        assert_eq!(find_spelling("req", ["REQ", "Req"]), None);
    }
}
