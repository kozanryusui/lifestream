//! Applies catalog-aware mutations to persistent party memory.
//!
//! Field and menu callers use these operations to change equipment, materia,
//! inventory, roster, and recovery state. Each operation commits affected
//! derived vitals before returning to its caller.

pub mod derived;
pub mod equipment;
pub mod growth;
pub mod inventory;
pub mod materia;
pub mod menu_use;
pub mod party_selection;
pub mod recovery;
pub mod reward;
pub mod shop;
