//! Text layout, spawning, streaming, and visual effects for game UI.
//!
//! This module owns bitmap text behavior for dialog windows and non-dialog
//! menu labels. Dialog text is laid out into stream actions and revealed by
//! update systems. Static and mutable menu text use transform roots with glyph
//! children so callers can retain identity while changing placement or content.

pub mod effects;
pub mod layout;
pub mod mutable;
pub mod spawn;
pub mod stream;
pub mod visual;

pub use layout::TextKerning;
pub use spawn::UiTextStyle;
pub(crate) use spawn::{spawn_ui_characters_with_material, spawn_ui_text};
