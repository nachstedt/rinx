//! How much content one document may add by repeating what is written once.
//!
//! Bounding how deep includes or substitutions nest does not bound how many
//! there are: a file including ten parts of itself, or a chain of definitions
//! each using the next one twice, multiplies with every level and would keep a
//! parse busy for years while its result filled the memory. So does a Markdown
//! document of many references to one long address, or of table rows leaving out
//! many cells. Includes, substitutions, addresses and cells each have a budget
//! of their own; what a use costs is decided by the code that spends it.

/// What a document's repeated includes, or its substitutions, may add up to,
/// in bytes. All of `CPython`'s documentation is less than this.
const MAX_TOTAL: usize = 16 * 1024 * 1024;

/// What one way of repeating content has added to a document so far.
#[derive(Debug, Default)]
pub(crate) struct ExpansionBudget {
    spent: usize,
}

impl ExpansionBudget {
    /// Counts `bytes` more, or returns `false` when that is more than is left.
    pub(crate) fn spend(&mut self, bytes: usize) -> bool {
        let total = self.spent.saturating_add(bytes);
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
    fn test_spend_refuses_what_exceeds_the_total() {
        // Given
        let mut budget = ExpansionBudget::default();

        // When / Then — what does not fit is not counted, so less still may
        assert!(budget.spend(MAX_TOTAL - 10));
        assert!(!budget.spend(11));
        assert!(budget.spend(10));
        assert!(!budget.spend(1));
    }

    #[test]
    fn test_spend_survives_an_absurd_length() {
        // Given
        let mut budget = ExpansionBudget::default();
        assert!(budget.spend(1));

        // When / Then
        assert!(!budget.spend(usize::MAX));
    }
}
