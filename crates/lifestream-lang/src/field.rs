//! Compiles and decompiles the code of field entities in the `field 1` language.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`commands`] | Command forms of the native instructions |
//! | [`convert`] | Single instructions to lines and back |
//! | [`kawai`] | Model visual commands |
//! | [`layout`] | Entry slot tables |
//! | [`lower`] | Compiler of entity code |
//! | [`memory`] | Bank selectors and memory names |
//! | [`opcodes`] | Native instructions and their operand bytes |
//! | [`patch`] | Patches of entity code: parser and applier |
//! | [`raise`] | Decompiler of entity code |
//! | [`statement`] | Statements and conditions |

pub mod commands;
pub mod convert;
pub mod kawai;
pub mod layout;
pub mod lower;
pub mod memory;
pub mod opcodes;
pub mod patch;
pub mod raise;
pub mod statement;
