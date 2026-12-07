//! Compiles and decompiles the test2 script and text languages.
//!
//! The crate implements the languages that `doc/LANGUAGES.md` specifies and
//! the decompilers and compilers of the asset families. The language core
//! (sources, diagnostics, syntax, structure, printing, saved memory names and
//! the field language) comes from `lifestream-lang` and is re-exported under
//! the same module names:
//!
//! | Module | Responsibility |
//! | --- | --- |
//! | [`source`] | Source files, spans, lines and columns |
//! | [`diagnostic`] | Diagnostic records and their rendering |
//! | [`syntax`] | Tokens, block structure, and call arguments of scripts; structure of text files |
//! | [`project`] | Catalog folders, file checks, and formatting |
//! | [`format`](mod@format) | Canonical layout of script and text files |
//! | [`memory`] | Saved memory names of the catalog and the owners |
//! | [`registry`] | Command signatures and argument binding |
//! | [`print`](mod@print) | Canonical source layout for the decompilers |
//! | [`structure`] | Control flow of entry bodies |
//! | [`lang`] | Decompiler and compiler of each language |
//! | [`asset`] | Decompiler and compiler of the asset families |
//! | [`output`] | Native files of a compilation |
//! | [`rebuild`] | Stock rebuild outcomes and reports |
//! | [`report`] | Build report of a compilation |
//! | [`references`] | Check of the reference documents against the command tables |
//! | [`inventory`] | Families and test2 status of the game data resources |
//! | [`symbols`] | Symbols files and their names in a decompiled catalog |

pub mod asset;
pub use lifestream_lang::{diagnostic, print, source, structure, syntax};
pub mod format;
pub mod inventory;
pub mod lang;
pub mod memory;
pub mod output;
pub mod project;
pub mod rebuild;
pub mod references;
pub mod registry;
pub mod report;
pub mod symbols;
