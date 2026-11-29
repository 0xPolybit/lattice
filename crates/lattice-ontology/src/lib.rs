//! Lattice core: reads and checks an ontology design written in plain YAML.
//!
//! A file passes through four steps. [`yaml`] reads the text under the reader's policy
//! (ADR-011). [`schema::build`] turns the tree into a typed [`schema::Schema`] and checks
//! its shape. [`check::check`] applies the rules that need the whole schema. [`report`]
//! gathers the findings and prints them.

pub mod add;
pub mod canon;
pub mod check;
pub mod diagnostic;
pub mod diff;
pub mod export;
pub mod files;
pub mod init;
pub mod names;
pub mod report;
pub mod schema;
pub mod show;
pub mod yaml;

pub use diagnostic::{Diagnostic, Pos, Severity};
pub use report::{check_bytes, check_text, load_bytes, load_text, render, summary, Report};
