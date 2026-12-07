//! Prepares scene-owned sprite assets used by actor and result presentation.
//!
//! Preparation loads common atlases before battle acceptance. Registration retains
//! impact banks and actor-flash frames on the scene root. Playback borrows their
//! handles until scene teardown.

pub(crate) mod appearance;
pub(crate) mod assets;
pub(crate) mod defense;
pub(crate) mod gunfire;
pub(crate) mod impacts;

pub(crate) use assets::{prepare, register, FlashAssets, PreparedSprites};
