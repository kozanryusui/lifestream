//! Kernel archive parsers for KERNEL.BIN and KERNEL2.BIN.
//!
//! The kernel archives contain the core gameplay data tables for FF7:
//!
//! - **KERNEL.BIN** ([`Kernel1`]) — gzip-compressed sections holding binary
//!   data for commands, attacks, characters, items, weapons, armor,
//!   accessories, and materia. Each section is independently compressed with
//!   a 6-byte header (compressed length, uncompressed length, section type).
//!
//! - **KERNEL2.BIN** ([`Kernel2`]) — an LZSS-compressed archive of 18 text
//!   tables containing names and descriptions for all game entities. Text
//!   uses the FF7 character encoding decoded by [`common::text`](crate::common::text).
pub mod kernel1;
mod kernel2;

pub use kernel1::{Accessory, Armor, Item, Kernel1, Materia, Weapon};
pub use kernel2::{Kernel2, TextArchive, KERNEL2_SECTION_COUNT};
