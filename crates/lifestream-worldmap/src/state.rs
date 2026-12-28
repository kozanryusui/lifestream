//! Defines world gameplay state and arrival configuration.
//!
//! Boot owns decoded resources before gameplay starts. A handoff selects an
//! arrival; initialization installs scene resources before gameplay. An accepted
//! field exit keeps the scene visible until the destination takes ownership.

use crate::model::WorldModel;
use lifestream_app::scene::{Scene, SceneStack, WorldScene};

use bevy::prelude::*;
pub use lifestream_app::game::scene::WorldArrival;
use lifestream_formats::CharacterId;
pub use lifestream_state::WorldMapKind;
use lifestream_state::{FF7Memory, WorldResourceSelection};

/// Tracks world loading, gameplay, and field exit.
///
/// It exists while the world map is on the scene stack and starts at
/// [`WorldPhase::Load`] when the world scene starts. A world that replaces
/// itself, such as after a battle, moves through [`WorldPhase::Reset`] back to
/// [`WorldPhase::Load`]. It ends when the world leaves the stack.
#[derive(SubStates, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[source(WorldScene = WorldScene)]
pub enum WorldPhase {
    /// Resource owners create scene state before the first script pass.
    #[default]
    Load,
    /// The first script pass has populated scene state for audio initialization.
    InitVm,
    /// Audio state has consumed the first script pass.
    InitAudio,
    /// Effect state has consumed the first script pass.
    InitEffects,
    /// Actor restoration has completed and world gameplay owns input and presentation.
    Ready,
    /// A field handoff is fading or draining scripts while the world remains visible.
    Exit,
    /// Scene execution has failed; the application releases gameplay and returns to its title.
    Failed,
    /// The old world visual entities are removed before an accepted replacement loads.
    Reset,
}

/// Keeps world display and transition systems scheduled while the world map is
/// the active scene, also during an accepted exit.
///
/// A battle or a menu over the world suspends it completely, and its cameras
/// are off. Gameplay consumers also check
/// [`crate::session::WorldSimulation::running`] before advancing.
pub fn world_scene_active(
    state: Option<Res<State<WorldPhase>>>,
    stack: Res<State<SceneStack>>,
) -> bool {
    stack.active == Scene::World
        && state
            .as_ref()
            .is_some_and(|state| matches!(state.get(), WorldPhase::Ready | WorldPhase::Exit))
}

/// Selects the three world leader model resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldLeader {
    /// Model 0 represents Cloud.
    Cloud,
    /// Model 1 represents Tifa.
    Tifa,
    /// Model 2 represents Cid.
    Cid,
}

impl WorldLeader {
    /// Selects the model for the leader of the party.
    ///
    /// Without a selectable leader, the first of Cloud, Tifa and Cid in the
    /// party walks on the map. A selected leader always uses the Cloud actor,
    /// because the scripts let only Cloud into the Great Glacier and the back
    /// of Icicle Inn; [`crate::model::WorldAppearance`] gives it the figure.
    pub(crate) fn of_party(memory: &FF7Memory) -> Self {
        if memory.leader().is_some() {
            return Self::Cloud;
        }
        let choices = [
            (CharacterId::Cloud, Self::Cloud),
            (CharacterId::Tifa, Self::Tifa),
            (CharacterId::Cid, Self::Cid),
        ];
        let party = memory.party_members();
        choices
            .into_iter()
            .find(|(character, _)| party.contains(character))
            .map_or(Self::Cloud, |(_, leader)| leader)
    }

    /// Selects the actor model represented by this party leader.
    pub fn model(&self) -> WorldModel {
        match self {
            Self::Cloud => WorldModel::Cloud,
            Self::Tifa => WorldModel::Tifa,
            Self::Cid => WorldModel::Cid,
        }
    }

    /// Returns the native world leader model selector.
    pub fn to_raw(&self) -> u8 {
        u8::from(&self.model())
    }
}

/// Holds scene entry choices until the session is replaced.
#[derive(Debug, Clone)]
pub struct WorldConfiguration {
    /// Resource choices fixed when the scene is accepted.
    pub selection: WorldResourceSelection,
    /// Party leader model used by world script queries.
    pub leader: WorldLeader,
    /// Original incoming module context retained for future script initialization.
    pub arrival: WorldArrival,
    /// Story progress read from persistent memory when the scene was accepted.
    pub progress: u16,
}
