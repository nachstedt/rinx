//! Which sections of a document are open at a node.
//!
//! A document lists its headings flat, so a section reaches from its heading
//! to whatever ends it. Everything asking what a section holds — the outline,
//! the numbering, the renderer, an editor — walks the nodes with
//! [`OpenSections`], so that all of them agree.

/// The sections open at the node a walk is at, each with what the walk keeps
/// for it.
///
/// A walk passes every top-level node: where one ends sections
/// ([`Node::sections_kept_open`](crate::Node::sections_kept_open)) it calls
/// [`Self::close_deeper_than`], and [`Self::open`] at a heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSections<T> {
    /// The level of each and what is kept for it, the outermost first.
    open: Vec<(u8, T)>,
}

impl<T> Default for OpenSections<T> {
    fn default() -> Self {
        Self { open: Vec::new() }
    }
}

impl<T> OpenSections<T> {
    /// Ends every section deeper than `level`, the innermost first, and hands
    /// each to `closed` with the section around it, if there is one.
    pub fn close_deeper_than(&mut self, level: u8, mut closed: impl FnMut(T, Option<&mut T>)) {
        while let Some((_, section)) = self.open.pop_if(|(open, _)| *open > level) {
            closed(section, self.innermost_mut());
        }
    }

    /// Starts a section of `level` inside those that are open.
    pub fn open(&mut self, level: u8, section: T) {
        self.open.push((level, section));
    }

    /// What is kept for the innermost open section.
    #[must_use]
    pub fn innermost(&self) -> Option<&T> {
        self.open.last().map(|(_, section)| section)
    }

    /// [`Self::innermost`], to change it.
    pub fn innermost_mut(&mut self) -> Option<&mut T> {
        self.open.last_mut().map(|(_, section)| section)
    }

    /// What is kept for each open section, the outermost first.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.open.iter().map(|(_, section)| section)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sections named and at the levels of `sections`, all open.
    fn opened(sections: &[(u8, &'static str)]) -> OpenSections<String> {
        let mut open = OpenSections::default();
        for (level, name) in sections {
            open.open(*level, (*name).to_string());
        }
        open
    }

    #[test]
    fn test_close_deeper_than_hands_each_section_to_the_one_around() {
        // Given a document that skips a level
        let mut open = opened(&[(1, "a"), (2, "b"), (4, "c")]);

        // When
        let mut closed = Vec::new();
        open.close_deeper_than(1, |section, around| {
            closed.push((section, around.map(|around| around.clone())));
        });

        // Then
        let pair = |section: &str, around: &str| (section.to_string(), Some(around.to_string()));
        assert_eq!(closed, [pair("c", "b"), pair("b", "a")]);
        assert_eq!(open, opened(&[(1, "a")]));
    }

    #[test]
    fn test_close_deeper_than_zero_leaves_none_open() {
        // Given
        let mut open = opened(&[(1, "a")]);

        // When
        let mut around_last = Some(String::new());
        open.close_deeper_than(0, |_, around| around_last = around.cloned());

        // Then
        assert_eq!(around_last, None);
        assert_eq!(open.innermost(), None);
    }

    #[test]
    fn test_innermost_is_the_last_opened() {
        // Given
        let mut open = opened(&[(1, "a"), (2, "b")]);

        // When
        if let Some(innermost) = open.innermost_mut() {
            innermost.push('!');
        }

        // Then
        assert_eq!(open.innermost().map(String::as_str), Some("b!"));
        assert_eq!(open.iter().collect::<Vec<_>>(), ["a", "b!"]);
    }
}
