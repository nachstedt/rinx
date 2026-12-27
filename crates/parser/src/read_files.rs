//! The files one parse has read, so that naming a file often reads it once.
//!
//! State a parse carries, like [`crate::document_roles`]. A document may name
//! one file in thousands of directives, or include itself, and reading it for
//! each takes time that grows with the square of the document's size.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::context::LoadedFile;

/// What the loader is asked for: a path as written, and the file it is
/// written in.
type Request = (String, Option<String>);

/// The files read so far. Each text is kept once, however many paths and files
/// name it.
#[derive(Default)]
pub(crate) struct ReadFiles {
    by_request: RefCell<BTreeMap<Request, Rc<LoadedFile>>>,
    by_id: RefCell<BTreeMap<String, Rc<LoadedFile>>>,
}

impl ReadFiles {
    /// The file `path` names in the file `relative_to`, which `read` reads if
    /// this is the first time it is asked for. What cannot be read is asked for
    /// again each time, since the loader notes every failure.
    pub(crate) fn get_or_read(
        &self,
        path: &str,
        relative_to: Option<&str>,
        read: impl FnOnce() -> Result<LoadedFile, String>,
    ) -> Result<Rc<LoadedFile>, String> {
        let request = (path.to_string(), relative_to.map(str::to_string));
        if let Some(file) = self.by_request.borrow().get(&request) {
            return Ok(Rc::clone(file));
        }
        let file = read()?;
        let mut by_id = self.by_id.borrow_mut();
        let file = by_id
            .entry(file.id.clone())
            .or_insert_with(|| Rc::new(file));
        self.by_request
            .borrow_mut()
            .insert(request, Rc::clone(file));
        Ok(Rc::clone(file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What reading a file named `id` gives.
    fn file(id: &str) -> LoadedFile {
        LoadedFile {
            id: id.to_string(),
            text: String::new(),
        }
    }

    #[test]
    fn test_get_or_read_reads_a_path_once_for_each_file_it_is_written_in() {
        // Given
        let files = ReadFiles::default();
        let id = |relative_to, id| {
            let read = files.get_or_read("a.txt", relative_to, || Ok(file(id)));
            read.expect("read").id.clone()
        };

        // When / Then — the second reading is not made
        assert_eq!(id(None, "first"), "first");
        assert_eq!(id(None, "second"), "first");
        assert_eq!(id(Some("sub/b.rst"), "third"), "third");
    }

    #[test]
    fn test_get_or_read_keeps_one_text_for_all_names_of_a_file() {
        // Given
        let files = ReadFiles::default();
        let request = |path, relative_to| {
            let read = files.get_or_read(path, relative_to, || Ok(file("a.txt")));
            read.expect("read")
        };

        // When
        let first = request("a.txt", None);
        let others = [
            request("sub/../a.txt", None),
            request("../a.txt", Some("sub/b.rst")),
        ];

        // Then
        assert!(others.iter().all(|other| Rc::ptr_eq(&first, other)));
    }

    #[test]
    fn test_get_or_read_tries_again_what_could_not_be_read() {
        // Given
        let files = ReadFiles::default();
        let failed = files.get_or_read("a.txt", None, || Err("no such file".to_string()));

        // When
        let read = files.get_or_read("a.txt", None, || Ok(file("a.txt")));

        // Then
        assert_eq!(failed.err().as_deref(), Some("no such file"));
        assert_eq!(read.expect("read").id, "a.txt");
    }
}
