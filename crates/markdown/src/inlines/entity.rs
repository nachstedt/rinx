//! Entities such as `&amp;`.

use super::state::{State, TokenKind};
use crate::unescape::text_entity;

/// Reads the entity at `state.at`, or `&` as text when there is none.
pub(super) fn read(state: &mut State) {
    match text_entity(state.rest()) {
        Some((length, characters)) => {
            state.push(length, TokenKind::Entity(characters));
        }
        None => state.push_text(1),
    }
}

#[cfg(test)]
mod tests {
    use crate::inlines::test_support::read as outline;

    #[test]
    fn test_read_replaces_known_entities() {
        // Given / When / Then
        assert_eq!(outline("&copy;&#65;&x;&"), "{&©}{&A}&x;&");
        assert_eq!(outline("&#42;a*"), "{&*}a*");
    }
}
