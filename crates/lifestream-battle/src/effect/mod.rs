//! Owns effect visual assets and their runtime execution boundaries.
//!
//! Indexed scripts declare assets loaded by runtime requests. Common scene atlases
//! load during battle acceptance. Presentation owners retain handles and select frames.

pub(super) mod asset;
pub mod behavior;
pub(crate) mod capture;
pub(crate) mod common;
pub(crate) mod control;
pub(crate) mod dispatch;
pub(crate) mod geometry;
pub(crate) mod lightning;
pub(crate) mod line;
pub(crate) mod lock;
pub(crate) mod marker;
pub(crate) mod mesh;
mod motion;
pub(crate) mod particle;
pub(crate) mod point;
pub(crate) mod polygon;
pub(crate) mod position;
pub mod recipe;
pub(crate) mod runtime;
pub mod schema;
pub(crate) mod screen;
pub(crate) mod screen_layer;
pub(crate) mod shard;
pub(crate) mod sprite;
mod timeline;
pub(crate) mod trail;

use lifestream_app::vfs::VFS;

use anyhow::Result;

/// Holds effect assets before battle acceptance transfers them to scene registration.
pub(crate) struct PreparedEffects {
    /// Preparation-owned impact and actor-flash assets awaiting scene registration.
    pub sprites: common::PreparedSprites,
    /// Preparation-owned casting appearance definitions and assets awaiting registration.
    pub appearance: common::appearance::PreparedAppearance,
    /// Preparation-owned defense meshes awaiting registration.
    pub defense: common::defense::PreparedDefense,
    /// Preparation-owned gun-fire meshes and ground glow awaiting registration.
    pub gunfire: common::gunfire::PreparedGunfire,
}

/// Prepares scene effect assets before battle ownership changes.
pub(crate) fn prepare(vfs: &VFS) -> Result<PreparedEffects> {
    Ok(PreparedEffects {
        sprites: common::prepare(vfs)?,
        appearance: common::appearance::prepare(vfs)?,
        defense: common::defense::prepare(vfs)?,
        gunfire: common::gunfire::prepare(vfs)?,
    })
}
