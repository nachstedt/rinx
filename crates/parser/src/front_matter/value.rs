//! What a piece of YAML says.

use std::rc::Rc;

use rinx_markdown::ZeroBasedPosition;
use rinx_template::Moment;

/// A value, and where it starts in the YAML.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct YamlNode {
    pub(crate) value: YamlValue,
    /// Where it is written: its alias, for a value written elsewhere.
    pub(crate) start: ZeroBasedPosition,
}

/// A value of one of the types `yaml.safe_load` makes.
///
/// A list or mapping is shared by all of its aliases, so that a short text
/// makes a small tree, however much it stands for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum YamlValue {
    Null,
    Bool(bool),
    /// A whole number of any size, as Python writes it.
    Int(String),
    Float(f64),
    Text(Rc<str>),
    /// A date, with or without a time.
    Moment(Moment),
    List(Rc<YamlList>),
    /// `!!set`.
    Set(Rc<YamlList>),
    Mapping(Rc<YamlMapping>),
    /// An alias of the very list or mapping it stands in.
    Recursive,
}

/// How large a value is with every alias in it written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Extent {
    /// How many values there are, itself included.
    pub(crate) items: usize,
    /// How many bytes its scalars have.
    pub(crate) bytes: usize,
    /// How many lists and mappings are in one another.
    pub(crate) depth: usize,
}

impl Extent {
    /// The extent of what holds `parts`.
    fn around(parts: impl Iterator<Item = Self>) -> Self {
        let empty = Self {
            items: 1,
            bytes: 0,
            depth: 0,
        };
        let sum = parts.fold(empty, |sum, part| Self {
            items: sum.items.saturating_add(part.items),
            bytes: sum.bytes.saturating_add(part.bytes),
            depth: sum.depth.max(part.depth),
        });
        Self {
            depth: sum.depth + 1,
            ..sum
        }
    }
}

/// The values of a list or set.
#[derive(Debug, PartialEq)]
pub(crate) struct YamlList {
    items: Vec<YamlNode>,
    extent: Extent,
}

impl YamlList {
    pub(super) fn new(items: Vec<YamlNode>) -> Self {
        let extent = Extent::around(items.iter().map(|item| item.value.extent()));
        Self { items, extent }
    }

    pub(crate) fn items(&self) -> &[YamlNode] {
        &self.items
    }
}

/// The keys and values of a mapping, in the order Python's `dict` has them.
#[derive(Debug, PartialEq)]
pub(crate) struct YamlMapping {
    pairs: Vec<(YamlNode, YamlNode)>,
    extent: Extent,
}

impl YamlMapping {
    /// The mapping of `pairs`, whose keys differ.
    pub(super) fn new(pairs: Vec<(YamlNode, YamlNode)>) -> Self {
        let nodes = pairs.iter().flat_map(|(key, value)| [key, value]);
        let extent = Extent::around(nodes.map(|node| node.value.extent()));
        Self { pairs, extent }
    }

    pub(crate) fn pairs(&self) -> &[(YamlNode, YamlNode)] {
        &self.pairs
    }
}

impl YamlValue {
    /// How large the value is.
    pub(crate) fn extent(&self) -> Extent {
        let bytes = match self {
            Self::List(list) | Self::Set(list) => return list.extent,
            Self::Mapping(mapping) => return mapping.extent,
            Self::Text(text) => text.len(),
            Self::Int(digits) => digits.len(),
            // As much as the longest of the others takes.
            _ => 32,
        };
        Extent {
            items: 1,
            bytes,
            depth: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(value: YamlValue) -> YamlNode {
        YamlNode {
            value,
            start: ZeroBasedPosition { line: 0, column: 0 },
        }
    }

    fn text(text: &str) -> YamlNode {
        node(YamlValue::Text(text.into()))
    }

    #[test]
    fn test_extent_counts_what_every_alias_stands_for() {
        // Given — a list, written once and used twice
        let list = YamlValue::List(Rc::new(YamlList::new(vec![text("ab"), text("c")])));
        let pairs = vec![
            (text("x"), node(list.clone())),
            (text("y"), node(list.clone())),
        ];

        // When
        let mapping = YamlMapping::new(pairs);

        // Then
        let extent = |items, bytes, depth| Extent {
            items,
            bytes,
            depth,
        };
        assert_eq!(list.extent(), extent(3, 3, 1));
        assert_eq!(mapping.extent, extent(9, 8, 2));
        assert_eq!(mapping.pairs().len(), 2);
        assert_eq!(YamlValue::Null.extent().items, 1);
    }

    #[test]
    fn test_extent_does_not_overflow() {
        // Given
        let huge = Extent {
            items: usize::MAX,
            bytes: usize::MAX,
            depth: 3,
        };

        // When
        let around = Extent::around([huge, huge].into_iter());

        // Then
        assert_eq!((around.items, around.depth), (usize::MAX, 4));
    }

    #[test]
    fn test_items_are_those_given() {
        // Given / When
        let list = YamlList::new(vec![text("a")]);

        // Then
        assert_eq!(list.items(), [text("a")]);
    }
}
