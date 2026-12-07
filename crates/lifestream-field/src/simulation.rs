//! Holds the per-field state that field scripts and engine systems share.
//!
//! [`FieldSimulation`] maps script entity indices to the ECS entities that
//! present them. Observers keep the map current when a [`FieldEntity`] is
//! added or removed. An index of a replaced field VM never matches, because
//! its generation differs. The resource also holds the script-visible state of
//! the domains that run through the field host: the camera and script fades. Field load
//! resets the domain state before init script calls replay.
//!
//! Script entities without a bound body keep their placements and facings in
//! the resource. Binding a [`FieldEntity`] moves the stored pose into the
//! [`FieldBody`] of the entity.

use crate::body::FieldBody;
use crate::camera::position::CameraMoveRequest;
use crate::entity::FieldEntity;
use crate::map::walkmesh::FieldWalkmesh;
use crate::movement::{position::place_body, rotation::FieldRotationQuatExt};
use crate::{FieldDataLoadedSystems, FieldPhase};

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_types::MateriaType;
use lifestream_vm_field::{
    EntityCompletion, EntityCompletionKind, EntityIndex, EntityPoses, PartyCommand, TriggerRequest,
    VmSignal,
};
use log::warn;
use std::collections::HashMap;
use std::mem;

/// Holds the field state that scripts read and write through the field host.
///
/// Engine systems resolve the entity named in a VM request through
/// [`FieldSimulation::entity`] instead of scanning all field entities.
#[derive(Resource)]
pub struct FieldSimulation {
    /// ECS entity of each script entity that has a field entity.
    entities: HashMap<EntityIndex, Entity>,
    /// Camera requests of field scripts.
    pub(crate) camera: CameraRequests,
    /// Holder of the script fade slot that `FADEW` waits for.
    pub(crate) fade: ScriptFadeSlot,
    /// Entity operations that finished since the previous VM tick; the VM
    /// pulls them at the start of its tick.
    completions: Vec<EntityCompletion>,
    /// Background palettes that scripts changed since the last publication,
    /// each listed once.
    pub(crate) changed_palettes: Vec<usize>,
    /// VM-wide signals reported since the previous VM tick; the VM pulls them
    /// at the start of its tick.
    signals: Vec<VmSignal>,
    /// Trigger conditions detected since the previous VM tick; the VM pulls
    /// them at the start of its tick.
    triggers: Vec<TriggerRequest>,
    /// Menu requests that change game memory after the tick.
    pub(crate) memory_menus: Vec<MenuMemoryOperation>,
    /// HP, MP and status recoveries that change game memory after the tick.
    pub(crate) party_recoveries: Vec<PartyCommand>,
    /// Placements and facings of script entities without a bound body.
    pub(crate) unbound_poses: EntityPoses,
    /// Whether a script has started a background movie; the player then moves
    /// 1.5 times as fast. Field loads clear it.
    pub(crate) background_movie: bool,
}

/// Names a menu request of a field script that only changes game memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuMemoryOperation {
    /// Stores Cloud's equipment and materia for a later restore.
    Store,
    /// Restores the stored equipment and materia.
    Restore,
    /// Scales the HP of character records 0..=4 by the bike minigame HP ratios.
    ApplyBikeHpRatios,
    /// Returns the materia and accessory of a leaving character to inventory.
    ReturnCharacterLoadout { character: CharacterId },
    /// Moves materia of the available characters and the stock into Yuffie's stolen-materia table.
    StealMateria,
    /// Gives Yuffie's stolen materia back to the available characters or the stock.
    ReturnStolenMateria,
    /// Writes whether the party owns the materia of a materia set to bank 5.
    CheckMateriaSet { set: MateriaType },
    /// Exchanges the materia of a materia set for its reward materia.
    ExchangeMateriaSet { set: MateriaType },
    /// Copies the levels of the available characters into the party level cache.
    CachePartyLevels,
}

/// Names what holds the script fade slot that `FADEW` waits for.
///
/// The field host reports a running fade for every variant except
/// [`Self::Idle`].
#[derive(Debug, Default)]
pub(crate) enum ScriptFadeSlot {
    /// No fade holds the slot.
    #[default]
    Idle,
    /// The field-load fade-in from black holds the slot until it completes on
    /// the field overlay or a script fade replaces it.
    LoadFadeIn,
    /// A script fade holds the slot until it completes on the script fade layer.
    Script,
}

/// Holds the camera move that scripts requested.
///
/// A scroll runs while a request waits here or the camera window moves; the
/// field host derives the scroll status from both.
#[derive(Default)]
pub(crate) struct CameraRequests {
    /// Move requested during the current tick; the last request of a tick wins.
    /// The camera apply phase takes it.
    pub(crate) move_request: Option<CameraMoveRequest>,
}

impl Default for FieldSimulation {
    /// Starts without entities and without running operations.
    fn default() -> Self {
        Self {
            entities: HashMap::new(),
            camera: CameraRequests::default(),
            fade: ScriptFadeSlot::Idle,
            completions: Vec::new(),
            changed_palettes: Vec::new(),
            signals: Vec::new(),
            triggers: Vec::new(),
            memory_menus: Vec::new(),
            party_recoveries: Vec::new(),
            unbound_poses: EntityPoses::default(),
            background_movie: false,
        }
    }
}

impl FieldSimulation {
    /// Records that an entity operation finished.
    ///
    /// The VM sees the record at the start of its next tick, or of the current
    /// tick when the record precedes the VM tick.
    pub(crate) fn complete(&mut self, entity: EntityIndex, kind: EntityCompletionKind) {
        self.completions.push(EntityCompletion { entity, kind });
    }

    /// Reports a VM-wide signal: a closed dialog, a choice selection, or a
    /// finished movie, menu or battle.
    ///
    /// The VM sees the signal at the start of its next tick, or of the current
    /// tick when the report precedes the VM tick.
    pub fn signal(&mut self, signal: VmSignal) {
        self.signals.push(signal);
    }

    /// Returns and forgets the reported signals.
    pub(crate) fn take_signals(&mut self) -> Vec<VmSignal> {
        mem::take(&mut self.signals)
    }

    /// Records a detected trigger condition.
    ///
    /// The VM queues the trigger at the start of its next tick, or of the
    /// current tick when the record precedes the VM tick.
    pub(crate) fn trigger(&mut self, request: TriggerRequest) {
        self.triggers.push(request);
    }

    /// Returns and forgets the recorded trigger conditions.
    pub(crate) fn take_triggers(&mut self) -> Vec<TriggerRequest> {
        mem::take(&mut self.triggers)
    }

    /// Returns and forgets the recorded entity completions.
    pub(crate) fn take_completions(&mut self) -> Vec<EntityCompletion> {
        mem::take(&mut self.completions)
    }

    /// Returns the field entity of a script entity, if it has one.
    pub fn entity(&self, index: &EntityIndex) -> Option<Entity> {
        self.entities.get(index).cloned()
    }
}

/// Registers the resource and the observers that keep it current.
pub(crate) fn configure(app: &mut App) {
    app.init_resource::<FieldSimulation>()
        .add_observer(add_entity)
        .add_observer(remove_entity)
        .add_systems(
            OnEnter(FieldPhase::Load),
            reset_domains.in_set(FieldDataLoadedSystems::ClearTransient),
        );
}

/// Resets the domain state when a field starts loading.
///
/// Runs before the init script calls of the new field replay, so they start
/// from the default state.
fn reset_domains(mut simulation: ResMut<FieldSimulation>) {
    simulation.camera = CameraRequests::default();
    simulation.fade = ScriptFadeSlot::Idle;
    simulation.completions.clear();
    simulation.changed_palettes.clear();
    simulation.signals.clear();
    simulation.triggers.clear();
    simulation.memory_menus.clear();
    simulation.party_recoveries.clear();
    simulation.unbound_poses.clear();
    simulation.background_movie = false;
}

/// Records a field entity under its script entity index and moves the stored
/// pose of the script entity into its body.
fn add_entity(
    add: On<Add<FieldEntity>>,
    mut entities: Query<(&FieldEntity, Option<&mut FieldBody>)>,
    walkmeshes: Option<Res<FieldWalkmesh>>,
    mut simulation: ResMut<FieldSimulation>,
) {
    let Ok((field_entity, body)) = entities.get_mut(add.entity) else {
        return;
    };
    let index = field_entity.entity_index.clone();
    let pose = body
        .is_some()
        .then(|| simulation.unbound_poses.take(&index))
        .flatten();
    if let (Some(mut body), Some(pose)) = (body, pose) {
        match (pose.position, &walkmeshes) {
            (Some(position), Some(walkmeshes)) => place_body(
                &mut body,
                position.x,
                position.y,
                Some(position.z),
                Some(position.walkmesh),
                walkmeshes,
            ),
            (Some(_), None) => {
                warn!("Field entity {index} is bound before the field walkmesh exists")
            }
            (None, _) => {}
        }
        if let Some(direction) = pose.direction {
            body.face(direction.to_quat());
        }
    }
    simulation.entities.insert(index, add.entity);
}

/// Forgets a field entity when it loses its [`FieldEntity`] component.
fn remove_entity(
    remove: On<Remove<FieldEntity>>,
    entities: Query<&FieldEntity>,
    mut simulation: ResMut<FieldSimulation>,
) {
    if let Ok(field_entity) = entities.get(remove.entity) {
        if simulation.entities.get(&field_entity.entity_index) == Some(&remove.entity) {
            simulation.entities.remove(&field_entity.entity_index);
        }
    }
}
