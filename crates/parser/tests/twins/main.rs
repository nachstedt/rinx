//! The twin test: each directive written in reStructuredText and in Markdown
//! gives the same document.
//!
//! It is driven by the tables of directives, not by a list of its own, so a new
//! directive takes part without being added here. [`generated`] writes every
//! name of every directive with arguments, options and content made from its
//! spec, right and wrong ones. [`samples`] reads the twins written by hand,
//! which show what a spec does not say: what stands in the content. Each
//! directive needs one of those too.

mod compare;
mod generated;
mod samples;
mod support;
