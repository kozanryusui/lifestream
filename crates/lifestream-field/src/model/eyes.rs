//! Eye blinking for field character models.
//!
//! Field models expose eye materials through the model loader. This module
//! owns the runtime state that selects open-eye or closed-eye textures for
//! those materials. Party-character identities use dedicated closed-eye
//! `.tex` files. Generic NPC identities use Cloud's closed-eye texture pair
//! for character identity `9`. Scripts toggle the automatic blink timer, or
//! take control of the eye textures until they send the reset payload.
//!
//! # Runtime Units
//!
//! Automatic blinking stores elapsed time as [`Duration`]. The raw
//! `0x40..=0x5f` interval is represented by duration constants so Bevy
//! render-frame rate does not change timing.

use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::FieldUpdate;
use crate::{entity::FieldEntity, field_running};
use crate::{FieldApply, FieldApplySystems};
use lifestream_app::game::GameRandom;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{
    EntityCompletionKind, EyeTextureSelector, KawaiCommand, KawaiEyeTextureCommand, MovementCommand,
};
use log::warn;

use super::material::FieldModelMaterial;
use rand::{rngs::SmallRng, RngExt};
use std::time::Duration;

/// Duration of the closed-eye phase.
///
/// Eye textures stay closed for `1` frame at 30 Hz.
const BLINK_CLOSED_DURATION: Duration = Duration::from_nanos(33_333_333);
/// Minimum automatic blink interval.
///
/// Automatic blinking uses a minimum interval of `0x40` frames at 30 Hz.
const BLINK_MIN_INTERVAL: Duration = Duration::from_nanos(2_133_333_333);
/// Automatic blink interval step.
///
/// Automatic blinking adds a random `0..0x20` frame count at 30 Hz.
const BLINK_INTERVAL_STEP: Duration = Duration::from_nanos(33_333_333);
/// Number of automatic blink interval steps.
const BLINK_INTERVAL_RANGE: u16 = 0x20;

/// Field-model identity used by blink texture lookup.
///
/// Identities come from the exact HRC file stem, compared without case:
///
/// | Stem | Identity |
/// | --- | --- |
/// | `AAAA` | [`Self::Cloud`] |
/// | `ACGD` | [`Self::Barret`] |
/// | `AAGB` | [`Self::Tifa`] |
/// | `ADDA` | [`Self::RedXiii`] |
/// | `ABDA` | [`Self::Cid`] |
/// | `ABJB` | [`Self::Yuffie`] |
/// | `AEBC` | [`Self::CaitSith`] |
/// | `AEHD` | [`Self::Vincent`] |
/// | `AUFF`, `CAHC` | [`Self::Aeris`] |
///
/// Other models, such as young Barret `FQCB` in field `mtcrl_3`, are
/// [`Self::Npc`] and close Cloud's eyes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldModelBlinkIdentity {
    /// Cloud model identity.
    Cloud,
    /// Tifa model identity.
    Tifa,
    /// Aeris model identity.
    Aeris,
    /// Barret model identity.
    Barret,
    /// Red XIII model identity.
    RedXiii,
    /// Cid model identity.
    Cid,
    /// Vincent model identity.
    Vincent,
    /// Yuffie model identity.
    Yuffie,
    /// Cait Sith model identity.
    CaitSith,
    /// NPC model identity for HRC files outside the party table.
    Npc,
}

impl FieldModelBlinkIdentity {
    /// Classifies a model by its HRC file name, such as `ACGD.HRC`.
    pub(super) fn from_hrc(hrc_filename: &str) -> Self {
        let stem = hrc_filename
            .split_once('.')
            .map_or(hrc_filename, |(stem, _)| stem)
            .to_ascii_uppercase();
        match stem.as_str() {
            "AAAA" => Self::Cloud,
            "ACGD" => Self::Barret,
            "AAGB" => Self::Tifa,
            "ADDA" => Self::RedXiii,
            "ABDA" => Self::Cid,
            "ABJB" => Self::Yuffie,
            "AEBC" => Self::CaitSith,
            "AEHD" => Self::Vincent,
            "AUFF" | "CAHC" => Self::Aeris,
            _ => Self::Npc,
        }
    }

    /// Returns the closed-eye texture filenames used by the blink system.
    pub(super) fn closed_eye_texture_names(&self) -> FieldModelClosedEyeTextureNames {
        match self {
            Self::Cloud | Self::Npc => FieldModelClosedEyeTextureNames {
                first: Some("c_eye2"),
                second: Some("c_eye2r"),
            },
            Self::Tifa => FieldModelClosedEyeTextureNames {
                first: Some("t_eye2"),
                second: Some("t_eye2r"),
            },
            Self::Aeris => FieldModelClosedEyeTextureNames {
                first: Some("ea_eye2"),
                second: Some("ea_eye2r"),
            },
            Self::Barret => FieldModelClosedEyeTextureNames {
                first: Some("b_eye2"),
                second: Some("b_eye2r"),
            },
            Self::RedXiii => FieldModelClosedEyeTextureNames {
                first: None,
                second: Some("chi_red5"),
            },
            Self::Cid => FieldModelClosedEyeTextureNames {
                first: Some("ci_eye2"),
                second: Some("ci_eye2r"),
            },
            Self::Vincent => FieldModelClosedEyeTextureNames {
                first: Some("v_eye2"),
                second: Some("v_eye2r"),
            },
            Self::Yuffie => FieldModelClosedEyeTextureNames {
                first: Some("y_eye2"),
                second: Some("y_eye2r"),
            },
            Self::CaitSith => FieldModelClosedEyeTextureNames {
                first: None,
                second: None,
            },
        }
    }
}

/// Closed-eye texture filenames for the first two eye material slots.
#[derive(Debug, Clone)]
pub(super) struct FieldModelClosedEyeTextureNames {
    /// First eye-slot texture filename without extension.
    pub(super) first: Option<&'static str>,
    /// Second eye-slot texture filename without extension.
    pub(super) second: Option<&'static str>,
}

/// Loaded closed-eye texture handles for the first two eye material slots.
#[derive(Debug, Clone, Default)]
pub(super) struct FieldModelClosedEyeTextures {
    /// Closed-eye texture for the first eye material slot.
    pub(super) first: Option<Handle<Image>>,
    /// Closed-eye texture for the second eye material slot.
    pub(super) second: Option<Handle<Image>>,
}

impl FieldModelClosedEyeTextures {
    /// Returns the closed-eye texture handle for an eye slot index.
    pub(super) fn texture_for_slot(&self, slot_index: usize) -> Option<&Handle<Image>> {
        match slot_index {
            0 => self.first.as_ref(),
            1 => self.second.as_ref(),
            _ => None,
        }
    }
}

/// Material slot whose base texture can be swapped by blinking.
#[derive(Debug, Clone)]
pub(super) struct FieldModelEyeSlot {
    /// Material whose [`FieldModelMaterial::base_color_texture`] is swapped.
    pub(super) material: Handle<FieldModelMaterial>,
    /// Default open-eye texture.
    pub(super) open_texture: Handle<Image>,
    /// Closed-eye texture.
    pub(super) closed_texture: Option<Handle<Image>>,
}

/// Automatic and script-driven eye texture state on a field-model root entity.
#[derive(Component, Debug, Clone)]
pub(super) struct FieldModelEyes {
    /// Whether automatic blinking is allowed to advance.
    auto_blink_enabled: bool,
    /// Current automatic eye state and remaining phase duration.
    phase: FieldModelEyePhase,
    /// Eye material slots grouped by `KAWAI/00` selector position.
    slots: [Vec<FieldModelEyeSlot>; 2],
}

/// Automatic eye texture phase.
#[derive(Debug, Clone)]
enum FieldModelEyePhase {
    /// Open-eye phase before the next automatic blink.
    Open {
        /// Time until the next closed-eye phase.
        time_until_blink: Duration,
    },
    /// Closed-eye phase before returning to the model default textures.
    Closed {
        /// Time until open-eye textures are restored.
        time_until_open: Duration,
        /// Open-eye interval selected when the closed-eye phase started.
        next_blink_interval: Duration,
    },
}

impl FieldModelEyes {
    /// Builds eye state with auto-blink enabled and an immediate first blink.
    pub(super) fn new(slots: [Vec<FieldModelEyeSlot>; 2]) -> Self {
        Self {
            auto_blink_enabled: true,
            phase: FieldModelEyePhase::Open {
                time_until_blink: Duration::ZERO,
            },
            slots,
        }
    }

    /// Applies the automatic blink state.
    fn set_auto_blink_enabled(&mut self, enabled: bool) {
        self.auto_blink_enabled = enabled;
    }

    /// Resets the automatic blink phase so the next update starts with closed eyes.
    fn reset_auto_blink_phase(&mut self) {
        self.phase = FieldModelEyePhase::Open {
            time_until_blink: Duration::ZERO,
        };
    }

    /// Advances automatic blink timing and returns selector changes.
    ///
    /// Each blink draws its next interval from `rng`.
    fn advance_time(
        &mut self,
        elapsed: Duration,
        rng: &mut SmallRng,
    ) -> Vec<(EyeTextureSelector, EyeTextureSelector)> {
        let mut selector_changes = Vec::new();
        if !self.auto_blink_enabled {
            return selector_changes;
        }

        let mut remaining_elapsed = elapsed;
        while !remaining_elapsed.is_zero() {
            match &mut self.phase {
                FieldModelEyePhase::Open { time_until_blink } => {
                    if *time_until_blink > remaining_elapsed {
                        *time_until_blink = time_until_blink.saturating_sub(remaining_elapsed);
                        break;
                    }

                    remaining_elapsed = remaining_elapsed.saturating_sub(*time_until_blink);
                    let random_offset = u32::from(rng.random_range(0..BLINK_INTERVAL_RANGE));
                    self.phase = FieldModelEyePhase::Closed {
                        time_until_open: BLINK_CLOSED_DURATION,
                        next_blink_interval: BLINK_MIN_INTERVAL
                            + BLINK_INTERVAL_STEP * random_offset,
                    };
                    selector_changes.push((EyeTextureSelector::Closed, EyeTextureSelector::Closed));
                }
                FieldModelEyePhase::Closed {
                    time_until_open,
                    next_blink_interval,
                } => {
                    if *time_until_open > remaining_elapsed {
                        *time_until_open = time_until_open.saturating_sub(remaining_elapsed);
                        break;
                    }

                    remaining_elapsed = remaining_elapsed.saturating_sub(*time_until_open);
                    self.phase = FieldModelEyePhase::Open {
                        time_until_blink: *next_blink_interval,
                    };
                    selector_changes.push((EyeTextureSelector::Open, EyeTextureSelector::Open));
                }
            }
        }

        selector_changes
    }
}

/// Applies script blink-state messages to field-model eye state.
fn field_model_apply_blink_messages(
    simulation: Res<FieldSimulation>,
    mut messages: MessageReader<FieldScript<MovementCommand>>,
    mut field_entities: Query<(&FieldEntity, &mut FieldModelEyes)>,
) {
    for (entity_index, enabled) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::SetBlinkState { entity, enabled } => Some((entity, *enabled)),
                _ => None,
            })
    {
        let Some((_, mut eyes)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        else {
            warn!(
                "BLINK target entity {} is not assigned to a field model",
                entity_index
            );
            continue;
        };

        eyes.set_auto_blink_enabled(enabled);
    }
}

/// Applies eye texture commands to field-model eye texture state.
fn field_model_apply_eye_texture_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut messages: MessageReader<FieldScript<KawaiCommand>>,
    mut materials: ResMut<Assets<FieldModelMaterial>>,
    mut field_entities: Query<(&FieldEntity, &mut FieldModelEyes)>,
) {
    for (entity_index, command) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                KawaiCommand::ApplyEntityEyeTexture { entity, command } => Some((entity, command)),
                _ => None,
            })
    {
        let Some((_, mut eyes)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_entities.get_mut(entity).ok())
        else {
            warn!(
                "EYETX target entity {} is not assigned to a field model",
                entity_index
            );
            simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
            continue;
        };

        match command {
            KawaiEyeTextureCommand::ResetAutoBlink => {
                eyes.reset_auto_blink_phase();
            }
            KawaiEyeTextureCommand::Set { first, second } => {
                apply_eye_selectors(&mut materials, &eyes, first, second);
            }
        }

        simulation.complete(entity_index.clone(), EntityCompletionKind::Kawai);
    }
}

/// Advances automatic blink state using render-frame delta time.
fn field_model_update_blink(
    time: Res<Time>,
    mut materials: ResMut<Assets<FieldModelMaterial>>,
    mut field_models: Query<&mut FieldModelEyes>,
    mut random: ResMut<GameRandom>,
) {
    let delta = time.delta();
    if delta.is_zero() {
        return;
    }

    for mut eyes in field_models.iter_mut() {
        for (first, second) in eyes.advance_time(delta, &mut random.rng) {
            apply_eye_selectors(&mut materials, &eyes, &first, &second);
        }
    }
}

/// Applies two eye slot selectors to the loaded eye material slots.
fn apply_eye_selectors(
    materials: &mut Assets<FieldModelMaterial>,
    eyes: &FieldModelEyes,
    first: &EyeTextureSelector,
    second: &EyeTextureSelector,
) {
    let selectors = [first, second];
    for (selector_index, selector) in selectors.iter().enumerate() {
        let Some(slots) = eyes.slots.get(selector_index) else {
            return;
        };
        if slots.is_empty() {
            return;
        }

        for slot in slots.iter() {
            if !apply_eye_selector(materials, slot, selector) {
                return;
            }
        }
    }
}

/// Applies an eye texture selector and returns whether later slots may continue.
fn apply_eye_selector(
    materials: &mut Assets<FieldModelMaterial>,
    slot: &FieldModelEyeSlot,
    selector: &EyeTextureSelector,
) -> bool {
    let Some(mut material) = materials.get_mut(&slot.material) else {
        return true;
    };

    match selector {
        EyeTextureSelector::Open => {
            material.base_color_texture = Some(slot.open_texture.clone());
            true
        }
        EyeTextureSelector::Closed => {
            if let Some(closed_texture) = &slot.closed_texture {
                material.base_color_texture = Some(closed_texture.clone());
                true
            } else {
                material.base_color_texture = Some(slot.open_texture.clone());
                false
            }
        }
    }
}

/// Registers field-model blink messages and runtime systems.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FieldApply,
        (
            field_model_apply_blink_messages,
            field_model_apply_eye_texture_messages,
        )
            .chain()
            .in_set(FieldApplySystems::Apply),
    )
    .add_systems(FieldUpdate, field_model_update_blink.run_if(field_running));
}
