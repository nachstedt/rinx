//! What each finder of the inline scan found ahead of it, kept from one step
//! of the scan to the next.
//!
//! The scan resumes after every construct, and after every start-string it
//! read as text or refused, as if the text started there (see
//! [`super::text`]). Asking every finder afresh at each step would cost the
//! rest of the paragraph per step, so a paragraph full of unclosed `*` would
//! parse in quadratic time. What a finder found beyond the position the scan
//! resumed at still stands, since every position after that one has the same
//! text before it. Only a construct right at that position, which is now a
//! text start, may be new, and interpreted text after a role written there
//! may read differently (see [`Ahead::forget_if`]).

/// What one finder found, as start and end byte offsets and the construct.
type Find<T> = Option<(usize, usize, T)>;

/// One finder's earliest find at or after the position the scan last asked
/// about.
pub(super) struct Ahead<T> {
    asked: Option<usize>,
    /// What starts right at `asked` and only a scan resuming there sees.
    here: Find<T>,
    /// What the last search found, "nothing" included. Kept beside `here`,
    /// which says nothing about what is further ahead.
    found: Find<T>,
    /// How often the finder searched on, which is what costs the rest of the
    /// paragraph.
    #[cfg(test)]
    pub(super) searches: usize,
}

impl<T: Clone> Ahead<T> {
    pub(super) const fn new() -> Self {
        Self {
            asked: None,
            here: None,
            found: None,
            #[cfg(test)]
            searches: 0,
        }
    }

    /// Forgets the find still ahead when `outdated` says so of its start, so
    /// the next question searches again: for a finder that reads more of what
    /// precedes a construct than the character before it.
    pub(super) fn forget_if(&mut self, outdated: impl FnOnce(usize) -> bool) {
        if self
            .found
            .as_ref()
            .is_some_and(|(start, _, _)| outdated(*start))
        {
            self.asked = None;
        }
    }

    /// The earliest find at or after `from`, where the scan resumed: `at`
    /// reads one starting right at `from`, `search` looks from `from` on.
    ///
    /// `search` runs only when the scan has passed what was found before, or
    /// moved back; otherwise `at` alone decides whether something new comes
    /// first.
    pub(super) fn find(
        &mut self,
        from: usize,
        at: impl FnOnce() -> Find<T>,
        search: impl FnOnce() -> Find<T>,
    ) -> Find<T> {
        if self.asked != Some(from) {
            let still_ahead = self.asked.is_some_and(|asked| asked < from)
                && self
                    .found
                    .as_ref()
                    .is_none_or(|(start, _, _)| *start > from);
            if still_ahead {
                self.here = at();
            } else {
                self.here = None;
                self.found = search();
                #[cfg(test)]
                {
                    self.searches += 1;
                }
            }
            self.asked = Some(from);
        }
        self.here.clone().or_else(|| self.found.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_searches_on_the_first_question() {
        // Given
        let mut ahead = Ahead::new();

        // When
        let found = ahead.find(0, || panic!("not asked"), || Some((4, 6, 'x')));

        // Then
        assert_eq!(found, Some((4, 6, 'x')));
    }

    #[test]
    fn test_find_keeps_what_is_still_ahead() {
        // Given
        let mut ahead = Ahead::new();
        ahead.find(0, || None, || Some((4, 6, 'x')));

        // When
        let found = ahead.find(2, || None, || panic!("searched again"));

        // Then
        assert_eq!(found, Some((4, 6, 'x')));
    }

    #[test]
    fn test_find_keeps_having_found_nothing() {
        // Given
        let mut ahead = Ahead::<char>::new();
        ahead.find(0, || None, || None);

        // When
        let found = ahead.find(2, || None, || panic!("searched again"));

        // Then
        assert_eq!(found, None);
    }

    #[test]
    fn test_find_prefers_what_starts_right_where_the_scan_resumed() {
        // Given
        let mut ahead = Ahead::new();
        ahead.find(0, || None, || Some((4, 6, 'x')));

        // When
        let found = ahead.find(2, || Some((2, 3, 'y')), || panic!("searched again"));

        // Then
        assert_eq!(found, Some((2, 3, 'y')));
    }

    #[test]
    fn test_find_keeps_what_is_ahead_past_what_started_where_it_resumed() {
        // Given — something ahead, and nothing
        for ahead_of_it in [Some((6, 8, 'x')), None] {
            let mut ahead = Ahead::new();
            ahead.find(0, || None, || ahead_of_it);
            let here = ahead.find(2, || Some((2, 3, 'y')), || panic!("searched again"));

            // When
            let again = ahead.find(2, || panic!("read again"), || panic!("searched again"));
            let next = ahead.find(4, || None, || panic!("searched again"));

            // Then
            assert_eq!(here, Some((2, 3, 'y')));
            assert_eq!(again, here);
            assert_eq!(next, ahead_of_it);
            assert_eq!(ahead.searches, 1);
        }
    }

    #[test]
    fn test_find_searches_again_once_the_scan_passed_the_find() {
        // Given
        let mut ahead = Ahead::new();
        ahead.find(0, || None, || Some((4, 6, 'x')));

        // When — at the find's own start, and past it
        let at_start = ahead.find(4, || None, || Some((8, 9, 'y')));
        let past = ahead.find(9, || None, || Some((10, 11, 'z')));

        // Then
        assert_eq!(at_start, Some((8, 9, 'y')));
        assert_eq!(past, Some((10, 11, 'z')));
    }

    #[test]
    fn test_forget_if_searches_again_only_for_an_outdated_find() {
        // Given
        let mut ahead = Ahead::new();
        ahead.find(0, || None, || Some((4, 6, 'x')));

        // When
        ahead.forget_if(|start| start != 4);
        let kept = ahead.find(2, || None, || panic!("searched again"));
        ahead.forget_if(|start| start == 4);
        let found = ahead.find(3, || panic!("not asked"), || Some((4, 7, 'y')));

        // Then
        assert_eq!(kept, Some((4, 6, 'x')));
        assert_eq!(found, Some((4, 7, 'y')));
    }

    #[test]
    fn test_find_answers_the_same_question_once() {
        // Given
        let mut ahead = Ahead::new();
        ahead.find(3, || None, || Some((4, 6, 'x')));

        // When
        let found = ahead.find(3, || panic!("read again"), || panic!("searched again"));

        // Then
        assert_eq!(found, Some((4, 6, 'x')));
    }
}
