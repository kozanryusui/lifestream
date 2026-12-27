//! Loads field files and applies the registered field data transforms.
//!
//! Every field load goes through [`load_field`]: map jumps, world map exits,
//! startup fields and save loads. A transform changes the parsed field before
//! the VM, the models and the [`crate::Field`] resource see it, so all of them
//! read the same data. It also receives the game memory that the field loads
//! with, which for a save load is the loaded memory, so a transform can depend
//! on the save before its systems run. Vanilla play registers no transform.

use crate::companion;
use crate::model::FieldCast;
use crate::quirks;
use lifestream_app::vfs::VFS;

use anyhow::{anyhow, Result};
use bevy::prelude::Resource;
use lifestream_formats::FLD;
use lifestream_state::FF7Memory;
use std::sync::Arc;

/// Changes a parsed field; receives the field name from `maplist`, the game
/// memory that the field loads with and the file system, from which it can
/// read other fields.
pub type FieldDataTransform =
    Arc<dyn Fn(&str, &FF7Memory, &VFS, &mut FLD) -> Result<()> + Send + Sync>;

/// Holds the field data transforms in application order.
///
/// The owner of the transforms fills and clears the list; the default is
/// empty. A change applies from the next field load. A failing transform
/// fails the field load.
#[derive(Resource, Default, Clone)]
pub struct FieldDataTransforms(pub Vec<FieldDataTransform>);

/// Holds a parsed field with the cast of the memory that it loads with.
pub struct LoadedField {
    /// Field archive data after the transforms.
    pub fld: FLD,
    /// Characters that replace those of the field models.
    pub(crate) cast: FieldCast,
}

/// Loads the field file of `name`, applies the transforms in order and adds
/// the missing companions of a party with a selectable leader.
///
/// `memory` is the game memory that the field loads with.
pub fn load_field(
    vfs: &VFS,
    name: &str,
    memory: &FF7Memory,
    transforms: &FieldDataTransforms,
) -> Result<LoadedField> {
    let mut field = vfs.get_parsed::<FLD>(&format!("ff7/data/field/{name}"))?;
    quirks::chocobo_text::localize(name, vfs.vfs.language, &mut field);
    for transform in &transforms.0 {
        // The message carries the cause, because callers log errors without their chain.
        transform(name, memory, vfs, &mut field)
            .map_err(|error| anyhow!("field {name}: data transform: {error:#}"))?;
    }
    companion::add(&mut field, memory)
        .map_err(|error| anyhow!("field {name}: companions: {error:#}"))?;
    Ok(LoadedField {
        cast: FieldCast::new(&field, memory),
        fld: field,
    })
}
