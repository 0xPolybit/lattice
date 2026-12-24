//! Lattice core: reads and checks an ontology design written in plain YAML.
//!
//! A file passes through four steps. [`yaml`] reads the text under the reader's policy
//! (ADR-011). [`schema::build`] turns the tree into a typed [`schema::Schema`] and checks
//! its shape. [`check::check`] applies the rules that need the whole schema. [`report`]
//! gathers the findings and prints them. [`project::Project`] holds one design and runs the same
//! operations as the command line, for libraries and for the language bindings. [`cli::run`] is the
//! command line itself, which the `lattice` binary and the bindings call.

pub mod add;
pub mod canon;
pub mod change;
pub mod check;
pub mod cli;
pub mod diagnostic;
pub mod diff;
mod draft;
pub mod edit;
mod explore;
pub mod export;
pub mod files;
pub mod find;
mod ingest;
pub mod init;
pub mod mcp;
mod model;
pub mod names;
pub mod pkg;
pub mod project;
mod proposals;
pub mod query;
pub mod records;
pub mod report;
mod review;
pub mod schema;
pub mod show;
#[cfg(feature = "sparql")]
pub mod sparql;
pub mod yaml;

pub use diagnostic::{Diagnostic, Pos, Severity};
pub use project::{OpenError, Project, ProjectError};
pub use report::{check_bytes, check_text, load_bytes, load_text, render, summary, Report};
