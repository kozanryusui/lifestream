//! Resolves world resource catalogs without loading the game executable.
//!
//! Model choices and terrain families select independent tables. Preparation owns
//! resource validation; this module retains native IDs, texture origins, and scales.

pub mod models;
pub mod selection;
pub mod textures;
