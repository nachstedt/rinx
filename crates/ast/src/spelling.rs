//! Finding the name an author meant in another letter case.
//!
//! docutils and Sphinx lower a directive's, a role's and an option's name
//! before they look it up, so `.. Note::` is `.. note::`. A schema may declare
//! names holding capitals, which that would never find, so a name written
//! exactly as it is declared always means itself.
//!
//! A vocabulary asked about often is kept as [`NamesByLetters`], which hands
//! [`find_spelling`] only the few names that can match.

use std::collections::{BTreeMap, BTreeSet};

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
        } else if lowers_to(name, &lowered) {
            several |= in_another_case.is_some_and(|found| found != name);
            in_another_case = Some(name);
        }
    }
    in_lower_case.or(in_another_case.filter(|_| !several))
}

/// Whether `lowered` is `name` in lower case, asked without building that where
/// `name` is ASCII, as nearly every name is.
fn lowers_to(name: &str, lowered: &str) -> bool {
    if name.is_ascii() {
        name.eq_ignore_ascii_case(lowered)
    } else {
        name.to_lowercase() == lowered
    }
}

/// A vocabulary's names, each found by its letters alone, however many there
/// are: built once by whoever owns the names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamesByLetters(BTreeMap<String, BTreeSet<String>>);

impl NamesByLetters {
    /// The names whose letters are those of `written`, in name order.
    ///
    /// They include every name differing from `written` in letter case alone,
    /// so [`find_spelling`] answers the same from these as from all names.
    pub fn alike(&self, written: &str) -> impl Iterator<Item = &str> {
        self.0
            .get(&letters_of(written))
            .into_iter()
            .flatten()
            .map(String::as_str)
    }
}

impl FromIterator<String> for NamesByLetters {
    fn from_iter<I: IntoIterator<Item = String>>(names: I) -> Self {
        let mut by_letters: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for name in names {
            by_letters
                .entry(letters_of(&name))
                .or_default()
                .insert(name);
        }
        Self(by_letters)
    }
}

/// What of `name` two spellings of one name share: its letters and digits in
/// lower case, and the `:` after a domain.
///
/// Lowered as a whole, as [`find_spelling`] does it, since the lower case of a
/// letter can depend on its place in the word (`Σ`).
fn letters_of(name: &str) -> String {
    let mut letters = name.to_lowercase();
    letters.retain(|c| c.is_alphanumeric() || c == ':');
    letters.truncate(letters.trim_end_matches(':').len());
    letters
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

    #[test]
    fn test_lowers_to_answers_as_lowering_the_name_does() {
        // Given ASCII names and others, one lowering to an ASCII one (the
        // Kelvin sign)
        let names = ["Note", "note", "notes", "É", "é", "\u{212a}", "K", ""];

        // When / Then
        for name in names {
            for other in names {
                let lowered = other.to_lowercase();
                assert_eq!(
                    lowers_to(name, &lowered),
                    name.to_lowercase() == lowered,
                    "{name} {lowered}"
                );
            }
        }
    }

    #[test]
    fn test_letters_of_keeps_letters_digits_and_the_domains_colon() {
        // Given / When / Then
        assert_eq!(letters_of("Py: Func-tion_2."), "py:function2");
        assert_eq!(letters_of("note::"), "note");
        assert_eq!(letters_of("-"), "");
    }

    #[test]
    fn test_alike_finds_the_names_sharing_the_letters_once_and_in_order() {
        // Given
        let names: NamesByLetters = ["how-to", "note", "HowTo", "how-to"]
            .map(str::to_string)
            .into_iter()
            .collect();

        // When / Then
        assert_eq!(
            names.alike("how to").collect::<Vec<_>>(),
            ["HowTo", "how-to"]
        );
        assert_eq!(names.alike("NOTE").collect::<Vec<_>>(), ["note"]);
        assert_eq!(names.alike("notes").count(), 0);
        assert_eq!(NamesByLetters::default().alike("note").count(), 0);
    }

    #[test]
    fn test_alike_holds_every_name_differing_in_letter_case_alone() {
        // Given a letter whose lower case depends on its place, and one whose
        // lower case is two characters
        for (name, written) in [("οδος", "ΟΔΟΣ"), ("ΟΔΟΣ", "οδος"), ("i̇d", "İd")]
        {
            let names: NamesByLetters = [name.to_string()].into_iter().collect();

            // When / Then
            assert_eq!(find_spelling(written, [name]), Some(name));
            assert_eq!(find_spelling(written, names.alike(written)), Some(name));
        }
    }
}
