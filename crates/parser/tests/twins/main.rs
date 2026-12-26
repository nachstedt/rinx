//! The twin test: each directive and each role written in reStructuredText and in Markdown
//! gives the same document.
//!
//! Each Markdown text is also read with its fences written with colons, and with
//! the names of its directives without braces.
//!
//! It is driven by the tables of directives and roles, not by a list of its
//! own, so a new one takes part without being added here. [`generated`] writes
//! every name of every directive with arguments, options and content made from
//! its spec, right and wrong ones, and [`generated_roles`] every name of every
//! role with texts of each kind a role reads. [`samples`] reads the twins
//! written by hand, which show what a spec does not say, such as what stands in
//! the content. Each directive and each role needs one of those too.

mod bare;
mod colons;
mod compare;
mod generated;
mod generated_roles;
mod samples;
mod support;
