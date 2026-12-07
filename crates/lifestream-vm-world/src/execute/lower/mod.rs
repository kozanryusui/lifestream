//! Converts native operands into typed world commands.
//!
//! Each command family has an exhaustive conversion. Width checks and enum
//! decoding happen before the host receives a request.

pub(super) mod entity;
pub(super) mod environment;
pub(super) mod presentation;
pub(super) mod transition;
