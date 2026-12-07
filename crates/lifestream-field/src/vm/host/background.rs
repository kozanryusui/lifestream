//! Applies the background commands of field scripts.
//!
//! Visibility changes become [`FieldBackgroundVisibilityChanged`], which
//! background triggers also write. The movie state goes to [`FieldSimulation`],
//! where player movement reads it. Palette changes only record the palette
//! index there; [`field_vm_publish_palettes`] publishes each changed palette
//! once, with the VM's palette state at the end of the tick. Depth and scroll
//! commands go to the background as [`FieldScript`].

use crate::background::{FieldBackgroundPaletteChanged, FieldBackgroundVisibilityChanged};
use crate::simulation::FieldSimulation;
use crate::vm::{FieldScript, FieldVmResource};

use bevy::prelude::*;
use lifestream_vm_field::BackgroundCommand;
use log::error;
use std::mem;

/// Applies a background command of a field script.
pub(super) fn apply(
    command: BackgroundCommand,
    simulation: &mut FieldSimulation,
    visibility: &mut MessageWriter<FieldBackgroundVisibilityChanged>,
    scripts: &mut MessageWriter<FieldScript<BackgroundCommand>>,
) {
    match command {
        BackgroundCommand::BackgroundChange {
            background_state_id,
            value,
        } => {
            visibility.write(FieldBackgroundVisibilityChanged {
                register_index: usize::from(background_state_id),
                mask: value,
            });
        }
        BackgroundCommand::PaletteChanged { palette_index } => {
            let palette_index = usize::from(palette_index);
            if !simulation.changed_palettes.contains(&palette_index) {
                simulation.changed_palettes.push(palette_index);
            }
        }
        BackgroundCommand::SetBackgroundMovieState { enabled } => {
            simulation.background_movie = enabled;
        }
        command => {
            scripts.write(FieldScript(command));
        }
    }
}

/// Publishes each palette that scripts changed during the tick or the init replay.
///
/// Runs after the VM tick and after the init call replay, so a palette changed
/// several times in a tick is published once with its final colors.
pub(crate) fn field_vm_publish_palettes(
    field_vm: Res<FieldVmResource>,
    mut simulation: ResMut<FieldSimulation>,
    mut palettes: MessageWriter<FieldBackgroundPaletteChanged>,
) {
    for palette_index in mem::take(&mut simulation.changed_palettes) {
        let palette = match field_vm.vm.active_palette(palette_index) {
            Ok(palette) => palette,
            Err(error) => {
                error!("Failed to resolve active palette {palette_index}: {error}");
                continue;
            }
        };
        palettes.write(FieldBackgroundPaletteChanged {
            palette_index,
            palette: palette.clone(),
        });
    }
}
