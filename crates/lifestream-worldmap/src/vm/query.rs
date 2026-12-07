//! Reads script values from current physical and session state.
//!
//! Distances use wrapped flat coordinates. Heading queries use raw deltas, and
//! random reads consume the application generator only when the interpreter asks.

use super::Host;
use crate::{
    angle,
    chocobo::ChocoboSequenceState,
    coordinates::{self, NearbyImage},
    WorldArrival,
};

use lifestream_ui::dialog::DialogPhase;

use anyhow::{bail, Context, Result};
use lifestream_types::WindowId;
use lifestream_vm_world::{
    entity::EntityRef,
    host::{entity::SpatialQuery, query::SystemVariable},
};
use rand::RngExt;

impl Host<'_> {
    /// Resolves a lazy variable at the instruction's current selected actor.
    pub(super) fn read(&mut self, entity: &EntityRef, variable: SystemVariable) -> Result<i32> {
        let actor = self
            .simulation
            .actors
            .get(entity)
            .context("missing query actor")?;
        let location = coordinates::locate(&actor.position);
        Ok(match variable {
            SystemVariable::MeshX => location.mesh.x,
            SystemVariable::MeshZ => location.mesh.y,
            SystemVariable::LocalX => location.local.x.floor() as i32,
            SystemVariable::LocalZ => location.local.y.floor() as i32,
            SystemVariable::Facing => i32::from(angle::to_native(actor.target_heading) >> 4),
            SystemVariable::ArrivalContext => match self.state.configuration.arrival {
                WorldArrival::Other { .. } | WorldArrival::Resume { .. } => 2,
                WorldArrival::Return { .. } => 1,
                WorldArrival::FamilyTransition { .. } => 0,
                _ => 0,
            },
            SystemVariable::ArrivalDestination => match self.state.configuration.arrival {
                WorldArrival::Field { destination } => i32::from(destination),
                WorldArrival::Other { .. }
                | WorldArrival::Return { .. }
                | WorldArrival::Resume { .. }
                | WorldArrival::FamilyTransition { .. } => 0,
            },
            SystemVariable::Leader => i32::from(self.state.configuration.leader.to_raw()),
            SystemVariable::DialogActive => {
                i32::from(self.dialogs.slot(&WindowId::FIRST).phase() != DialogPhase::Idle)
            }
            SystemVariable::Choice => {
                if self.dialogs.slot(&WindowId::FIRST).phase() == DialogPhase::Idle {
                    self.dialog.choice
                } else {
                    -1
                }
            }
            SystemVariable::ChocoboRating => i32::from(self.state.saved.chocobo_rating),
            SystemVariable::EncounterFlag => i32::from(matches!(
                self.state.configuration.arrival,
                WorldArrival::Return { escaped: true, .. }
            )),
            SystemVariable::ZolomEnteredEast => i32::from(self.state.zolom_entered_east),
            SystemVariable::ChocoboReady => i32::from(matches!(
                self.chocobo.state,
                ChocoboSequenceState::Ready | ChocoboSequenceState::Terminated
            )),
            SystemVariable::ChocoboActorsActive => i32::from(!self.chocobo.followers.is_empty()),
            SystemVariable::TriangleSpecial => actor
                .terrain
                .as_ref()
                .map_or(0, |hit| i32::from(u8::from(&hit.attributes.special))),
            SystemVariable::CameraModes => {
                i32::from(self.simulation.camera.mode.to_raw())
                    | (i32::from(self.navigation.to_raw()) << 2)
            }
            SystemVariable::RandomByte => i32::from(self.rng.random::<u8>()),
            other => bail!("world system query requires its owner: {other:?}"),
        })
    }

    /// Evaluates wrapped Manhattan distance or raw-delta heading with checked targets.
    pub(super) fn distance(&self, entity: &EntityRef, query: SpatialQuery) -> Result<i32> {
        let from = self
            .simulation
            .actors
            .get(entity)
            .context("missing spatial actor")?
            .position;
        let (to, divisor, height) = match &query {
            SpatialQuery::ZoneDistance(index) | SpatialQuery::ZoneHeading(index) => (
                self.environment
                    .zones
                    .get(usize::try_from(*index)?)
                    .context("zone outside 0..16")?
                    .position,
                32,
                true,
            ),
            SpatialQuery::ModelDistance(target) => (
                self.simulation
                    .actors
                    .get(target)
                    .context("missing spatial target")?
                    .position,
                16,
                true,
            ),
            SpatialQuery::PointDistance(index) => (
                *self
                    .state
                    .points
                    .get(usize::from(*index))
                    .context("point outside 0..3")?,
                16,
                false,
            ),
        };
        if matches!(query, SpatialQuery::ZoneHeading(_)) {
            let heading = (to.x - from.x).atan2(to.z - from.z);
            return Ok(i32::from(angle::to_native(heading) >> 4));
        }
        let delta = coordinates::displacement(&from, &to, NearbyImage::Collision);
        let vertical = if height { (to.y - from.y).abs() } else { 0.0 };
        Ok(((delta.abs().element_sum() + vertical) / divisor as f32).floor() as i32)
    }
}
