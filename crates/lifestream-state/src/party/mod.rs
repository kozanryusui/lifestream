//! Menu and field party membership live here.
//!
//! Menu order, field order, and reserve selection have distinct mutation rules.
//! Membership reconciliation preserves destination slots and does not choose
//! the field's controlled entity.

pub(crate) mod field;
pub(crate) mod leader;
pub(crate) mod selection;
pub(crate) mod slots;
