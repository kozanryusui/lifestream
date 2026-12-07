//! Item and materia inventory operations live here.
//!
//! Checked locations and transactions guard memory-owned tables. Storage
//! mutation stays internal; callers use the operations on [`crate::FF7Memory`].

pub(crate) mod extended;
pub(crate) mod item;
pub(crate) mod item_menu;
pub(crate) mod item_storage;
pub(crate) mod materia;
