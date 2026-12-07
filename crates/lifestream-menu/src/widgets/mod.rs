//! Menu widgets shared by party-menu and shop screens live here.
//!
//! Widgets compose domain-aware presentation from authoritative memory and
//! catalog values while delegating meshes, fonts, numbers, and sprites to
//! [`lifestream_ui::LifestreamUi`]. Individual screens retain layout and content
//! content ownership.

mod arrow;
mod character_summary;
mod materia_labels;
mod scroll_list;

pub(crate) use arrow::{spawn_arrow, ArrowDirection};
pub(crate) use character_summary::character_summary;
pub(crate) use materia_labels::{element_label, independent_label, stat_label};
pub(crate) use scroll_list::{BottomRow, ListShape, RowScroll, ScrollList, ScrollRule, TopRow};
