//! Owns environmental zones, spatial points, and evaluated light and sky colors.
//!
//! Script mutations are synchronous. Evaluation runs after input and camera
//! control, before scripts, using the player's staged world position.

use crate::{
    coordinates::{self, NearbyImage},
    lifecycle::WorldInitSystems,
    WorldPhase,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_world::host::presentation::environment::EnvironmentCommand;

/// Registers environmental state before world script initialization.
pub(super) struct WorldEnvironmentPlugin;

impl Plugin for WorldEnvironmentPlugin {
    /// Installs fresh zones and colors on each world entry.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Load),
            initialize.in_set(WorldInitSystems::Create),
        );
    }
}

/// Installs the default environment before scripts define zones.
fn initialize(mut commands: Commands) {
    commands.insert_resource(Environment::default());
}

/// Retains an environmental region or an unlit script target.
#[derive(Default)]
pub(crate) struct Zone {
    /// Canonical position in world units; scripts set X/Z and leave Y zero.
    pub position: Vec3,
    /// Whether this zone contributes color; inactive zones retain spatial queries.
    pub active: bool,
    /// Authored light RGB bytes before factor-seven conversion.
    pub light: [u8; 3],
    /// Upper and lower sky RGB bytes, owned by scripts.
    pub sky: [[u8; 3]; 2],
    /// Transition width and inner radius in world units.
    pub radii: [f32; 2],
}

/// Retains script zones and the colors evaluated before each world VM pass.
/// Script commands update zones; sky and terrain presentation read the evaluated colors.
#[derive(Resource)]
pub(crate) struct Environment {
    /// Sixteen script-addressable regions, including type-zero spatial points.
    pub zones: [Zone; 16],
    /// Selected zone index, checked when changed by scripts.
    selected: usize,
    /// Evaluated directional light RGB bytes, reset when no zone matches.
    pub light: [u8; 3],
    /// Evaluated upper/lower sky RGB bytes, reset when no zone matches.
    pub sky: [[u8; 3]; 2],
    /// Script-owned Meteor visibility, initially false.
    pub meteor: bool,
}

impl Default for Environment {
    /// Starts disabled regions with the native default light and sky.
    fn default() -> Self {
        Self {
            zones: std::array::from_fn(|_| Zone::default()),
            selected: 0,
            light: [110; 3],
            sky: [[0, 0, 255], [250, 255, 255]],
            meteor: false,
        }
    }
}

impl Environment {
    /// Applies zone mutations and rejects operations owned by other consumers.
    pub fn apply(&mut self, command: EnvironmentCommand) -> Result<()> {
        if let EnvironmentCommand::SelectZone { zone, active } = command {
            let index = usize::try_from(zone)?;
            let target = self
                .zones
                .get_mut(index)
                .context("environment zone outside 0..16")?;
            if let Some(active) = active {
                target.active = active;
            }
            self.selected = index;
            return Ok(());
        }
        let zone = self
            .zones
            .get_mut(self.selected)
            .context("missing selected zone")?;
        match command {
            EnvironmentCommand::ZoneMesh { x, z } => {
                ensure!(
                    (0..coordinates::MESH_COLUMNS).contains(&x)
                        && (0..coordinates::MESH_ROWS).contains(&z),
                    "invalid zone mesh"
                );
                zone.position = coordinates::replace_mesh(&zone.position, IVec2::new(x, z));
            }
            EnvironmentCommand::ZoneLocal { x, z } => {
                zone.position = coordinates::replace_local(
                    &zone.position,
                    Vec2::new(f32::from(x & 0x1fff), f32::from(z & 0x1fff)),
                );
            }
            EnvironmentCommand::Light(color) => zone.light = color,
            EnvironmentCommand::Sky { upper, color } => zone.sky[usize::from(!upper)] = color,
            EnvironmentCommand::Radii { width, inner } => {
                zone.radii = [width as f32 * 1024.0, inner as f32 * 1024.0];
            }
            EnvironmentCommand::Meteor(enabled) => self.meteor = enabled,
            other => bail!("environment operation requires another owner: {other:?}"),
        }
        Ok(())
    }

    /// Evaluates strict zone interiors with later applicable regions taking precedence.
    pub(crate) fn evaluate(&mut self, position: &Vec3) {
        self.light = [110; 3];
        self.sky = [[0, 0, 255], [250, 255, 255]];
        for zone in &self.zones {
            let delta = coordinates::displacement(position, &zone.position, NearbyImage::Collision);
            let distance = delta.abs().element_sum() + (position.y - zone.position.y).abs();
            let [width, inner] = zone.radii;
            let distance = (distance - inner).max(0.0);
            if !zone.active || distance >= width {
                continue;
            }
            for channel in 0..3 {
                // The default coefficient is 0x6e << 4; zone bytes are multiplied by seven.
                let blend = distance / width;
                self.light[channel] = ((1760.0 * blend
                    + (1.0 - blend) * f32::from(zone.light[channel]) * 7.0)
                    / 16.0) as u8;
                for (output, (default, target)) in self
                    .sky
                    .iter_mut()
                    .zip([[0_u8, 0, 255], [250, 255, 255]].iter().zip(&zone.sky))
                {
                    output[channel] = (blend * f32::from(default[channel])
                        + (1.0 - blend) * f32::from(target[channel]))
                        as u8;
                }
            }
        }
    }
}
