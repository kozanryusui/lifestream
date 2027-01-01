//! Rolls world random encounters and opens world battles.
//!
//! Scripts latch battle requests in the world host state. The encounter roll
//! adds random battles while the controlled foot or Buggy model moves on
//! eligible terrain. Both paths select the battle music state and write
//! [`StartEncounter`]; the application checks [`WorldBattleSource`] before a
//! battle suspends the world, starts the battle and answers with
//! [`WorldBattleFinished`] after the battle returns or fails to start.
//!
//! # Random encounters
//!
//! Each moving fixed frame on terrain whose triangle permits encounters advances
//! a step counter that starts at -140 after world entry and each battle. Every
//! seventeenth step adds `(rate << 10) / divisor` to the encounter meter, where
//! `rate` doubles the party factor above 16. A random byte below `meter >> 8`
//! opens a battle from the area's terrain table: chocobo slots when Chocobo
//! Lure permits them, then the alternate groups unless the preemptive roll won,
//! then the six normal slots with one retry against the previous formation.
//! Weighted comparisons use whole packed slot words.
//!
//! # Yuffie encounters
//!
//! Before the other tables, a successful meter roll draws a random byte against
//! the area's Yuffie chance. On forest terrain (types `0x01` and `0x19`), with
//! the Yuffie bit set (bank 2 offset `0x85`, bit 0), the battle uses the first
//! Yuffie formation whose level threshold is not below the level of the first
//! character record, plus one on terrain `0x19`. This branch keeps the meter.
//! After the battle returns, the world leaves for field destination `0x2100`
//! instead of re-entering. [`WorldYuffieEncounters::FightOnly`] enables the
//! branch without the Yuffie bit and re-enters the world after the battle.
//!
//! # Countdown battles
//!
//! A script battle-timer request gives the next battle a countdown (Emerald Weapon
//! without the underwater bit, `wm2` PC `02e2`). The original keeps the request until
//! the world is entered again, which every battle return does, so the next battle
//! request consumes it.
//!
//! # Return
//!
//! Every other returned battle re-enters the world with arrival context 1, as the
//! original module switch does, so the arrival scripts handle chocobo capture and
//! story branches.

use crate::schedule::WorldFixedUpdate;
use crate::{
    audio::WorldAudio, capture_world_handoff, fade::WorldFade, model::WorldModel,
    simulation_running, vm::WorldRuntime, NavigationMode, PendingTransition, WorldArrival,
    WorldFrameSystems, WorldMapKind, WorldPhase, WorldSimulation, WorldTerrain,
};
use lifestream_app::game::encounter::{
    EncounterMode, EncounterRate, EncounterRules, EncounterToggle, ForcedBattle, ForcedEncounter,
    ForcedEncounterStarted, StartEncounter,
};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_app::scene::{Scene, SceneReentry};
use lifestream_app::vfs::VFS;
use lifestream_fixed::Q12;

use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::CharacterId;
use lifestream_formats::{
    world::{
        encounter::table::WorldEncounterTable,
        field_destination::WorldFieldDestination,
        terrain::attributes::{TerrainType, TriangleSpecial},
    },
    WorldEncounters,
};
use lifestream_state::character_state::{party_has_underwater, EncounterModifiers};
use lifestream_state::rules::recovery;
use lifestream_vm_world::host::presentation::MusicSelection;
use log::{error, info, warn};
use rand::{rngs::SmallRng, RngExt};

/// Field destination entered after a Yuffie battle returns.
const YUFFIE_DESTINATION: u16 = 0x2100;

/// Step counter value after world entry and after each battle request.
const ENCOUNTER_GRACE: i32 = -140;

/// World music state that battles select; chocobo battles use the next state.
const BATTLE_MUSIC_STATE: i32 = 4;

/// Describes a battle that world scripts or the random encounter roll open.
///
/// [`open`] turns it into a [`StartEncounter`]; the application answers with
/// [`WorldBattleFinished`].
struct WorldBattle {
    /// Scene battle formation ID, from 0 through 1023.
    formation: u16,
    /// Whether the battle starts preemptive.
    preemptive: bool,
    /// Whether the world leaves for the Yuffie field after the battle returns.
    yuffie: bool,
    /// Whether the random encounter roll selected the battle.
    random: bool,
    /// Whether the battle forbids escape regardless of the formation.
    inescapable: bool,
    /// Battle stage that replaces the formation's stage; `None` keeps it.
    stage: Option<u16>,
    /// Countdown in seconds that the battle runs against, from the script battle-timer
    /// request; absent for ordinary battles. A countdown that reaches zero ends the game
    /// unless the party escapes.
    countdown: Option<u32>,
}

/// Reports that a requested world battle returned or failed to start.
///
/// The application produces it in [`Last`]; the encounter owner restores the
/// music selected before the battle and restarts the step grace.
#[derive(Message, Debug)]
pub struct WorldBattleFinished {
    /// Whether the battle ran and returned; false when it failed to start.
    pub returned: bool,
    /// Whether the returned battle ended as an escape or with every enemy fled or removed.
    pub escaped: bool,
}

/// Tells whether the world can hand the window to a battle at this frame boundary.
///
/// The application reads it before a battle suspends the world and when the
/// battle returns. The caller checks the scene stack.
#[derive(SystemParam)]
pub struct WorldBattleSource<'w> {
    /// Current world phase; absent while no world scene exists.
    phase: Option<Res<'w, State<WorldPhase>>>,
    /// World session; absent while no world scene exists.
    simulation: Option<Res<'w, WorldSimulation>>,
    /// Arrival context of a world entry that has not been applied yet.
    arrival: Option<Res<'w, WorldArrival>>,
}

impl WorldBattleSource<'_> {
    /// Returns whether the world finished loading.
    pub fn loaded(&self) -> bool {
        self.phase
            .as_ref()
            .is_some_and(|phase| *phase.get() == WorldPhase::Ready)
    }

    /// Returns whether the world finished loading and its simulation runs.
    pub fn ready(&self) -> bool {
        self.loaded()
            && self
                .simulation
                .as_ref()
                .is_some_and(|simulation| simulation.active)
    }

    /// Returns whether a world session exists that answers a returned battle.
    pub fn in_session(&self) -> bool {
        self.simulation.is_some()
    }

    /// Returns whether a world entry waits to apply its arrival context.
    ///
    /// No battle starts during that time, whichever scene requests it.
    pub fn arriving(&self) -> bool {
        self.arrival.is_some()
    }
}

/// Mirrors the field's random-battle switch for world encounters.
///
/// The application copies the latest field `BTLON` state into it every frame.
/// Field loading resets that state, so the world sees the switch of the field it
/// was entered from. While set, the world encounter roll does nothing.
#[derive(Resource, Debug, Default)]
pub struct WorldEncounterGate {
    /// Whether the field's latest `BTLON` disabled random battles.
    pub field_disabled: bool,
}

/// Selects how the Yuffie branch of the random encounter roll behaves.
///
/// Plugins write it at any time; the roll and the battle return read it. The
/// default is the original behaviour.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorldYuffieEncounters {
    /// The Yuffie bit (bank 2 offset `0x85`, bit 0) enables the branch; a
    /// returned battle leaves for field destination `0x2100`.
    #[default]
    Original,
    /// The branch is always enabled, whatever field scripts write to the
    /// Yuffie bit; a returned battle re-enters the world as other battles do.
    FightOnly,
    /// The branch is always disabled, whatever field scripts write to the
    /// Yuffie bit.
    Off,
}

/// Holds encounter tables and roll progress for the active world scene.
#[derive(Resource)]
pub(crate) struct WorldEncounterState {
    /// Encounter tables from `enc_w.bin`; absence disables random encounters.
    tables: Option<WorldEncounters>,
    /// Moving-frame counter; values above 15 attempt a roll and restart at zero.
    counter: i32,
    /// Accumulated encounter meter in rate units scaled by `1 << 10`.
    pub(crate) meter: i32,
    /// Formation of the latest random battle, used to avoid repeats.
    last_formation: Option<u16>,
    /// World battle that waits for its return; [`open`] sets it, [`resume`]
    /// takes it and a world load clears it.
    pending: Option<PendingBattle>,
}

/// Holds a world battle that waits for its return.
struct PendingBattle {
    /// Music selection to restore after the battle returns.
    music: MusicSelection,
    /// Whether the world leaves for the Yuffie field after the battle returns.
    yuffie: bool,
}

/// Registers world battle messages, encounter state and the encounter systems.
pub(crate) fn register(app: &mut App) {
    app.add_message::<StartEncounter>()
        .init_resource::<EncounterRate>()
        .init_resource::<EncounterToggle>()
        .init_resource::<ForcedEncounter>()
        .add_message::<ForcedEncounterStarted>()
        .add_message::<WorldBattleFinished>()
        .init_resource::<WorldEncounterGate>()
        .init_resource::<WorldYuffieEncounters>()
        .insert_resource(WorldEncounterState {
            tables: None,
            counter: ENCOUNTER_GRACE,
            meter: 0,
            last_formation: None,
            pending: None,
        })
        .add_systems(OnEnter(WorldPhase::Load), initialize)
        .add_systems(
            WorldFixedUpdate,
            (open_scripted, roll)
                .chain()
                .in_set(WorldFrameSystems::Late)
                .run_if(simulation_running),
        )
        .add_systems(Update, resume);
}

/// Loads the encounter tables and restarts the step grace at world entry.
fn initialize(mut state: ResMut<WorldEncounterState>, vfs: Res<VFS>) {
    state.counter = ENCOUNTER_GRACE;
    state.meter = 0;
    // A battle that ended the game never reports its return to this scene.
    state.pending = None;
    if state.tables.is_none() {
        match vfs.get_parsed::<WorldEncounters>("ff7/data/wm/enc_w.bin") {
            Ok(tables) => state.tables = Some(tables),
            Err(error) => error!("World encounter tables are unavailable: {error:#}"),
        }
    }
}

/// Opens battles that scripts requested during the latest script pass.
fn open_scripted(
    mut runtime: ResMut<WorldRuntime>,
    mut state: ResMut<WorldEncounterState>,
    mut audio: ResMut<WorldAudio>,
    mut requests: MessageWriter<StartEncounter>,
) {
    let Some(battle) = runtime.state.pending_battle.take() else {
        return;
    };
    open(
        &mut state,
        &mut audio,
        &mut requests,
        WorldBattle {
            formation: battle.formation,
            preemptive: battle.preemptive,
            yuffie: battle.yuffie,
            random: false,
            inescapable: false,
            stage: None,
            countdown: runtime.state.battle_countdown.take(),
        },
        BATTLE_MUSIC_STATE,
    );
}

/// Step counter values at which the Cat's Bell heals.
const WALK_STEPS: [i32; 2] = [8, 16];

/// Advances the step counter and opens a random battle when the meter roll succeeds.
///
/// [`EncounterRate`] scales the meter increment. The counter also heals the
/// wearers of the Cat's Bell at [`WALK_STEPS`].
///
/// A [`ForcedEncounter`] starts at the first moving frame on encounter
/// terrain whose area table is enabled: a table battle skips the step
/// counter, the meter roll and the Yuffie branch; an inescapable battle
/// starts its formation without the table.
fn roll(
    mut runtime: ResMut<WorldRuntime>,
    mut state: ResMut<WorldEncounterState>,
    mut audio: ResMut<WorldAudio>,
    simulation: Res<WorldSimulation>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut random: ResMut<GameRandom>,
    mut requests: MessageWriter<StartEncounter>,
    gate: Res<WorldEncounterGate>,
    yuffie: Res<WorldYuffieEncounters>,
    encounter_rate: Res<EncounterRate>,
    (mut forced, mut started): (
        ResMut<ForcedEncounter>,
        MessageWriter<ForcedEncounterStarted>,
    ),
) {
    if gate.field_disabled
        || state.pending.is_some()
        || runtime.state.configuration.selection.family == WorldMapKind::Underwater
        || !runtime.state.control
    {
        return;
    }
    let Some(actor) = simulation
        .controlled
        .as_ref()
        .and_then(|identity| simulation.actors.get(identity))
    else {
        return;
    };
    // Mask 0x47 admits the foot models and the Buggy.
    let foot = matches!(
        actor.model,
        Some(WorldModel::Cloud | WorldModel::Tifa | WorldModel::Cid)
    );
    if !(foot || actor.model == Some(WorldModel::Buggy)) || !runtime.state.encounters {
        state.counter = 0;
        return;
    }
    let Some(terrain) = actor.terrain.as_ref() else {
        return;
    };
    let moved = actor.position.x != actor.previous_position.x
        || actor.position.z != actor.previous_position.z;
    if terrain.attributes.special != TriangleSpecial::EncounterEligible || !moved {
        return;
    }
    let table_enabled = state.tables.as_ref().is_some_and(|tables| {
        tables
            .table(
                terrain.attributes.encounter_area,
                terrain.attributes.terrain,
            )
            .enabled()
    });
    let forced_battle = forced.pending.filter(|_| table_enabled);
    if let Some(ForcedBattle::Inescapable { formation, stage }) = forced_battle {
        forced.pending = None;
        state.counter = 0;
        info!("World forced inescapable encounter formation {formation} on stage {stage}");
        open(
            &mut state,
            &mut audio,
            &mut requests,
            WorldBattle {
                formation,
                preemptive: false,
                yuffie: false,
                random: false,
                inescapable: true,
                stage: Some(stage),
                countdown: runtime.state.battle_countdown.take(),
            },
            BATTLE_MUSIC_STATE,
        );
        started.write(ForcedEncounterStarted {
            battle: ForcedBattle::Inescapable { formation, stage },
        });
        return;
    }
    let forced_table = forced_battle == Some(ForcedBattle::Table);
    let attempt = state.counter > 15 || forced_table;
    if WALK_STEPS.contains(&state.counter) {
        recovery::walk_step(&mut memory.memory, &catalog);
    }
    state.counter += 1;
    if !attempt {
        return;
    }
    state.counter = 0;
    let modifiers = match EncounterModifiers::party(&memory.memory, &catalog) {
        Ok(modifiers) => modifiers,
        Err(error) => {
            warn!("World encounter skipped without party modifiers: {error:#}");
            return;
        }
    };
    // Factors above 16 double: rate = r * (1 + (r > 16)).
    let doubled = |value: u8| u32::from(value) * (1 + u32::from(value > 16));
    let rate = doubled(modifiers.rate_factor);
    if rate == 0 && !forced_table {
        return;
    }
    let Some(tables) = state.tables.as_ref() else {
        return;
    };
    let table = tables
        .table(
            terrain.attributes.encounter_area,
            terrain.attributes.terrain,
        )
        .clone();
    let yuffie_table = tables.yuffie;
    let chocobo_table = tables.chocobo;
    let increment = match table.rate_divisor {
        0 => 0x7fff,
        divisor => i32::try_from((rate << 10) / u32::from(divisor)).unwrap_or(i32::MAX),
    };
    // The rate option scales the meter increment; 0 % adds nothing.
    let increment = i32::try_from(i64::from(increment) * i64::from(encounter_rate.percent) / 100)
        .unwrap_or(i32::MAX);
    if increment == 0 && !forced_table {
        return;
    }
    state.meter = state.meter.saturating_add(increment);
    let rng = &mut random.rng;
    let meter_failed = state.meter >> 8 <= i32::from(rng.random::<u8>());
    if (meter_failed && !forced_table) || !table.enabled() {
        return;
    }
    // The Yuffie branch draws its chance byte before the other tables and keeps the meter.
    let yuffie_roll = rng.random::<u8>();
    let jungle = terrain.attributes.terrain == TerrainType::Jungle;
    let original = *yuffie == WorldYuffieEncounters::Original;
    let yuffie_enabled = match *yuffie {
        WorldYuffieEncounters::Original => memory.memory.yuffie_encounters_enabled(),
        WorldYuffieEncounters::FightOnly => true,
        WorldYuffieEncounters::Off => false,
    };
    let yuffie_terrain = jungle || terrain.attributes.terrain == TerrainType::Forest;
    let chance = WorldEncounters::yuffie_chance(terrain.attributes.encounter_area);
    if yuffie_roll < chance && yuffie_terrain && yuffie_enabled && !forced_table {
        let level = memory
            .memory
            .savemap()
            .character_records
            .first()
            .map_or(0, |record| u16::from(record.level));
        let index = yuffie_table
            .iter()
            .position(|entry| entry.level_threshold >= level)
            .unwrap_or(7);
        if let Some(entry) = yuffie_table.get(index) {
            // The jungle formation follows the forest formation.
            let formation = entry.formation_id() + u16::from(jungle);
            info!("World Yuffie encounter formation {formation}");
            state.last_formation = Some(formation);
            open(
                &mut state,
                &mut audio,
                &mut requests,
                WorldBattle {
                    formation,
                    preemptive: false,
                    // A fight without the field transition returns as other battles do.
                    yuffie: original,
                    random: true,
                    inescapable: false,
                    stage: None,
                    countdown: runtime.state.battle_countdown.take(),
                },
                BATTLE_MUSIC_STATE,
            );
            return;
        }
    }
    state.meter = 0;
    let (formation, chocobo, preemptive) = select(
        &table,
        &modifiers,
        foot && terrain.attributes.chocobo,
        &memory,
        &mut state.last_formation,
        rng,
    );
    // A chocobo formation publishes its capture rating to world scripts.
    if let (true, Some(selected)) = (chocobo, formation) {
        if let Some(entry) = chocobo_table
            .iter()
            .find(|entry| entry.formation == selected)
        {
            runtime.state.saved.chocobo_rating = entry.rating as u8;
        }
    }
    let Some(formation) = formation else {
        return;
    };
    info!("World random encounter formation {formation}");
    if forced_table {
        forced.pending = None;
        started.write(ForcedEncounterStarted {
            battle: ForcedBattle::Table,
        });
    }
    open(
        &mut state,
        &mut audio,
        &mut requests,
        WorldBattle {
            formation,
            preemptive,
            yuffie: false,
            random: true,
            inescapable: false,
            stage: None,
            countdown: runtime.state.battle_countdown.take(),
        },
        BATTLE_MUSIC_STATE + i32::from(chocobo),
    );
}

/// Selects a formation and reports whether it is a chocobo battle and preemptive.
fn select(
    table: &WorldEncounterTable,
    modifiers: &EncounterModifiers,
    chocobo_terrain: bool,
    memory: &GameMemory,
    last_formation: &mut Option<u16>,
    rng: &mut SmallRng,
) -> (Option<u16>, bool, bool) {
    let mut formation = None;
    if chocobo_terrain && modifiers.chocobo_lure != 0 {
        let roll = Q12::ratio(
            i32::from(rng.random::<u8>()),
            i32::from(modifiers.chocobo_lure),
        )
        .0;
        let mut chance = 0;
        formation = table.chocobo.iter().find_map(|slot| {
            chance += i32::from(slot.0);
            (roll < chance).then(|| slot.formation())
        });
    }
    let chocobo = formation.is_some();
    let preemptive_chance =
        i32::from(modifiers.preemptive_chance) * (1 + i32::from(modifiers.preemptive_chance > 16));
    let preemptive = i32::from(rng.random::<u8>()) < preemptive_chance;
    if !preemptive {
        // A mastered Pre-Emptive shifts the roll one bit further, halving these chances.
        let shift = 8 + u32::from(modifiers.halves_back_attacks);
        if formation.is_none() {
            let roll = i32::from(rng.random::<u8>()) << shift;
            let [first, second] = &table.alternate_pair;
            if roll < i32::from(first.0) {
                formation = Some(first.formation());
            } else if roll < i32::from(first.0) + i32::from(second.0) {
                formation = Some(second.formation());
            }
        }
        let members = memory
            .memory
            .party_members()
            .iter()
            .filter(|member| !matches!(member, CharacterId::None | CharacterId::Blocked))
            .count();
        if formation.is_none() && members > 1 {
            let roll = i32::from(rng.random::<u8>()) << 8;
            if roll < i32::from(table.multiple_party.0) {
                formation = Some(table.multiple_party.formation());
            }
        }
        if formation.is_none() {
            let roll = i32::from(rng.random::<u8>()) << shift;
            if roll < i32::from(table.alternate_single.0) {
                formation = Some(table.alternate_single.formation());
            }
        }
    }
    if formation.is_none() {
        for retry in 0..2 {
            let roll = i32::from(rng.random::<u8>()) << 8;
            let mut chance = 0;
            formation = table.normal.iter().find_map(|slot| {
                chance += i32::from(slot.0);
                (roll < chance).then(|| slot.formation())
            });
            if retry == 1 || formation != *last_formation {
                break;
            }
        }
    }
    if formation.is_some() {
        *last_formation = formation;
    }
    (formation, chocobo, preemptive)
}

/// Selects battle music, restarts the step grace and writes the battle request.
fn open(
    state: &mut WorldEncounterState,
    audio: &mut WorldAudio,
    requests: &mut MessageWriter<StartEncounter>,
    battle: WorldBattle,
    music_state: i32,
) {
    state.counter = ENCOUNTER_GRACE;
    state.pending = Some(PendingBattle {
        music: audio.current,
        yuffie: battle.yuffie,
    });
    if let Some(stop) = audio.release_bridge() {
        audio.stops.push(stop);
    }
    audio.enabled = true;
    match MusicSelection::from_raw(music_state) {
        Ok(selection) => {
            if let Err(error) = audio.select(selection) {
                warn!("World battle music selection failed: {error:#}");
            }
        }
        Err(error) => warn!("World battle music state is invalid: {error:#}"),
    }
    // World defeats always end the game.
    requests.write(StartEncounter {
        source: Scene::World,
        formation: battle.formation,
        rules: EncounterRules {
            preemptive: battle.preemptive,
            mode: if battle.countdown.is_some() {
                EncounterMode::Timed
            } else {
                EncounterMode::Ordinary
            },
            random: battle.random,
            disable_escape: battle.inescapable,
            stage: battle.stage,
            ..default()
        },
        defeat_ends_game: true,
        countdown: battle.countdown,
    });
}

/// Restores the music selected before a battle and re-enters the world after it returns.
///
/// A returned battle rebuilds the world scene from the captured snapshot with
/// arrival context 1, so the arrival scripts run as after a battle. A returned
/// Yuffie battle instead keeps the session and queues the transition to field
/// destination `0x2100`, which the world exit owner runs. A battle that failed
/// to start resumes the session.
///
/// The application marks the world with [`SceneReentry`] when the battle
/// returns, so the old world cameras stay off. The re-entered scene shows its
/// new cameras after activation; a returned battle that keeps the session
/// removes the marker here, so the existing cameras draw again. A returned
/// Yuffie battle keeps the marker and the world fade black, so the field
/// follows the battle without a visible world frame, as in the original.
fn resume(
    mut commands: Commands,
    mut finished: MessageReader<WorldBattleFinished>,
    mut state: ResMut<WorldEncounterState>,
    audio: Option<ResMut<WorldAudio>>,
    session: Option<(
        ResMut<WorldRuntime>,
        ResMut<WorldSimulation>,
        Res<WorldTerrain>,
        Res<NavigationMode>,
    )>,
    memory: Option<ResMut<GameMemory>>,
    fade: Option<ResMut<WorldFade>>,
) {
    let Some((returned, escaped)) = finished
        .read()
        .last()
        .map(|finished| (finished.returned, finished.escaped))
    else {
        return;
    };
    state.counter = ENCOUNTER_GRACE;
    let pending = state.pending.take();
    let yuffie = pending.as_ref().is_some_and(|pending| pending.yuffie);
    // A re-entered scene or a Yuffie field transition keeps the cameras off.
    let mut cameras_off = false;
    if let (true, Some((mut runtime, mut simulation, terrain, navigation)), Some(mut memory)) =
        (returned, session, memory)
    {
        if yuffie {
            let placement = WorldFieldDestination::try_from(YUFFIE_DESTINATION)
                .ok()
                .and_then(|destination| runtime.state.resolve_destination(&destination));
            match placement {
                Some(placement) if runtime.state.pending_transition.is_none() => {
                    runtime.state.pending_transition = Some(PendingTransition::Field(placement));
                    // A covered fade without a rate lets the field exit skip its fade-out.
                    if let Some(mut fade) = fade {
                        fade.intensity = 255;
                        fade.rate = 0;
                        fade.color = Vec4::new(0.0, 0.0, 0.0, 1.0);
                    }
                    cameras_off = true;
                }
                Some(_) => warn!("Yuffie field destination skipped: a world transition is pending"),
                None => warn!("Yuffie field destination {YUFFIE_DESTINATION:#06x} is missing"),
            }
        } else {
            match capture_world_handoff(&runtime, &simulation, &terrain, &navigation, &mut memory) {
                Ok(()) => {
                    simulation.active = false;
                    cameras_off = true;
                    commands.insert_resource(WorldArrival::Return {
                        family: runtime.state.configuration.selection.family,
                        escaped,
                    });
                }
                Err(error) => error!("World return after battle failed: {error:#}"),
            }
        }
    }
    if returned && !cameras_off {
        commands.remove_resource::<SceneReentry>();
    }
    let (Some(pending), Some(mut audio)) = (pending, audio) else {
        return;
    };
    if let Err(error) = audio.select(pending.music) {
        warn!("World music restoration failed: {error:#}");
    }
}

/// Publishes whether the active party carries Underwater materia to the script flag.
///
/// Runs when the world scene starts and when the party menu returns, the points
/// at which the party or its materia can have changed. World scripts read the
/// flag before they start the Emerald Weapon battle.
pub(crate) fn publish_underwater(memory: &mut GameMemory, catalog: &ItemCatalog) {
    match party_has_underwater(&memory.memory, catalog) {
        Ok(underwater) => memory.memory.set_underwater_party(underwater),
        Err(error) => error!("Underwater party check failed: {error:#}"),
    }
}
