//! Moves the player-controlled field model within the loaded field.
//!
//! Development tools use [`FieldPlayerPlacement`] to place the player without
//! a field reload. The placement writes the model body at once; movement,
//! triggers and scripts read the new position on the next fixed tick.
//!
//! # Coordinate space
//!
//! Positions are field units in Bevy field space (X and Y on the walkmesh
//! plane, Z up). Z is projected from X and Y on the requested triangle.

use crate::{
    body::FieldBody,
    entity::FieldEntity,
    map::walkmesh::{FieldWalkmesh, WalkmeshID},
    model::FieldModel,
    movement::rotation::FieldRotationQuatExt,
};
use lifestream_app::scene::FieldSpawn;

use anyhow::{bail, Context as ContextExt, Result};
use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_vm_field::FieldRotation;

/// Borrows the walkmesh and the model bodies to place the player.
///
/// The field must be loaded; the caller checks that the field owns the scene.
#[derive(SystemParam)]
pub struct FieldPlayerPlacement<'w, 's> {
    walkmesh: Option<Res<'w, FieldWalkmesh>>,
    models: Query<'w, 's, (&'static FieldEntity, &'static mut FieldBody), With<FieldModel>>,
}

impl FieldPlayerPlacement<'_, '_> {
    /// Places the player-controlled model at `spawn` and turns it to the
    /// spawn direction, without drawing the way there.
    ///
    /// Returns an error and changes nothing when the field has no walkmesh,
    /// the triangle does not exist or is vertical, or the field has no single
    /// player-controlled model.
    pub fn place(&mut self, spawn: &FieldSpawn) -> Result<()> {
        let walkmesh = self.walkmesh.as_ref().context("no field walkmesh")?;
        let walkmesh_id = WalkmeshID::from_raw_u16(spawn.walkmesh);
        let triangle = walkmesh
            .triangle(&walkmesh_id)
            .with_context(|| format!("field lacks triangle {}", spawn.walkmesh))?;
        let x = f32::from(spawn.x);
        let y = f32::from(spawn.y);
        let z = triangle
            .project_z_from_xy(x, y)
            .with_context(|| format!("triangle {} cannot project X/Y to Z", spawn.walkmesh))?;
        let mut players = self
            .models
            .iter_mut()
            .filter(|(entity, _)| entity.player_controlled);
        let Some((_, mut body)) = players.next() else {
            bail!("no controlled field model");
        };
        if players.next().is_some() {
            bail!("multiple controlled field models");
        }
        body.place(Vec3::new(x, y, z));
        body.walkmesh = Some(walkmesh_id);
        body.face(FieldRotation::from_raw(spawn.direction).to_quat());
        Ok(())
    }
}
