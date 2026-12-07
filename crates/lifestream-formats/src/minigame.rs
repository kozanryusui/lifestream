//! Parses the course data of the minigame modules.
//!
//! Each minigame stores its course tables in its own archive under
//! `ff7/data/minigame`; the virtual file system mounts each archive below its
//! own name, such as `ff7/data/minigame/high-us`. The models, skeletons, animations and textures in those
//! archives use the field model formats ([`crate::HRC`], [`crate::RSD`],
//! [`crate::P`], [`crate::A`] and [`crate::TEX`]).

pub mod bike;
pub mod chocobo;
pub mod coaster;
pub mod condor;
