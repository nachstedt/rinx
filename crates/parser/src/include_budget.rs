//! How much text one document may include repeatedly.
//!
//! Bounding how deep includes nest does not bound how many there are: a file
//! including ten parts of itself, or a chain of files each including the next
//! ten times, multiplies with every level and would keep a parse busy for
//! years while its result filled the memory. Only a file's second and later
//! includes count, so a document may include any file once, however large.

/// The text a document's repeated includes may add up to, in bytes. All of
/// `CPython`'s documentation is less than this.
const MAX_TOTAL: usize = 16 * 1024 * 1024;

/// The least one include counts for, in bytes: finding and reading a file
/// takes time however little it holds.
const MIN_COST: usize = 1024;

/// What a document's repeated includes have added so far.
#[derive(Debug, Default)]
pub(crate) struct IncludeBudget {
    spent: usize,
}

impl IncludeBudget {
    /// Counts a repeated include of `length` bytes, or returns `false` when that is
    /// more than is left.
    pub(crate) fn spend(&mut self, length: usize) -> bool {
        let total = self.spent.saturating_add(length.max(MIN_COST));
        if total > MAX_TOTAL {
            return false;
        }
        self.spent = total;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spend_refuses_text_past_the_total() {
        // Given
        let mut budget = IncludeBudget::default();

        // When / Then — what does not fit is not counted, so less still may
        assert!(budget.spend(MAX_TOTAL - MIN_COST));
        assert!(!budget.spend(MIN_COST + 1));
        assert!(budget.spend(MIN_COST));
        assert!(!budget.spend(0));
    }

    #[test]
    fn test_spend_bounds_the_number_of_empty_includes() {
        // Given
        let mut budget = IncludeBudget::default();

        // When
        let accepted = std::iter::repeat_with(|| budget.spend(0))
            .take_while(|accepted| *accepted)
            .count();

        // Then
        assert_eq!(accepted, MAX_TOTAL / MIN_COST);
    }

    #[test]
    fn test_spend_survives_an_absurd_length() {
        // Given
        let mut budget = IncludeBudget::default();
        assert!(budget.spend(1));

        // When / Then
        assert!(!budget.spend(usize::MAX));
    }
}
