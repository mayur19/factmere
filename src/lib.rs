//! Factmere: a rules engine for recursive queries whose answers are kept
//! up to date as input facts are inserted and deleted.
//!
//! Module map (see docs/SPEC.md for the full design):
//!
//! * `syntax`    – lexer, parser and AST for the rule language
//! * `check`     – declarations, range restriction, stratification, slot compilation
//! * `db`        – tuples, relations, databases and change batches
//! * `reference` – the slow, from-scratch reference evaluator (the oracle)
//! * `engine`    – the incremental engine (mostly pending)
//! * `gen`       – seeded generators for graphs, programs and update streams
//! * `runner`    – fixture and consistency runners (pass/total)
//! * `bench`     – budgets and the bench harness
//! * `json`      – the small JSON reader/writer used by the runners
//! * `server`    – local HTTP server for the explorer

pub mod bench;
pub mod check;
pub mod db;
pub mod engine;
pub mod error;
pub mod gen;
pub mod json;
pub mod reference;
pub mod runner;
pub mod server;
pub mod syntax;

pub use error::{Error, Result};
