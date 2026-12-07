//! Draws models, orders render layers and captures rendered output.
//!
//! Gameplay plugins supply assets, entities and presentation requests. Scene
//! owners register lifecycle and VM completion adapters in their own schedules.

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

pub mod camera_passes;
pub mod capture;
pub mod graphics;
pub mod layer;
pub mod model;
