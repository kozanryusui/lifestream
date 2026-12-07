//! Owns submarine family changes and underwater physical travel.
//!
//! Input and scripts request the same fixed transition. The scene remains
//! visible through its fade, then the lifecycle accepts the destination family.

pub(super) mod motion;
mod restore;

/// Restores and checks submarine placement while the world scene initializes.
pub(super) use restore::{restore_control, validate_control};

use crate::{
    audio::WorldAudio,
    lifecycle::{handoff, WorldResources},
    movement,
    navigation::NavigationMode,
    session::WorldSimulation,
    terrain::WorldTerrain,
    vm::{PendingTransition, WorldRuntime},
    WorldArrival, WorldFade, WorldMapKind, WorldModel, WorldPhase,
};
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_formats::world::terrain::attributes::TerrainType;
use lifestream_media::audio::StopSound;
use log::error;

/// Starting magnitude of submarine family-change motion in world Y units per tick.
const INITIAL_VERTICAL_STEP: i32 = 20;
/// Native fade request rate 0x10 for a submarine family change.
const FAMILY_FADE_RATE: i32 = 16;

/// Retains a physical input edge and an active submarine family change.
#[derive(Resource, Default)]
pub(crate) struct SubmarineTravel {
    /// Cancel press awaiting accepted terrain before a dive or surface starts.
    pub input_requested: bool,
    /// Fade, handoff, or terminal failure for the current family change.
    phase: TravelPhase,
}

/// Tracks submarine family changes from idle input through a dark handoff.
#[derive(Default)]
enum TravelPhase {
    /// No family change is pending.
    #[default]
    Idle,
    /// Fade and vertical motion are still advancing.
    Fading {
        /// Family selected when the travel request started.
        target: WorldMapKind,
        /// Signed world Y movement in world units for the next fixed tick.
        vertical_step: i32,
    },
    /// The fade is dark and the source scene can be captured.
    Ready {
        /// Target family requested after source capture.
        target: WorldMapKind,
    },
    /// Source capture failed; gameplay stays suspended without retrying each tick.
    Failed,
}

/// Installs fresh travel state before the world script's first pass.
pub(super) fn initialize(mut commands: Commands) {
    commands.insert_resource(SubmarineTravel::default());
}

/// Accepts a script request or a terrain-gated Cancel edge after terrain resolution.
pub(super) fn begin(
    state: Option<Res<State<WorldPhase>>>,
    mut travel: ResMut<SubmarineTravel>,
    mut runtime: ResMut<WorldRuntime>,
    mut simulation: ResMut<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    resources: Res<WorldResources>,
    mut fade: ResMut<WorldFade>,
    mut audio: ResMut<WorldAudio>,
    mut stops: MessageWriter<StopSound>,
) {
    if !state
        .as_ref()
        .is_some_and(|state| *state.get() == WorldPhase::Ready)
        || !simulation.active
        || simulation.suspended
        || !matches!(&travel.phase, TravelPhase::Idle)
    {
        return;
    }
    let scripted = match runtime.state.pending_transition.as_ref() {
        Some(PendingTransition::Family(target)) => Some(*target),
        Some(_) => {
            travel.input_requested = false;
            return;
        }
        None => None,
    };
    let target = if let Some(target) = scripted {
        target
    } else {
        let requested = std::mem::take(&mut travel.input_requested);
        if !requested {
            return;
        }
        let allowed = simulation
            .controlled
            .as_ref()
            .and_then(|id| simulation.actors.get(id))
            .is_some_and(|actor| {
                actor.model.as_ref() == Some(&WorldModel::Submarine)
                    && actor
                        .terrain
                        .as_ref()
                        .is_some_and(|hit| hit.attributes.terrain == TerrainType::Sea)
                    // The original surfaces over any underwater sea. Some of it lies
                    // below shallow surface water or a deep and shallow water border,
                    // where the surfaced submarine can neither move nor dive. Surfacing
                    // there is refused: the surface footprint must accept it.
                    && (terrain.family != WorldMapKind::Underwater
                        || movement::place(
                            &mut actor.clone(),
                            &WorldModel::Submarine,
                            actor.position,
                            &resources.surface.terrain,
                        )
                        .is_ok())
                    // Diving is refused the same way where the underwater map has
                    // no terrain the submarine may use below the surface sea, such
                    // as near Lucrecia's cave. What the original does at such a
                    // place is not known.
                    // The underwater start places the submarine at the shallow depth.
                    && (terrain.family != WorldMapKind::Surface
                        || movement::place(
                            &mut actor.clone(),
                            &WorldModel::Submarine,
                            actor.position.with_y(motion::SHALLOW_DEPTH),
                            &resources.underwater.terrain,
                        )
                        .is_ok())
            });
        if !allowed {
            return;
        }
        match terrain.family {
            WorldMapKind::Surface => WorldMapKind::Underwater,
            WorldMapKind::Underwater => WorldMapKind::Surface,
            WorldMapKind::Glacier => return,
        }
    };
    runtime.state.pending_transition = None;
    travel.input_requested = false;
    travel.phase = TravelPhase::Fading {
        vertical_step: if target == WorldMapKind::Underwater {
            -INITIAL_VERTICAL_STEP
        } else {
            INITIAL_VERTICAL_STEP
        },
        target,
    };
    simulation.active = false;
    fade.request(FAMILY_FADE_RATE, true);
    if let Some(stop) = audio.release_vehicle() {
        stops.write(stop);
    }
}

/// Advances the signed vertical step until the fade reaches full opacity.
pub(super) fn advance(
    mut travel: ResMut<SubmarineTravel>,
    mut simulation: ResMut<WorldSimulation>,
    mut fade: ResMut<WorldFade>,
) {
    let TravelPhase::Fading {
        target,
        vertical_step,
    } = &mut travel.phase
    else {
        return;
    };
    let controlled = simulation.controlled;
    if let Some(actor) = controlled.and_then(|id| simulation.actors.get_mut(&id)) {
        actor.position.y += *vertical_step as f32;
        actor.previous_position = actor.position;
    }
    *vertical_step += *vertical_step >> 2;
    fade.advance();
    if fade.rate == 0 && fade.intensity == 255 {
        let target = *target;
        travel.phase = TravelPhase::Ready { target };
    }
}

/// Captures the source once at darkness and requests the destination family.
pub(super) fn commit(
    mut travel: ResMut<SubmarineTravel>,
    runtime: Res<WorldRuntime>,
    simulation: Res<WorldSimulation>,
    terrain: Res<WorldTerrain>,
    navigation: Res<NavigationMode>,
    mut memory: ResMut<GameMemory>,
    mut commands: Commands,
) {
    let TravelPhase::Ready { target } = &travel.phase else {
        return;
    };
    let target = *target;
    if let Err(error) = handoff::capture(&runtime, &simulation, &terrain, &navigation, &mut memory)
    {
        error!("world submarine handoff failed: {error:#}");
        travel.phase = TravelPhase::Failed;
        return;
    }
    commands.insert_resource(WorldArrival::FamilyTransition { family: target });
    travel.phase = TravelPhase::Idle;
}
