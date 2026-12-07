//! Saved configuration values and player choices live here.
//!
//! The binary configuration includes party masks and reserved data. Mutable
//! player settings exclude those fields; typed choices preserve unrelated bits.

pub(crate) mod options;
pub(crate) mod storage;
