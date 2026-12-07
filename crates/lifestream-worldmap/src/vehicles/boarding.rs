//! Transfers control between a playable actor and a world vehicle.
//!
//! The scene retains riders while vehicles have control. Scripts decide when
//! a vehicle interaction is available; save restoration rebuilds that rider state.

use super::{RiderState, SavedControl, WorldSimulation};
use crate::model::WorldModel;
use crate::WorldPhysicalEntity;

use anyhow::{bail, Result};
use lifestream_vm_world::entity::EntityRef;

/// Describes player selections required after restoring saved vehicle control.
pub(crate) enum VehicleRestoration {
    /// The script-selected player remains in control.
    Unchanged,
    /// The leader is selected before the vehicle to restore its attachment.
    Vehicle {
        /// Playable leader attached to the vehicle.
        leader: EntityRef,
        /// Logical identity selected as the player after restoration.
        vehicle: EntityRef,
    },
    /// The leader, chocobo, and Highwind are selected in attachment order.
    Stacked {
        /// Playable leader attached to the ridden chocobo.
        leader: EntityRef,
        /// Ridden chocobo identity selected after the leader.
        chocobo: EntityRef,
        /// Highwind identity selected last.
        highwind: EntityRef,
    },
}

impl WorldSimulation {
    /// Selects the playable leader behind current vehicle control, if present.
    pub fn playable_leader(&self) -> Option<&EntityRef> {
        let identity = match &self.riders {
            RiderState::Unattached => self.controlled.as_ref()?,
            RiderState::Mounted { rider } => rider,
            RiderState::Stacked { leader, .. } => leader,
        };
        self.actors
            .get(identity)?
            .model
            .as_ref()?
            .is_leader()
            .then_some(identity)
    }

    /// Returns the chocobo that carries `identity` as its attached rider.
    ///
    /// Only the chocobo family carries a rider on its back; other vehicles keep
    /// their rider out of view. The rider draws with the carrier's pose.
    pub(crate) fn carrier(&self, identity: &EntityRef) -> Option<&WorldPhysicalEntity> {
        let carrier = match &self.riders {
            RiderState::Mounted { rider } if rider == identity => self.controlled.as_ref()?,
            RiderState::Stacked { chocobo, leader } if leader == identity => chocobo,
            _ => return None,
        };
        self.actors
            .get(carrier)
            .filter(|actor| actor.model.as_ref().is_some_and(WorldModel::carries_rider))
    }

    /// Reconnects saved vehicle control after stock script initialization.
    /// Missing actors needed by the saved state prevent world activation.
    pub(crate) fn restore_saved_vehicle(
        &mut self,
        control: &SavedControl,
        leader_model: &WorldModel,
    ) -> Result<VehicleRestoration> {
        match control {
            SavedControl::Actor(model) if model.is_leader() => Ok(VehicleRestoration::Unchanged),
            SavedControl::Actor(model) if model.is_boardable() => {
                let (rider, actor) = self.saved_actor(leader_model)?;
                actor.retained = true;
                actor.contact = None;
                let (vehicle, actor) = self.saved_actor(model)?;
                actor.retained = false;
                actor.hidden = false;
                actor.contact = None;
                self.riders = RiderState::Mounted { rider };
                self.controlled = Some(vehicle);
                Ok(VehicleRestoration::Vehicle {
                    leader: rider,
                    vehicle,
                })
            }
            SavedControl::Actor(model) => {
                bail!("saved world player model {model:?} is not playable")
            }
            SavedControl::ChocoboInHighwind => {
                let (leader, actor) = self.saved_actor(leader_model)?;
                actor.retained = true;
                actor.contact = None;
                let (chocobo, actor) = self.saved_actor(&WorldModel::RiddenChocobo)?;
                actor.retained = true;
                actor.contact = None;
                let (highwind, actor) = self.saved_actor(&WorldModel::Highwind)?;
                actor.retained = false;
                actor.hidden = false;
                actor.contact = None;
                self.riders = RiderState::Stacked { chocobo, leader };
                self.controlled = Some(highwind);
                Ok(VehicleRestoration::Stacked {
                    leader,
                    chocobo,
                    highwind,
                })
            }
        }
    }

    /// Borrows a script-created actor required by saved control.
    fn saved_actor(&mut self, model: &WorldModel) -> Result<(EntityRef, &mut WorldPhysicalEntity)> {
        let Some((identity, actor)) = self
            .actors
            .iter_mut()
            .find(|(_, actor)| actor.model.as_ref() == Some(model))
        else {
            bail!("saved world actor {model:?} is missing");
        };
        Ok((*identity, actor))
    }

    /// Retains a rider and selects a script-approved vehicle as the player.
    pub(crate) fn mount_vehicle(&mut self, target: &EntityRef) -> Option<EntityRef> {
        let rider = self.controlled?;
        if rider == *target {
            return None;
        }
        let rider_actor = self.actors.get(&rider)?;
        let target_actor = self.actors.get(target)?;
        let target_model = target_actor.model.as_ref()?;
        if !target_model.is_boardable() || target_actor.retained {
            return None;
        }
        let retained_leader = match &self.riders {
            RiderState::Unattached
                if rider_actor
                    .model
                    .as_ref()
                    .is_some_and(WorldModel::is_leader) =>
            {
                None
            }
            RiderState::Mounted { rider: leader }
                if rider_actor.model.as_ref() == Some(&WorldModel::RiddenChocobo)
                    && target_model == &WorldModel::Highwind =>
            {
                Some(*leader)
            }
            _ => return None,
        };
        let actor = self.actors.get_mut(&rider)?;
        actor.retained = true;
        actor.contact = None;
        let vehicle = self.actors.get_mut(target)?;
        vehicle.hidden = false;
        vehicle.contact = None;
        self.riders = if let Some(leader) = retained_leader {
            RiderState::Stacked {
                chocobo: rider,
                leader,
            }
        } else {
            RiderState::Mounted { rider }
        };
        self.controlled = Some(*target);
        Some(*target)
    }
}
