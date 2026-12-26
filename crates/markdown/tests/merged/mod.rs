//! The attributes of one element as markdown-it has them.

use std::collections::BTreeMap;

use rinx_markdown::{Attribute, AttributeName};

/// What `found` sets: all classes together, and the last of anything else.
pub fn merged(found: &[Attribute]) -> BTreeMap<String, String> {
    let mut merged = BTreeMap::<String, String>::new();
    for attribute in found {
        let value = attribute.value.clone();
        match &attribute.name {
            AttributeName::Id => merged.insert("id".to_string(), value),
            AttributeName::Class => {
                let before = merged.get("class").map(|before| format!("{before} "));
                merged.insert("class".to_string(), before.unwrap_or_default() + &value)
            }
            AttributeName::Key(key) => merged.insert(key.clone(), value),
        };
    }
    merged
}
