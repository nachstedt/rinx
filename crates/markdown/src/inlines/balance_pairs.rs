//! Finding the pairs among the delimiters of emphasis and struck text (markdown-it's
//! `balance_pairs`).

/// A character that marks emphasis or struck text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Marker {
    Asterisk,
    Underscore,
    Tilde,
}

/// How many markers there are.
const MARKERS: usize = 3;

/// One character of a run of `*` or `_`, or one or two of `~`.
#[derive(Debug, Clone)]
pub(super) struct Delimiter {
    pub(super) marker: Marker,
    /// Its byte in the text.
    pub(super) at: usize,
    /// How many characters it has.
    pub(super) width: usize,
    /// Whether a `~` of its run that belongs to no delimiter stands before it.
    pub(super) behind_one: bool,
    /// How many characters its run has. 0 for `~`, whose pairs the "rule of 3"
    /// does not limit.
    pub(super) run_length: usize,
    /// Whether emphasis may start with it. No longer once it has closed some.
    pub(super) opens: bool,
    /// Whether emphasis may end with it.
    pub(super) closes: bool,
    /// The index of the delimiter that closes what it opens.
    pub(super) closer: Option<usize>,
}

impl Delimiter {
    /// Whether the emphasis `self` could open may not be closed by `closer`,
    /// by the specification's "rule of 3": one of them could do both, and the
    /// lengths of their runs add up to a multiple of 3 without both being one.
    const fn is_odd_match(&self, closer: &Self) -> bool {
        (self.closes || closer.opens)
            && (self.run_length + closer.run_length).is_multiple_of(3)
            && !(self.run_length.is_multiple_of(3) && closer.run_length.is_multiple_of(3))
    }

    /// Whether `self` stands right behind `before`, which is the same marker.
    pub(super) fn follows(&self, before: &Self) -> bool {
        self.marker == before.marker && self.at == before.at + before.width
    }
}

/// Finds the closing delimiter of each of `delimiters` that opens emphasis.
///
/// The time it takes grows with their number: `jumps` lead over delimiters
/// already looked at, and what was searched in vain is not searched again.
pub(super) fn balance_pairs(delimiters: &mut [Delimiter]) {
    // Where the search for an opener ends, by what decides about a match: the
    // closer's marker, whether it could also open, and its length modulo 3.
    let mut searched = [[0; 6]; MARKERS];
    // How many delimiters before each one cannot be openers for what follows.
    let mut jumps: Vec<usize> = Vec::with_capacity(delimiters.len());
    // The first delimiter of the run the closer is in.
    let mut run_start = 0;
    // Whether the closer may belong to the run of the delimiter before it.
    let mut goes_on = false;

    for index in 0..delimiters.len() {
        jumps.push(0);
        let closer = delimiters[index].clone();
        if !goes_on || !closer.follows(&delimiters[index - 1]) {
            run_start = index;
        }
        goes_on = true;
        if !closer.closes {
            continue;
        }
        let kind = usize::from(closer.opens) * 3 + closer.run_length % 3;
        let limit = &mut searched[closer.marker as usize][kind];
        // The number of delimiters that may still have an opener among them;
        // the last of them is looked at next.
        let first = run_start - jumps[run_start];
        let mut left = first;
        let found = loop {
            if left <= *limit {
                break None;
            }
            let opener = &delimiters[left - 1];
            if opener.marker == closer.marker
                && opener.opens
                && opener.closer.is_none()
                && !opener.is_odd_match(&closer)
            {
                break Some(left - 1);
            }
            left -= jumps[left - 1] + 1;
        };
        let Some(opener) = found else {
            // As in markdown-it, which has -1 for "none" and for "found".
            if first > 0 {
                *limit = first;
            }
            continue;
        };
        // What cannot open anything before the opener can be skipped with it.
        // Taken over from markdown-it: it saves a few steps, but no text was found
        // that takes more than linear time without it.
        let before = match opener.checked_sub(1) {
            Some(before) if !delimiters[before].opens => jumps[before] + 1,
            _ => 0,
        };
        jumps[index] = index - opener + before;
        jumps[opener] = before;
        delimiters[index].opens = false;
        delimiters[opener].closer = Some(index);
        // The next delimiter is taken for the start of a run, which saves
        // steps where many pairs end at once.
        goes_on = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The delimiters of `runs`, each its text and whether it opens and
    /// closes, with something between them.
    fn delimiters(runs: &[(&str, bool, bool)]) -> Vec<Delimiter> {
        let mut found = Vec::new();
        for (index, &(run, opens, closes)) in runs.iter().enumerate() {
            for (offset, character) in run.char_indices() {
                found.push(Delimiter {
                    marker: match character {
                        '*' => Marker::Asterisk,
                        _ => Marker::Underscore,
                    },
                    at: index * 100 + offset,
                    width: 1,
                    behind_one: false,
                    run_length: run.len(),
                    opens,
                    closes,
                    closer: None,
                });
            }
        }
        found
    }

    /// The closer of each delimiter of `runs`.
    fn closers(runs: &[(&str, bool, bool)]) -> Vec<Option<usize>> {
        let mut delimiters = delimiters(runs);
        balance_pairs(&mut delimiters);
        delimiters.iter().map(|found| found.closer).collect()
    }

    #[test]
    fn test_balance_pairs_takes_the_nearest_opener() {
        // Given
        let runs = [
            ("*", true, false),
            ("**", true, false),
            ("***", false, true),
        ];

        // When / Then
        assert_eq!(
            closers(&runs),
            [Some(5), Some(4), Some(3), None, None, None]
        );
    }

    #[test]
    fn test_balance_pairs_leaves_what_a_pair_encloses() {
        // Given
        let runs = [
            ("*", true, false),
            ("_", true, false),
            ("*", false, true),
            ("_", false, true),
        ];

        // When / Then
        assert_eq!(closers(&runs), [Some(2), None, None, None]);
    }

    #[test]
    fn test_balance_pairs_applies_the_rule_of_three() {
        // Given — `*a**b*`
        let runs = [("*", true, false), ("**", true, true), ("*", false, true)];

        // When / Then
        assert_eq!(closers(&runs), [Some(3), None, None, None]);
    }

    #[test]
    fn test_is_odd_match_only_when_one_can_do_both() {
        // Given
        let odd = |opener, closer| {
            let found = delimiters(&[opener, closer]);
            found[0].is_odd_match(found.last().expect("a closer"))
        };

        // When / Then
        assert!(odd(("*", true, false), ("**", true, true)));
        assert!(odd(("*", true, true), ("**", false, true)));
        assert!(!odd(("*", true, false), ("**", false, true)));
        assert!(!odd(("***", true, true), ("***", true, true)));
        assert!(!odd(("*", true, true), ("*", true, true)));
    }

    #[test]
    fn test_follows_only_the_same_marker_right_before() {
        // Given
        let found = delimiters(&[("**_", true, true), ("_", true, true)]);

        // When / Then
        assert!(found[1].follows(&found[0]));
        assert!(!found[2].follows(&found[1]));
        assert!(!found[3].follows(&found[2]));
    }
}
