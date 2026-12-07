//! Converts effect assets before runtime playback.
//!
//! Sprite conversion retains group selection order and resolves geometry units.
//! Catalog owners supply texture dimensions and retain the returned meshes.

pub(crate) mod blend;

pub(crate) mod joints;

pub(crate) mod mesh;

pub mod script;

pub(crate) mod sprite;

pub mod table;
