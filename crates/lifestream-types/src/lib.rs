//! Engine-level value types that script VMs emit and engine crates consume.
//!
//! The crate has no Bevy and no VM dependency. VMs decode their operands into
//! these types; render, menu, battle and world crates read them without
//! depending on a VM crate.
//!
//! # Modules
//!
//! | Module | Types |
//! |---|---|
//! | [`frames`] | [`FrameDuration`], [`FRAME`] |
//! | [`sound`] | [`SoundChannel`], [`SoundPan`], [`SoundTempo`] |
//! | [`fade`] | [`TimedFadeKind`], [`FadeProfile`] |
//! | [`window`] | [`WindowId`], [`WindowMode`] |
//! | [`menu`] | [`MenuType`] and its parameter types |
//! | [`movie`] | [`MovieId`], [`movie_entry`], [`movie_path`] |

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

pub mod fade;
pub mod frames;
pub mod menu;
pub mod movie;
pub mod sound;
pub mod window;

pub use fade::{FadeProfile, TimedFadeKind};
pub use frames::{FrameDuration, FRAME};
pub use menu::{
    MateriaType, MenuType, NameEntryTarget, PartySelectMode, PartySelectPartySize,
    SplitThreeGroupsPartySize,
};
pub use movie::{movie_entry, movie_path, MovieEntry, MovieId, MoviePlayback};
pub use sound::{SoundChannel, SoundPan, SoundTempo};
pub use window::{WindowId, WindowMode};
