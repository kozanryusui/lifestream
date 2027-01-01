//! Retains script-visible intent for the production world session.
//!
//! Physical positions and subsystem presentation state live in their owning
//! resources. State here retains script transition intent until scene replacement.

use crate::entrance::EntranceRefusal;
use crate::{
    model::WorldModel, WorldConfiguration, WorldCraterBarrier, WorldDestinationOverrides,
    WorldEntranceLocks, WorldEntranceRiders, WorldMapKind, WorldZoneEntrances,
};
use bevy::prelude::*;
use lifestream_app::game::entrance::WorldEntranceShuffle;
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use lifestream_formats::world::{
    WorldFieldDestination, WorldFieldDestinations, WorldFieldPlacement,
};
use lifestream_state::WorldSnapshot;
use lifestream_vm_world::host::presentation::environment::{ChocoboColor, SubmarineColor};

/// Retains a script transition until the fixed handoff phase accepts or rejects it.
#[derive(Clone)]
pub enum PendingTransition {
    /// Checked outgoing field placement from the active resource set.
    Field(
        /// Checked outgoing field placement from the active world catalog.
        WorldFieldPlacement,
    ),
    /// Incoming world destination for scene reinitialization.
    Reinitialize(
        /// Incoming world destination selected by the script.
        u16,
    ),
    /// Submarine travel replaces the current world family after its fade.
    Family(WorldMapKind),
}

/// Describes a battle that a world script requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptedBattle {
    /// Scene battle formation ID.
    pub formation: u16,
    /// Whether the battle starts preemptive.
    pub preemptive: bool,
    /// Whether the battle is a Yuffie encounter, after which the world leaves for her field.
    pub yuffie: bool,
}

impl ScriptedBattle {
    /// Decodes a script battle argument: the low 16 bits select the formation,
    /// bit 31 marks a preemptive battle and bit 30 the Yuffie destination.
    pub(super) fn from_argument(argument: i32) -> Self {
        Self {
            formation: (argument & 0xffff) as u16,
            preemptive: argument < 0,
            yuffie: argument & 0x4000_0000 != 0,
        }
    }
}

/// Owns host intent for an accepted world session.
pub struct HostState {
    /// Resource family, leader, and incoming module context.
    pub configuration: WorldConfiguration,
    /// Checked outgoing field placements from the active world resource set.
    pub destinations: WorldFieldDestinations,
    /// Accepted script transition awaiting the fixed handoff phase.
    pub pending_transition: Option<PendingTransition>,
    /// Script control permission; input and contact dispatch both consult it.
    pub control: bool,
    /// Interaction edge latched once for this fixed pass, cleared by its input owner.
    pub interaction: bool,
    /// Held Confirm state for this fixed pass; contact events read it.
    pub confirm_held: bool,
    /// Three script-saved native X/Z points with height zero.
    pub points: [Vec3; 3],
    /// Whether scripts request random projection shake on each world tick.
    pub shake: bool,
    /// Last native snapshot, preserving absent category slots and current Glacier markers.
    pub saved: WorldSnapshot,
    /// Random-encounter permission retained for the encounter owner.
    pub encounters: bool,
    /// Tiny Bronco flight permission retained for its movement owner.
    pub tiny_bronco_flight: bool,
    /// Requested ridden chocobo color; absence retains authored colors.
    pub chocobo_color: Option<ChocoboColor>,
    /// Vehicle model whose accepted dismount notifies event 5 on the next VM boundary.
    pub pending_vehicle_dismount: Option<WorldModel>,
    /// Requested submarine color; absence retains authored colors.
    pub submarine_color: Option<SubmarineColor>,
    /// Sound-triggered battle-entry intent consumed by the later battle owner.
    pub battle_flash: bool,
    /// Battle that a script requested; the encounter owner consumes it after the script pass.
    pub pending_battle: Option<ScriptedBattle>,
    /// Countdown in seconds that the next battle runs against, set by the battle-timer
    /// request. The encounter owner consumes it with the next battle request; world
    /// entry clears it.
    pub battle_countdown: Option<u32>,
    /// Whether the controlled entity last stepped from grass onto swamp east of world
    /// X `0x36000`. The Zolom owner writes it every tick; world entry clears it.
    pub zolom_entered_east: bool,
    /// Locked entrances, copied from the resource before each script pass.
    pub entrance_locks: WorldEntranceLocks,
    /// Redirected entrances, copied from the resource before each script pass.
    pub destination_overrides: WorldDestinationOverrides,
    /// Shuffled entrances, copied from the resource before each script pass.
    pub entrance_shuffle: WorldEntranceShuffle,
    /// Rider entrances, copied from the resource before each script pass.
    pub entrance_riders: WorldEntranceRiders,
    /// Mesh event special value below the player at the last rider entrance
    /// check; `None` after a value without a mesh event.
    pub(crate) rider_special: Option<TriangleSpecial>,
    /// Zone entrances, copied from the resource before each script pass.
    pub zone_entrances: WorldZoneEntrances,
    /// Crater barrier, copied from the resource before each script pass.
    pub crater_barrier: WorldCraterBarrier,
    /// Whether the model of [`HostState::crater_barrier`] stands on the map.
    pub(crate) crater_barrier_shown: bool,
    /// Index of the zone entrance in range at the last check; the outer
    /// `None` means no check ran since world entry.
    pub(crate) zone_entrance: Option<Option<usize>>,
    /// Model of the controlled actor at the last zone entrance check; a
    /// check with another model, such as after boarding a vehicle inside a
    /// zone, only records the entrance in range.
    pub(crate) zone_entrance_model: Option<WorldModel>,
    /// Refusal window and refused destinations of the last ticks.
    pub(crate) entrance_refusal: EntranceRefusal,
    /// Trigger destinations that the party tried to enter since the last
    /// script pass; the pass reports them as entrance check messages.
    pub(crate) checked_entrances: Vec<u8>,
    /// Spawn rules in effect for this world visit.
    pub model_spawns: WorldModelSpawns,
}

/// Controls world model spawns for the next world entry.
///
/// The randomizer sets the rules for the active session. The world map
/// copies them before the first script pass. Defaults preserve story timing.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldModelSpawns {
    /// Models that no script spawn creates.
    pub withheld: Vec<WorldModel>,
    /// Spawns Ruby WEAPON as soon as Ultimate WEAPON's crash scene ends.
    pub immediate_ruby: bool,
}

impl HostState {
    /// Initializes host latches before the first system script executes.
    pub fn new(
        configuration: WorldConfiguration,
        saved: WorldSnapshot,
        destinations: WorldFieldDestinations,
    ) -> Self {
        Self {
            configuration,
            destinations,
            pending_transition: None,
            control: true,
            interaction: false,
            confirm_held: false,
            points: [Vec3::ZERO; 3],
            shake: false,
            saved,
            encounters: true,
            tiny_bronco_flight: false,
            chocobo_color: None,
            pending_vehicle_dismount: None,
            submarine_color: None,
            battle_flash: false,
            pending_battle: None,
            battle_countdown: None,
            zolom_entered_east: false,
            entrance_locks: WorldEntranceLocks::default(),
            destination_overrides: WorldDestinationOverrides::default(),
            entrance_shuffle: WorldEntranceShuffle::default(),
            entrance_riders: WorldEntranceRiders::default(),
            rider_special: None,
            zone_entrances: WorldZoneEntrances::default(),
            crater_barrier: WorldCraterBarrier::default(),
            crater_barrier_shown: false,
            zone_entrance: None,
            zone_entrance_model: None,
            entrance_refusal: EntranceRefusal::default(),
            checked_entrances: Vec::new(),
            model_spawns: WorldModelSpawns::default(),
        }
    }

    /// Resolves a destination to its field placement; an override in
    /// [`WorldDestinationOverrides`] replaces the table placement.
    pub fn resolve_destination(
        &self,
        destination: &WorldFieldDestination,
    ) -> Option<WorldFieldPlacement> {
        self.destination_overrides
            .placements
            .get(&destination.number())
            .or_else(|| self.destinations.resolve(destination))
            .copied()
    }
}
