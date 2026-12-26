//! The Python-domain (and, for `func`/`data`, dual-domain) inline roles, whose
//! text [`super::target`] reads.

pub(crate) mod attr;
pub(crate) mod class;
pub(crate) mod data;
pub(crate) mod exc;
pub(crate) mod func;
pub(crate) mod meth;
pub(crate) mod mod_;

#[cfg(test)]
mod pipeline_tests;
