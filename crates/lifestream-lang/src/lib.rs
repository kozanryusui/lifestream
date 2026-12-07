//! Parses and compiles the test2 script languages.
//!
//! The crate holds the language core that `test2`, the tools and the game
//! share: source spans and diagnostics, the line syntax, the block structure
//! printer, the names of saved memory, and the compiler and decompiler of the
//! field language. Catalog files, asset families and build reports stay in
//! `test2`.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`diagnostic`] | Diagnostics with codes and source spans |
//! | [`source`] | Source files and spans |
//! | [`syntax`] | Lexer, line structure, expressions and declarations |
//! | [`structure`] | Block structure of statements and its printer |
//! | [`print`] | Text writer with notes |
//! | [`memory`] | Names of saved memory |
//! | [`field`] | Field language: instructions, statements, compiler and decompiler |

pub mod diagnostic;
pub mod field;
pub mod memory;
pub mod print;
pub mod source;
pub mod structure;
pub mod syntax;
