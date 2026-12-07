//! Character records and checked character mutations live here.
//!
//! Operations update memory-owned records, equipment, Limits, names, and
//! recovery state. Hosts supply catalog-derived vitals and retain temporary
//! demonstration snapshots outside persistent memory.

pub(crate) mod cloud_loadout;
pub(crate) mod equipment;
pub(crate) mod equipment_types;
pub(crate) mod item_effect;
pub(crate) mod limit;
pub(crate) mod name_entry;
pub(crate) mod progress;
pub(crate) mod record;
pub(crate) mod recovery;

pub(crate) use record::{ensure_active_party_available, record_index, RecordSlot};
