//! The question a diagnostic about a misspelt name ends with.

/// `did you mean 'PyObject_Malloc'?` for the `spellings` a name may have been
/// meant for, after `separator`, or nothing when there is none.
#[must_use]
pub fn did_you_mean(spellings: &[String], separator: &str) -> String {
    if spellings.is_empty() {
        return String::new();
    }
    let quoted: Vec<String> = spellings
        .iter()
        .map(|spelling| format!("'{spelling}'"))
        .collect();
    format!("{separator}did you mean {}?", quoted.join(" or "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_did_you_mean_names_every_spelling() {
        // Given
        let spellings = ["note".to_string(), "code".to_string()];

        // When / Then
        assert_eq!(
            did_you_mean(&spellings, "; "),
            "; did you mean 'note' or 'code'?"
        );
    }

    #[test]
    fn test_did_you_mean_says_nothing_without_a_spelling() {
        // Given / When / Then
        assert_eq!(did_you_mean(&[], "; "), "");
    }
}
