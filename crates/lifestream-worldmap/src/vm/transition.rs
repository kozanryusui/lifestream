//! Applies synchronous script requests for vehicles and module handoffs.
//!
//! A request latches host state before the interpreter resumes. The fixed
//! transition phase later accepts the pending destination or restores its source.
//! Battle requests latch for the world encounter owner, which opens the battle.
//! A field request of a destination in [`crate::WorldEntranceLocks`] is refused:
//! no transition latches, and the refusal window shows the lock text. A
//! destination in [`crate::WorldDestinationOverrides`] leads to its override
//! placement. An entrance in [`crate::WorldEntranceRiders`] issues the same
//! field request for a ridden chocobo after the script pass, and an entrance
//! in [`crate::WorldZoneEntrances`] for a controlled model near a zone.

use super::{state::ScriptedBattle, Host, PendingTransition};
use crate::audio::{self, AudioCommand};
use crate::coordinates::{self, NearbyImage};
use crate::{chocobo::ChocoboSequenceState, model::WorldModel, WorldMapKind};

use anyhow::{ensure, Context, Result};
use bevy::math::Vec3;
use lifestream_vm_world::{
    entity::EntityRef,
    host::{
        entity::SpatialQuery,
        presentation::MusicSelection,
        transition::{TransitionCommand, VehicleCommand},
    },
};
use log::info;

/// Script zone of the Northern Crater centre.
const CRATER_ZONE: i32 = 14;

/// Zone distance at which the Highwind bounces off the crater barrier, as in
/// the original. It covers the impassable centre at every flight height.
const CRATER_BARRIER_DISTANCE: i32 = 256;

impl Host<'_> {
    /// Applies vehicle interaction before the next script instruction.
    pub(super) fn apply_vehicle(
        &mut self,
        entity: &EntityRef,
        command: VehicleCommand,
    ) -> Result<Option<EntityRef>> {
        let mut player = None;
        match command {
            VehicleCommand::Interact => {
                let model = self
                    .simulation
                    .actors
                    .get(entity)
                    .and_then(|actor| actor.model);
                ensure!(
                    model.as_ref().is_some_and(WorldModel::is_boardable),
                    "vehicle interaction requires its gameplay owner"
                );
                if self.simulation.controlled.as_ref() == Some(entity) {
                    if model.as_ref() == Some(&WorldModel::TinyBronco)
                        && self.state.tiny_bronco_flight
                    {
                        self.simulation.start_takeoff(self.terrain);
                    }
                } else {
                    if self.state.interaction
                        && !self
                            .simulation
                            .controlled
                            .as_ref()
                            .and_then(|id| self.simulation.actors.get(id))
                            .is_some_and(|actor| actor.contact.as_ref() == Some(entity))
                    {
                        return Ok(None);
                    }
                    player = self.simulation.mount_vehicle(entity);
                    // Mounting a chocobo selects music state 2, the chocobo theme.
                    if player.is_some() && model.as_ref().is_some_and(WorldModel::carries_rider) {
                        self.commands.audio.push(AudioCommand::VehicleMusic(
                            MusicSelection::Other { index: 1 },
                        ));
                    }
                    // Boarding the Highwind selects state 1 while story progress is
                    // 1000 through 1198 and state 3, the Highwind theme, otherwise.
                    if player.is_some() && model.as_ref() == Some(&WorldModel::Highwind) {
                        let progress = self.state.configuration.progress;
                        self.commands.audio.push(AudioCommand::BoardingMusic(
                            if (1000..0x4af).contains(&progress) {
                                MusicSelection::Primary
                            } else {
                                MusicSelection::Other { index: 2 }
                            },
                        ));
                    }
                    if player.is_some()
                        && (model.as_ref() == Some(&WorldModel::Highwind)
                            || (model.as_ref() == Some(&WorldModel::TinyBronco)
                                && self.state.tiny_bronco_flight))
                    {
                        self.simulation.start_takeoff(self.terrain);
                    }
                }
            }
            VehicleCommand::Dismount => {
                let model = self
                    .simulation
                    .controlled
                    .as_ref()
                    .and_then(|id| self.simulation.actors.get(id))
                    .and_then(|actor| actor.model);
                ensure!(
                    model.as_ref().is_some_and(WorldModel::is_boardable),
                    "dismount requires its vehicle gameplay owner"
                );
                if self.simulation.flight.is_some() {
                    self.simulation.request_landing(self.terrain, true);
                } else if let Some(rider) = self.simulation.dismount_vehicle(self.terrain) {
                    if let Some(vehicle) = model.as_ref() {
                        let restored = self
                            .simulation
                            .actors
                            .get(&rider)
                            .and_then(|actor| actor.model.as_ref());
                        self.commands.audio.push(AudioCommand::VehicleMusic(
                            audio::dismount_music(vehicle, restored),
                        ));
                    }
                    self.state.pending_vehicle_dismount = model;
                    player = Some(rider);
                }
            }
        }
        Ok(player)
    }

    /// Applies a control, battle, or module request before the next instruction.
    pub(super) fn apply_transition(
        &mut self,
        _entity: &EntityRef,
        command: TransitionCommand,
    ) -> Result<()> {
        match command {
            TransitionCommand::Control(enabled) => self.state.control = enabled,
            TransitionCommand::Encounters(enabled) => self.state.encounters = enabled,
            TransitionCommand::Battle(argument) => {
                self.state.pending_battle = Some(ScriptedBattle::from_argument(argument))
            }
            // Negative script values have no vanilla use; they give no time.
            TransitionCommand::BattleTimer(seconds) => {
                self.state.battle_countdown = Some(u32::try_from(seconds).unwrap_or(0));
            }
            TransitionCommand::EnableZolom => self.commands.enable_zolom = true,
            TransitionCommand::ChocoboStateThree => {
                self.chocobo.state = ChocoboSequenceState::Terminated;
            }
            TransitionCommand::ChocoboRoute => {
                self.chocobo.route.clear();
                self.chocobo.followers.clear();
                self.chocobo.choice = None;
                self.chocobo.state = ChocoboSequenceState::Searching;
            }
            TransitionCommand::ChocoboChoice(choice) => {
                self.chocobo.choose(choice, self.simulation);
            }
            TransitionCommand::TinyBroncoFlight(enabled) => self.state.tiny_bronco_flight = enabled,
            TransitionCommand::Surface => {
                ensure!(
                    self.state.pending_transition.is_none(),
                    "world scene transition already pending"
                );
                self.state.pending_transition =
                    Some(PendingTransition::Family(WorldMapKind::Surface));
            }
            TransitionCommand::Field(destination) => {
                // A repeated field request keeps the first destination. Proximity
                // scripts repeat the request while the exit drain runs.
                if matches!(
                    self.state.pending_transition,
                    Some(PendingTransition::Field(_))
                ) {
                    return Ok(());
                }
                let state = &mut *self.state;
                let rides_buggy = self
                    .simulation
                    .controlled
                    .as_ref()
                    .and_then(|id| self.simulation.actors.get(id))
                    .is_some_and(|actor| actor.model.as_ref() == Some(&WorldModel::Buggy));
                if rides_buggy
                    && state
                        .entrance_riders
                        .foot_only
                        .contains(&destination.number())
                {
                    return Ok(());
                }
                state.checked_entrances.push(destination.number());
                // A shuffled trigger enters its area; the area's lock and
                // override apply.
                let destination = state.entrance_shuffle.area(&destination);
                if let Some(text) = state.entrance_locks.locked.get(&destination.number()) {
                    state.entrance_refusal.refuse(
                        destination.number(),
                        text,
                        &mut state.control,
                        self.dialogs,
                    );
                    // An aircraft stops at the refusal; with its thrust it
                    // drifts back into the entrance range after the message
                    // and the refusal repeats.
                    if let Some(flight) = self.simulation.flight.as_mut() {
                        flight.speed = 0.0;
                    }
                } else {
                    ensure!(
                        state.pending_transition.is_none(),
                        "world scene transition already pending"
                    );
                    info!(
                        "World leaves for field destination {}",
                        destination.number()
                    );
                    state.pending_transition = Some(PendingTransition::Field(
                        state
                            .resolve_destination(&destination)
                            .context("missing world field placement")?,
                    ));
                }
                if let Some(actor) = self
                    .simulation
                    .controlled
                    .as_ref()
                    .and_then(|id| self.simulation.actors.get_mut(id))
                {
                    // The exit fade holds this pose, and a refused player stays
                    // outside, so retain the last position outside the entrance.
                    actor.position = actor.previous_position;
                    if !actor.airborne {
                        actor.terrain = self.terrain.sample(&actor.position, actor.position.y);
                    }
                    actor.pending_position = None;
                }
            }
            TransitionCommand::Reinitialize(destination) => {
                ensure!(
                    self.state.pending_transition.is_none(),
                    "world scene transition already pending"
                );
                self.state.pending_transition =
                    Some(PendingTransition::Reinitialize(u16::from(destination)));
            }
        }
        Ok(())
    }

    /// Requests the destination of a rider entrance that the controlled chocobo newly stands on.
    ///
    /// Runs after each script pass. The latch follows the scheduler rule for
    /// mesh events: an eligible player fires an entrance when the special
    /// value below it changes to a mesh event value, and a value without a
    /// mesh event clears the latch. The request is a script field request of
    /// the entrance destination, so locks and overrides apply.
    pub(super) fn enter_rider_entrance(&mut self) -> Result<()> {
        let Some(contact) = self.feedback()?.mesh.filter(|contact| contact.eligible) else {
            return Ok(());
        };
        if contact.special.event_index().is_none() {
            self.state.rider_special = None;
            return Ok(());
        }
        if self.state.rider_special == Some(contact.special) {
            return Ok(());
        }
        self.state.rider_special = Some(contact.special);
        let ridden = self
            .simulation
            .controlled
            .as_ref()
            .and_then(|id| self.simulation.actors.get(id))
            .is_some_and(|actor| actor.model.as_ref() == Some(&WorldModel::RiddenChocobo));
        let Some(color) = self.state.chocobo_color.filter(|_| ridden) else {
            return Ok(());
        };
        if self.state.pending_transition.is_some() {
            return Ok(());
        }
        // Mesh indices are row-major in the 36 by 28 grid.
        let Some(destination) = self
            .state
            .entrance_riders
            .entrances
            .iter()
            .find(|entrance| {
                u16::from(entrance.mesh_z) * 36 + u16::from(entrance.mesh_x) == contact.mesh
                    && entrance.special == contact.special
                    && entrance.colors.contains(&color)
            })
            .map(|entrance| entrance.destination.clone())
        else {
            return Ok(());
        };
        self.apply_transition(&EntityRef::System, TransitionCommand::Field(destination))
    }

    /// Reports whether the last step brought the controlled model closer to a
    /// zone on the ground.
    fn approaches_zone(&self, zone: u8) -> Result<bool> {
        let centre = self
            .environment
            .zones
            .get(usize::from(zone))
            .context("zone outside 0..16")?
            .position;
        let distance = |from: &Vec3| {
            coordinates::displacement(from, &centre, NearbyImage::Collision)
                .abs()
                .element_sum()
        };
        Ok(self
            .simulation
            .controlled
            .as_ref()
            .and_then(|id| self.simulation.actors.get(id))
            .is_some_and(|actor| distance(&actor.position) < distance(&actor.previous_position)))
    }

    /// Returns the actor of the crater barrier model.
    pub(super) fn crater_barrier_actor(&self) -> Option<EntityRef> {
        self.simulation
            .actors
            .iter()
            .find(|(_, actor)| actor.model == Some(WorldModel::Barrier))
            .map(|(id, _)| *id)
    }

    /// Reports whether the player flies the Highwind into the crater barrier.
    ///
    /// The bounce takes the control away until its message closes, so it does
    /// not start again while it runs.
    pub(super) fn hits_crater_barrier(&self) -> Result<bool> {
        if self.state.crater_barrier.text.is_none()
            || !self.state.control
            || self.state.pending_transition.is_some()
        {
            return Ok(false);
        }
        let Some(controlled) = self.simulation.controlled.filter(|id| {
            self.simulation
                .actors
                .get(id)
                .is_some_and(|actor| actor.model == Some(WorldModel::Highwind))
        }) else {
            return Ok(false);
        };
        let distance = self.distance(&controlled, SpatialQuery::ZoneDistance(CRATER_ZONE))?;
        Ok(distance <= CRATER_BARRIER_DISTANCE)
    }

    /// Requests the destination of a zone entrance that the controlled model
    /// came within range of since the last check.
    ///
    /// The first check after world entry, and the first check after the
    /// controlled model changes, only record the entrance in range: an
    /// arrival inside the range, or boarding a vehicle inside it, does not
    /// fire it. A locked solid entrance refuses every step towards the zone.
    pub(super) fn enter_zone_entrance(&mut self) -> Result<()> {
        let model = self
            .simulation
            .controlled
            .as_ref()
            .and_then(|id| Some((id.clone(), self.simulation.actors.get(id)?.model?)));
        let mut inside = None;
        if let Some((controlled, model)) = model {
            for (index, entrance) in self.state.zone_entrances.entrances.iter().enumerate() {
                if entrance.model != model {
                    continue;
                }
                let query = SpatialQuery::ZoneDistance(i32::from(entrance.zone));
                if self.distance(&controlled, query)? <= entrance.distance {
                    inside = Some(index);
                    break;
                }
            }
        }
        let held = inside
            .and_then(|index| self.state.zone_entrances.entrances.get(index))
            .filter(|entrance| {
                let locks = &self.state.entrance_locks.locked;
                entrance.solid && locks.contains_key(&entrance.destination.number())
            })
            .map(|entrance| (entrance.zone, entrance.destination.clone()));
        if let Some((zone, destination)) = held {
            // Outside for the latch, so the entrance fires once the lock opens.
            self.state.zone_entrance = Some(None);
            self.state.zone_entrance_model = model.map(|(_, model)| model);
            // A model that is already inside can still leave.
            if self.approaches_zone(zone)? {
                self.apply_transition(&EntityRef::System, TransitionCommand::Field(destination))?;
            }
            return Ok(());
        }
        let controlled_model = model.as_ref().map(|(_, model)| *model);
        let model_changed = self.state.zone_entrance_model != controlled_model;
        self.state.zone_entrance_model = controlled_model;
        let previous = self.state.zone_entrance.replace(inside);
        let entered = !model_changed && previous.is_some_and(|last| last != inside);
        let Some(index) = inside.filter(|_| entered) else {
            return Ok(());
        };
        if self.state.pending_transition.is_some() {
            return Ok(());
        }
        let destination = self
            .state
            .zone_entrances
            .entrances
            .get(index)
            .map(|entrance| entrance.destination.clone())
            .context("zone entrance index is outside the list")?;
        self.apply_transition(&EntityRef::System, TransitionCommand::Field(destination))
    }
}
