//! The YAML of a Markdown document's front matter, read as MyST-Parser's
//! `yaml.safe_load` reads it, and its values as the text they are kept as.
//!
//! `saphyr-parser` splits the text into events, by the rules of YAML 1.2.
//! [`compose`] builds a tree of them, [`scalar`] gives a scalar the type YAML
//! 1.1 gives it, which `PyYAML` goes by, and [`python_text`] writes a value as
//! MyST-Parser does. `docs/decisions/054-myst-markdown.md` says why.

mod compose;
mod python_text;
mod scalar;
mod timestamp;
mod value;

pub(crate) use compose::{YamlError, read_yaml};
pub(crate) use python_text::{Measured, NoText, scalar_text};
pub(crate) use scalar::excerpt;
pub(crate) use value::{YamlList, YamlMapping, YamlNode, YamlValue};
