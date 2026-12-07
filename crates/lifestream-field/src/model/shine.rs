//! Time-driven KAWAI SHINE runtime for field models.
//!
//! `KAWAI/0D` controls a sweeping glint that is attached to a field model
//! through its VM entity. This module owns the engine-facing state and
//! keeps the visible effect, while the parser and VM dispatcher own the script payload shape.
//!
//! # Coordinate Space
//!
//! Source positions use the same Bevy mesh-local axes as field model vertices:
//! source field-model `(x, y, z)` becomes `(x, -y, -z)`. The SHINE point is
//! generated in the render path basis and maps into stored
//! mesh-local axes as `(-x, z, -y)`, matching the field-light vector basis
//! before model-facing corrections.
//!
//! # Runtime Units
//!
//! Preset values are converted when [`FieldModelShineParameters`] is created.
//! Runtime state stores seconds, radians, and mesh-local source units.

use super::{lighting::FieldModelLightState, FieldModelRenderSystems};
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::FieldPostUpdate;
use crate::{entity::FieldEntity, field_running};
use crate::{FieldApply, FieldApplySystems};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{EntityCompletionKind, KawaiCommand, KawaiShineCommand};
use log::warn;

/// Fast sweep speed in radians per second, from `0x20 / 0x100` turns per tick.
const FAST_SHINE_ANGULAR_SPEED: f32 = (32.0 / 256.0) * std::f32::consts::TAU * 30.0;
/// Default sweep speed in radians per second, from `0x10 / 0x100` turns per tick.
const DEFAULT_SHINE_ANGULAR_SPEED: f32 = (16.0 / 256.0) * std::f32::consts::TAU * 30.0;
/// Medium sweep speed in radians per second, from `0x18 / 0x100` turns per tick.
const MEDIUM_SHINE_ANGULAR_SPEED: f32 = (24.0 / 256.0) * std::f32::consts::TAU * 30.0;
/// Slow sweep speed in radians per second, from `0x0c / 0x100` turns per tick.
const SLOW_SHINE_ANGULAR_SPEED: f32 = (12.0 / 256.0) * std::f32::consts::TAU * 30.0;
/// Default startup delay in seconds.
const DEFAULT_SHINE_STARTUP_DELAY: f32 = 100.0 / 30.0;
/// Fast startup delay in seconds, from `0x10` frames at 30 Hz.
const FAST_SHINE_STARTUP_DELAY: f32 = 16.0 / 30.0;
/// Default delay between sweeps in seconds.
const DEFAULT_SHINE_BETWEEN_SWEEPS_DELAY: f32 = 9.0 / 30.0;
/// Visible sweep cutoff in radians.
///
/// The field playback runs until `progress > 0x11f`. Lifestream advances
/// SHINE by render-frame delta time, so it cuts off one
/// `0x10` angle step earlier to avoid exposing the wrap tail.
const SHINE_VISIBLE_SWEEP_END: f32 = 271.0 / 256.0 * std::f32::consts::TAU;
/// Bevy-space horizontal phase offset in radians.
const SHINE_HORIZONTAL_PHASE_OFFSET: f32 = -std::f32::consts::FRAC_PI_2;
/// Default sweep radius in mesh-local source units.
const DEFAULT_SHINE_SWEEP_RADIUS: f32 = 2048.0;
/// Default X amplitude in mesh-local source units.
const DEFAULT_SHINE_X_AMPLITUDE: f32 = 256.0;
/// Default Y amplitude in mesh-local source units.
const DEFAULT_SHINE_Y_AMPLITUDE: f32 = 256.0;
/// Default Z amplitude in mesh-local source units.
const DEFAULT_SHINE_Z_AMPLITUDE: f32 = 128.0;
/// Default divisor applied to the Z path angle.
const DEFAULT_SHINE_Z_PHASE_DIVISOR: f32 = 1.0;
/// Default Z bias in mesh-local source units.
const DEFAULT_SHINE_Z_BIAS: f32 = 0.0;
/// Maximum additive shine contribution before byte-space clamping.
const MAX_SHINE_STRENGTH: f32 = 0.75;

/// Root field-model metadata used for shine preset selection.
#[derive(Component, Debug, Clone)]
pub(super) struct FieldModelShineGroups {
    /// Render-object geometry groups in HRC joint and RSD order.
    pub(super) groups: Vec<FieldModelShineGroup>,
}

/// Render-object geometry counts used by the shine preset selector.
#[derive(Debug, Clone, Copy)]
pub(super) struct FieldModelShineGroup {
    /// Full render-object vertex count from one loaded P file.
    pub(super) vertex_count: usize,
    /// Full render-object polygon count from one loaded P file.
    pub(super) polygon_count: usize,
}

/// Runtime state for a model's SHINE effect.
#[derive(Debug, Clone)]
pub(super) struct FieldModelShine {
    /// Whether SHINE timing advances and can emit material highlights.
    active: bool,
    /// Current phase in the four-phase shine loop.
    phase: FieldModelShinePhase,
    /// Current phase elapsed time in seconds.
    phase_elapsed_seconds: f32,
    sweep_angle_radians: f32,
    /// Cached highlight point in mesh-local source units.
    ///
    /// Updated whenever [`FieldModelShine::advance`] changes
    /// [`FieldModelShine::sweep_angle_radians`].
    highlight_point: Vec3,
    /// Runtime parameters stored in seconds, radians, and mesh-local source units.
    parameters: FieldModelShineParameters,
}

impl Default for FieldModelShine {
    /// Builds inactive SHINE state with neutral material output.
    fn default() -> Self {
        Self::inactive()
    }
}

impl FieldModelShine {
    /// Builds shine state from render-object geometry groups.
    pub(super) fn from_groups(groups: &FieldModelShineGroups) -> Self {
        let parameters = FieldModelShineParameters::from_groups(groups);
        Self::new(parameters)
    }

    /// Builds inactive SHINE state with default runtime parameters.
    fn inactive() -> Self {
        let mut shine = Self {
            active: false,
            phase: FieldModelShinePhase::StartupDelay,
            phase_elapsed_seconds: 0.0,
            sweep_angle_radians: 0.0,
            highlight_point: Vec3::ZERO,
            parameters: FieldModelShineParameters::default(),
        };
        shine.update_highlight_point();
        shine
    }

    /// Builds shine state with the given runtime parameters.
    fn new(parameters: FieldModelShineParameters) -> Self {
        let mut shine = Self {
            active: true,
            phase: FieldModelShinePhase::StartupDelay,
            phase_elapsed_seconds: 0.0,
            sweep_angle_radians: 0.0,
            highlight_point: Vec3::ZERO,
            parameters,
        };
        shine.update_highlight_point();
        shine
    }

    /// Returns whether SHINE timing is active.
    pub(super) fn active(&self) -> bool {
        self.active
    }

    /// Advances state by real engine time while preserving 30 Hz timing.
    pub(super) fn advance(&mut self, delta_seconds: f32) {
        if !self.active || delta_seconds <= 0.0 {
            return;
        }

        if self.phase == FieldModelShinePhase::StartupDelay {
            self.phase_elapsed_seconds += delta_seconds;
            if self.phase_elapsed_seconds > self.parameters.startup_delay_seconds {
                self.phase_elapsed_seconds = 0.0;
                self.sweep_angle_radians = 0.0;
                self.phase = FieldModelShinePhase::FirstSweep;
            }
        } else if self.phase == FieldModelShinePhase::FirstSweep {
            self.sweep_angle_radians +=
                self.parameters.angular_speed_radians_per_second * delta_seconds;
            if self.sweep_angle_radians > self.parameters.visible_sweep_end_radians {
                self.phase_elapsed_seconds = 0.0;
                self.phase = FieldModelShinePhase::BetweenSweepsDelay;
            }
        } else if self.phase == FieldModelShinePhase::BetweenSweepsDelay {
            self.phase_elapsed_seconds += delta_seconds;
            if self.phase_elapsed_seconds > self.parameters.between_sweeps_delay_seconds {
                self.phase_elapsed_seconds = 0.0;
                self.sweep_angle_radians = 0.0;
                self.phase = FieldModelShinePhase::SecondSweep;
            }
        } else if self.phase == FieldModelShinePhase::SecondSweep {
            self.sweep_angle_radians +=
                self.parameters.angular_speed_radians_per_second * delta_seconds;
            if self.sweep_angle_radians > self.parameters.visible_sweep_end_radians {
                self.phase_elapsed_seconds = 0.0;
                self.phase = FieldModelShinePhase::StartupDelay;
            }
        }

        self.update_highlight_point();
    }

    /// Returns SHINE parameters in mesh-local source units.
    pub(super) fn material_values(&self) -> FieldModelShineMaterialValues {
        if self.phase != FieldModelShinePhase::FirstSweep
            && self.phase != FieldModelShinePhase::SecondSweep
        {
            return FieldModelShineMaterialValues::default();
        }

        FieldModelShineMaterialValues {
            point_radius: Vec4::new(
                self.highlight_point.x,
                self.highlight_point.y,
                self.highlight_point.z,
                self.parameters.sweep_radius_mesh_units,
            ),
            params: Vec4::new(MAX_SHINE_STRENGTH, 1.0, 0.0, 0.0),
        }
    }

    /// Updates the cached mesh-local highlight point for the current sweep angle.
    fn update_highlight_point(&mut self) {
        let horizontal_angle =
            self.sweep_angle_radians + self.parameters.horizontal_phase_offset_radians;
        let z_angle = self.sweep_angle_radians / self.parameters.z_phase_divisor;

        let path_x = horizontal_angle.cos() * self.parameters.x_amplitude_mesh_units;
        let path_y = -horizontal_angle.sin() * self.parameters.y_amplitude_mesh_units;
        let path_z = z_angle.sin() * self.parameters.z_amplitude_mesh_units
            + self.parameters.z_bias_mesh_units;

        // Shine uses its renderer basis before polygon distance tests.
        self.highlight_point = Vec3::new(-path_x, path_z, -path_y);
    }
}

/// Material-aligned SHINE parameters in mesh-local source units.
#[derive(Debug, Clone, Default)]
pub(super) struct FieldModelShineMaterialValues {
    /// SHINE highlight point in mesh-local source units and radius in mesh-local source units.
    pub(super) point_radius: Vec4,
    /// SHINE maximum strength, enabled flag, and reserved values in normalized units.
    pub(super) params: Vec4,
}

/// Phase in the four-step shine loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldModelShinePhase {
    /// Initial delay before the first sweep starts.
    StartupDelay,
    /// First moving highlight sweep.
    FirstSweep,
    /// Short delay before the second sweep starts.
    BetweenSweepsDelay,
    /// Second moving highlight sweep.
    SecondSweep,
}

/// Runtime shine parameters.
#[derive(Debug, Clone)]
struct FieldModelShineParameters {
    /// Sweep angular speed in radians per second.
    angular_speed_radians_per_second: f32,
    /// Delay before the first sweep in seconds.
    startup_delay_seconds: f32,
    /// Delay between the two sweeps in seconds.
    between_sweeps_delay_seconds: f32,
    /// Visible sweep cutoff in radians.
    visible_sweep_end_radians: f32,
    /// Bevy-space horizontal phase offset in radians.
    horizontal_phase_offset_radians: f32,
    /// Sweep radius in mesh-local source units.
    sweep_radius_mesh_units: f32,
    /// Path X amplitude in mesh-local source units before renderer-basis conversion.
    x_amplitude_mesh_units: f32,
    /// Path Y amplitude in mesh-local source units before renderer-basis conversion.
    y_amplitude_mesh_units: f32,
    /// Path Z amplitude in mesh-local source units before renderer-basis conversion.
    z_amplitude_mesh_units: f32,
    /// Divisor applied to the Z path angle.
    z_phase_divisor: f32,
    /// Path Z bias in mesh-local source units before renderer-basis conversion.
    z_bias_mesh_units: f32,
}

impl Default for FieldModelShineParameters {
    fn default() -> Self {
        Self {
            angular_speed_radians_per_second: DEFAULT_SHINE_ANGULAR_SPEED,
            startup_delay_seconds: DEFAULT_SHINE_STARTUP_DELAY,
            between_sweeps_delay_seconds: DEFAULT_SHINE_BETWEEN_SWEEPS_DELAY,
            visible_sweep_end_radians: SHINE_VISIBLE_SWEEP_END,
            horizontal_phase_offset_radians: SHINE_HORIZONTAL_PHASE_OFFSET,
            sweep_radius_mesh_units: DEFAULT_SHINE_SWEEP_RADIUS,
            x_amplitude_mesh_units: DEFAULT_SHINE_X_AMPLITUDE,
            y_amplitude_mesh_units: DEFAULT_SHINE_Y_AMPLITUDE,
            z_amplitude_mesh_units: DEFAULT_SHINE_Z_AMPLITUDE,
            z_phase_divisor: DEFAULT_SHINE_Z_PHASE_DIVISOR,
            z_bias_mesh_units: DEFAULT_SHINE_Z_BIAS,
        }
    }
}

impl FieldModelShineParameters {
    /// Builds runtime parameters from SHINE render-object presets.
    fn from_groups(groups: &FieldModelShineGroups) -> Self {
        let mut parameters = Self::default();
        match groups.groups.as_slice() {
            [first] => parameters.apply_one_group_preset(first),
            [_, _] | [_, _, _] => parameters.apply_two_or_three_group_preset(),
            [first, second, _, _] => parameters.apply_four_group_preset(first, second),
            _ => {}
        }
        parameters
    }

    /// Applies the one-group shine preset family.
    fn apply_one_group_preset(&mut self, first: &FieldModelShineGroup) {
        if first.vertex_count == 0x36 {
            self.angular_speed_radians_per_second = FAST_SHINE_ANGULAR_SPEED;
            self.startup_delay_seconds = FAST_SHINE_STARTUP_DELAY;
            self.sweep_radius_mesh_units = 1024.0;
            self.z_amplitude_mesh_units = 8.0;
        } else if first.vertex_count == 0x23 {
            self.sweep_radius_mesh_units = 512.0;
            self.x_amplitude_mesh_units = 32.0;
            self.y_amplitude_mesh_units = 32.0;
            self.z_amplitude_mesh_units = 64.0;
            self.z_bias_mesh_units = 16.0;
        } else if matches!(
            (first.vertex_count, first.polygon_count),
            (0x70, 0x40) | (0x6d, 0x40) | (0x5e, 0x40) | (0x5f, 0x3e)
        ) {
            self.sweep_radius_mesh_units = 224.0;
            self.x_amplitude_mesh_units = 64.0;
            self.y_amplitude_mesh_units = 64.0;
            self.z_amplitude_mesh_units = 32.0;
        } else if (first.vertex_count, first.polygon_count) == (0x48, 0x8c) {
            self.angular_speed_radians_per_second = FAST_SHINE_ANGULAR_SPEED;
        } else if (first.vertex_count, first.polygon_count) == (0x50, 0x4c) {
            self.angular_speed_radians_per_second = SLOW_SHINE_ANGULAR_SPEED;
            self.sweep_radius_mesh_units = 1024.0;
            self.x_amplitude_mesh_units = 32.0;
            self.y_amplitude_mesh_units = 32.0;
            self.z_amplitude_mesh_units = 32.0;
        }
    }

    /// Applies the shared two-group and three-group shine preset.
    fn apply_two_or_three_group_preset(&mut self) {
        self.angular_speed_radians_per_second = MEDIUM_SHINE_ANGULAR_SPEED;
        self.sweep_radius_mesh_units = 1024.0;
        self.x_amplitude_mesh_units = 128.0;
        self.y_amplitude_mesh_units = 128.0;
        self.z_amplitude_mesh_units = 128.0;
        self.z_bias_mesh_units = 16.0;
    }

    /// Applies the four-group shine preset family.
    fn apply_four_group_preset(
        &mut self,
        first: &FieldModelShineGroup,
        second: &FieldModelShineGroup,
    ) {
        if (first.vertex_count, second.vertex_count) == (0x23, 0x24) {
            self.angular_speed_radians_per_second = MEDIUM_SHINE_ANGULAR_SPEED;
            self.sweep_radius_mesh_units = 1024.0;
            self.x_amplitude_mesh_units = 128.0;
            self.y_amplitude_mesh_units = 128.0;
            self.z_amplitude_mesh_units = 64.0;
            self.z_bias_mesh_units = 40.0;
        } else if (first.vertex_count, second.vertex_count) == (0x10, 0x2a) {
            self.angular_speed_radians_per_second = DEFAULT_SHINE_ANGULAR_SPEED;
            self.sweep_radius_mesh_units = 1024.0;
            self.x_amplitude_mesh_units = 64.0;
            self.y_amplitude_mesh_units = 64.0;
            self.z_amplitude_mesh_units = 128.0;
            self.z_bias_mesh_units = 16.0;
        }
    }
}

/// Applies routed shine commands to assigned field-model entities.
fn field_model_apply_shine_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    mut field_entities: Query<(
        &FieldEntity,
        &FieldModelShineGroups,
        &mut FieldModelLightState,
    )>,
) {
    for (entity_index, command) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                KawaiCommand::ApplyEntityShine { entity, command } => Some((entity, command)),
                _ => None,
            })
    {
        let target = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok());
        let Some(mut target) = target else {
            warn!(
                "KAWAI SHINE target entity {} is not assigned to a field model",
                entity_index
            );
            if *command == KawaiShineCommand::Reset {
                simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            }
            continue;
        };

        match command {
            KawaiShineCommand::Initialize => {
                target.2.initialize_shine(target.1);
            }
            KawaiShineCommand::Step => {
                target.2.step_shine(target.1);
            }
            KawaiShineCommand::Reset => {
                target.2.reset_shine();
                simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            }
        }
    }
}

/// Advances active shine effects after transforms propagate on the render frame.
fn field_model_update_shine(time: Res<Time>, mut light_states: Query<&mut FieldModelLightState>) {
    for mut light_state in light_states.iter_mut() {
        light_state.advance_shine(time.delta_secs());
    }
}

/// Registers field-model shine messages and runtime systems.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FieldApply,
        field_model_apply_shine_messages.in_set(FieldApplySystems::Apply),
    )
    .add_systems(
        FieldPostUpdate,
        field_model_update_shine
            .before(FieldModelRenderSystems::Lighting)
            .in_set(FieldModelRenderSystems::Shine)
            .run_if(field_running),
    );
}
