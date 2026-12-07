//! Field save capture reads the controlled model during gameplay entry or pause.
//!
//! The save service consumes placement in field units; persistence stays in memory.

use super::{
    body::FieldBody, entity::FieldEntity, model::FieldModel,
    movement::rotation::FieldRotationQuatExt, vm::FieldVmResource,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_state::autosave::SaveTargetSpawn;
use lifestream_vm_field::FieldRotation;

/// Borrows authoritative field placement for save writing.
#[derive(SystemParam)]
pub struct FieldSaveCapture<'w, 's> {
    /// Active destination identity owned by field initialization.
    vm: Option<Res<'w, FieldVmResource>>,
    /// Model bodies carry positions in field units, facing and controlled-entity identity.
    models: Query<'w, 's, (&'static FieldEntity, &'static FieldBody), With<FieldModel>>,
}

impl FieldSaveCapture<'_, '_> {
    /// Captures the active map and checked native placement without changing the scene.
    pub fn capture(&self) -> Result<(u16, SaveTargetSpawn)> {
        let mut players = self
            .models
            .iter()
            .filter(|(entity, _)| entity.player_controlled);
        let (_, body) = players.next().context("no controlled field model")?;
        ensure!(players.next().is_none(), "multiple controlled field models");
        ensure!(body.facing.is_finite(), "invalid player rotation");
        let triangle = body.walkmesh.as_ref().context("player has no walkmesh")?;
        // Flooring field-unit coordinates matches the signed fixed-point shift used on save.
        let x = body.position.x.floor();
        let y = body.position.y.floor();
        ensure!(
            [x, y].iter().all(|value| value.is_finite()
                && *value >= f32::from(i16::MIN)
                && *value <= f32::from(i16::MAX)),
            "player position is outside native save coordinates"
        );
        let vm = self.vm.as_ref().context("no active field VM")?;
        Ok((
            vm.vm.current_field_id(),
            SaveTargetSpawn {
                x: x as i16,
                y: y as i16,
                walkmesh: triangle.raw_u16(),
                direction: FieldRotation::from_quat(&body.facing).raw(),
            },
        ))
    }
}
