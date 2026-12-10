//! The rule language: lexer, parser and AST. See docs/SPEC.md §2.

pub mod ast;
pub mod lexer;
pub mod parser;

pub use ast::*;
pub use parser::parse;
