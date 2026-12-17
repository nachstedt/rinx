//! Saying where a definition stands, for a warning written at another one.
//!
//! The parser reports an explicit target defined twice, the analyzer a
//! glossary term, equation label, domain object or entity id defined twice
//! (`docs/decisions/039-duplicate-definitions.md`); both point the author at
//! the first definition the same way.

use crate::span::Span;

/// Where `first` stands, as told to a reader of the file `here` is in: its
/// line, and its file when that is another one — the phrase a warning about
/// a name defined twice ends its "is already defined" with. Empty when
/// `first` has no place. `source_files` names the `.. include::`d files a
/// span may point into, by its file id.
#[must_use]
pub fn where_defined(first: Option<Span>, here: Option<Span>, source_files: &[String]) -> String {
    let Some(first) = first else {
        return String::new();
    };
    let line = first.start.line;
    if first.file == here.and_then(|span| span.file) {
        return format!(" on line {line}");
    }
    match first.file {
        Some(file) => match source_files.get(file.index()) {
            Some(path) => format!(" on line {line} of '{path}'"),
            None => format!(" on line {line} of an included file"),
        },
        None => format!(" on line {line} of the document"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::{FileId, Position};

    fn line(number: u32) -> Span {
        Span::new(Position::new(number, 1), Position::new(number, 9))
    }

    #[test]
    fn test_where_defined_names_the_line_in_the_same_file() {
        // When / Then
        assert_eq!(
            where_defined(Some(line(3)), Some(line(9)), &[]),
            " on line 3"
        );
        assert_eq!(where_defined(None, Some(line(9)), &[]), "");
    }

    #[test]
    fn test_where_defined_names_another_file() {
        // Given
        let files = ["shared.rst".to_string()];
        let included = line(2).with_file(Some(FileId::new(0)));
        let unknown = line(2).with_file(Some(FileId::new(5)));

        // When / Then
        assert_eq!(
            where_defined(Some(included), Some(line(9)), &files),
            " on line 2 of 'shared.rst'"
        );
        assert_eq!(
            where_defined(Some(unknown), Some(line(9)), &files),
            " on line 2 of an included file"
        );
        assert_eq!(
            where_defined(Some(line(4)), Some(included), &files),
            " on line 4 of the document"
        );
    }
}
