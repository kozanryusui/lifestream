//! Owns common impact sprite resources and their presentation timelines.
//!
//! Formation preparation loads the common atlas and grouped sprite meshes.
//! Scene construction retains their handles until teardown. Result and actor
//! presentation requests select timetables independently of combat resolution.

pub(crate) mod delayed;
mod request;
pub(crate) mod timeline;

pub(crate) use request::spawn;
pub(crate) use timeline::{retire, start};
