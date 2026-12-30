//! Owns field battle settings, random encounter rolls and battle requests.
//!
//! The field script host updates [`FieldEncounterSettings`] and writes
//! [`StartEncounter`] for scripted battles. Player movement reports each
//! moving fixed frame through [`FieldPlayerStep`]; the encounter roll turns
//! accumulated danger into random battle requests. The application checks
//! [`FieldBattleSource`] before a battle suspends the field, starts the battle
//! and writes [`FieldBattleFinished`] after the battle returns or fails to
//! start; the encounter owner then resumes the waiting script.
//!
//! # Random encounters
//!
//! Every eighth moving frame adds `raw speed / table rate` to the danger value,
//! where raw speed is the player's speed in raw fp8 units per frame
//! (`field units per second * 256 / 30`). A random byte below
//! `danger * rate factor >> 12` starts a battle. Special slots are checked first
//! with their own chances out of 64. Normal slots follow, and the sixth slot takes
//! the remaining chance. A mastered Pre-Emptive materia halves the back attack and
//! pincer chances. A normal formation that repeats the previous one is
//! rolled again once. Danger survives field changes and resets after a random battle.

use crate::map::jump::FieldDeparture;
use crate::simulation::FieldSimulation;
use crate::{
    field_entities_advance, field_running, Field, FieldDataLoadedSystems, FieldExitFrame,
    FieldFrameSystems, FieldPhase,
};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_app::resource::ItemCatalog;

use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_app::game::encounter::{
    EncounterMode, EncounterRate, EncounterRules, ForcedBattle, ForcedEncounter,
    ForcedEncounterStarted, StartEncounter,
};
use lifestream_app::scene::Scene;
use lifestream_formats::fld::EncounterTable;
use lifestream_state::character_state::EncounterModifiers;
use lifestream_state::rules::recovery;
use lifestream_vm_field::{BattleModeFlags, BattleTable, VmSignal};
use log::{info, warn};
use rand::{rngs::SmallRng, RngExt};

/// Builds the field battle request for `formation` with the battle mode `flags`.
///
/// `flags` are the battle mode flags that scripts selected last; random
/// battles add the preemptive roll. The application reports the battle
/// completion to a waiting script, also when the battle cannot start.
pub fn start_encounter(formation: u16, flags: &BattleModeFlags) -> StartEncounter {
    StartEncounter {
        source: Scene::Field,
        formation,
        rules: EncounterRules {
            preemptive: flags.preemptive,
            disable_escape: flags.disable_escape,
            suppress_rewards: flags.suppress_rewards,
            skip_victory_music: flags.disable_victory_music,
            skip_victory_pose: flags.disable_victory_pose,
            // Battle Square takes precedence; no field sets both mode bits.
            mode: if flags.arena_mode {
                EncounterMode::BattleSquare
            } else if flags.timed_battle {
                EncounterMode::Timed
            } else {
                EncounterMode::Ordinary
            },
            random: false,
            stage: None,
        },
        defeat_ends_game: !flags.disable_game_over,
        countdown: None,
    }
}

/// Requests the game over screen from a field script.
///
/// The field script host produces it in [`FixedUpdate`]; the application
/// consumes it in [`Last`] of the same frame and releases the field.
#[derive(Message, Debug)]
pub struct FieldGameOverRequest;

/// Reports that a field battle returned with its result or failed to start.
///
/// The application produces it in [`Last`]. The encounter owner consumes it in
/// [`PreUpdate`] of the next frame and signals the field VM, so a waiting script
/// reads the new battle result at the next VM tick. A battle that does not run
/// until its result, such as a development handoff, sends no message.
#[derive(Message, Debug)]
pub struct FieldBattleFinished;

/// Tells whether the field can hand the window to a battle at this frame boundary.
///
/// The application reads it before a battle suspends the active field. The
/// caller checks that the field is the active scene.
#[derive(SystemParam)]
pub struct FieldBattleSource<'w> {
    /// Current field phase; absent while no field scene exists.
    phase: Option<Res<'w, State<FieldPhase>>>,
    /// Pending field phase change.
    next: Res<'w, NextState<FieldPhase>>,
}

impl FieldBattleSource<'_> {
    /// Returns whether the field is ready and no phase change is pending.
    pub fn ready(&self) -> bool {
        self.phase
            .as_ref()
            .is_some_and(|phase| *phase.get() == FieldPhase::Ready)
            && matches!(*self.next, NextState::Unchanged)
    }
}

/// Holds battle settings that field scripts select.
///
/// The field script host writes it. Each field load resets it, so random
/// battles are enabled with the first table and no mode flags until the
/// field's scripts change them.
#[derive(Resource, Debug, Default)]
pub struct FieldEncounterSettings {
    /// Battle mode flags that scripts selected last.
    pub flags: BattleModeFlags,
    /// Encounter table that scripts selected last.
    pub table: BattleTable,
    /// Whether scripts disabled random battles.
    pub random_disabled: bool,
}

/// Holds the random encounter progress that survives field changes.
#[derive(Resource, Debug, Default)]
struct FieldEncounterState {
    /// Accumulated danger in raw speed units divided by the table rate; wraps at 16 bits.
    danger: u16,
    /// Moving-frame counter that rolls every eighth moving frame; each field load clears it.
    frame_phase: u8,
    /// Normal formation of the latest random battle, used to avoid repeats.
    last_formation: Option<u16>,
}

/// Reports that player input moved the player model during a fixed frame.
///
/// Player movement produces it in [`FixedUpdate`]; the encounter roll consumes it.
#[derive(Message, Debug)]
pub(crate) struct FieldPlayerStep {
    /// Movement speed of the step in field units per second.
    pub(crate) speed: f32,
}

/// Registers encounter settings, progress, messages and the encounter roll.
pub(crate) struct FieldEncounterPlugin;

impl Plugin for FieldEncounterPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StartEncounter>()
            .init_resource::<EncounterRate>()
            .init_resource::<ForcedEncounter>()
            .add_message::<ForcedEncounterStarted>()
            .add_message::<FieldGameOverRequest>()
            .add_message::<FieldBattleFinished>()
            .add_message::<FieldPlayerStep>()
            .init_resource::<FieldEncounterSettings>()
            .init_resource::<FieldEncounterState>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                reset.in_set(FieldDataLoadedSystems::ClearTransient),
            )
            .add_systems(PreUpdate, resume)
            .add_systems(
                FixedUpdate,
                roll.after(FieldFrameSystems::Simulation)
                    .run_if(field_running)
                    .run_if(field_entities_advance),
            );
    }
}

/// Signals the field VM that a battle returned or failed to start.
///
/// It also ends the stop of the field after a battle request
/// ([`FieldExitFrame`]); the battle scene stops the field from here on. Runs in
/// [`PreUpdate`], before the fixed ticks of the frame, so the VM sees the
/// signal at its next tick.
fn resume(
    mut finished: MessageReader<FieldBattleFinished>,
    mut simulation: ResMut<FieldSimulation>,
    mut exit: ResMut<FieldExitFrame>,
) {
    exit.battle = false;
    for _ in finished.read() {
        simulation.signal(VmSignal::BattleComplete);
    }
}

/// Resets script settings and the frame phase when a field loads.
fn reset(mut settings: ResMut<FieldEncounterSettings>, mut state: ResMut<FieldEncounterState>) {
    *settings = FieldEncounterSettings::default();
    state.frame_phase = 0;
}

/// Accumulates danger from player steps and requests a random battle in [`FixedUpdate`].
///
/// Every eighth moving frame also advances the field step counter in the
/// game memory and heals the wearers of the Cat's Bell. [`EncounterRate`] scales the battle threshold. While a map jump is pending, steps count for nothing, as in
/// the original, where the exit line suppresses the encounter check. The roll
/// runs after the scripts and does not run in a frame in which a script started
/// a battle, because the application takes a battle request per frame.
///
/// A [`ForcedEncounter`] starts at the first check with random battles on:
/// a table battle skips the threshold roll, an inescapable battle starts its
/// formation without the table.
#[allow(clippy::too_many_arguments)]
fn roll(
    departure: Option<Res<FieldDeparture>>,
    mut steps: MessageReader<FieldPlayerStep>,
    mut state: ResMut<FieldEncounterState>,
    settings: Res<FieldEncounterSettings>,
    field: Option<Res<Field>>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut random: ResMut<GameRandom>,
    mut requests: MessageWriter<StartEncounter>,
    rate: Res<EncounterRate>,
    mut forced: ResMut<ForcedEncounter>,
    mut started: MessageWriter<ForcedEncounterStarted>,
    mut exit: ResMut<FieldExitFrame>,
) {
    let Some(field) = field.filter(|_| departure.is_none()) else {
        steps.clear();
        return;
    };
    let table = match settings.table {
        BattleTable::First => &field.fld.encounters[0],
        BattleTable::Second => &field.fld.encounters[1],
    };
    for step in steps.read() {
        // Adding 0x20 per moving frame wraps to zero on every eighth frame.
        state.frame_phase = state.frame_phase.wrapping_add(0x20);
        if state.frame_phase != 0 {
            continue;
        }
        // The step counter advances before the encounter checks, so fields
        // without encounters still count steps.
        memory.memory.advance_field_step_counter();
        recovery::walk_step(&mut memory.memory, &catalog);
        if settings.random_disabled || !table.enabled || table.rate == 0 {
            continue;
        }
        if let Some(ForcedBattle::Inescapable { formation, stage }) = forced.pending {
            forced.pending = None;
            state.danger = 0;
            state.frame_phase = 0;
            info!("Forced inescapable encounter formation {formation} on stage {stage}");
            let mut request = start_encounter(formation, &settings.flags);
            request.rules.disable_escape = true;
            request.rules.stage = Some(stage);
            requests.write(request);
            exit.battle = true;
            started.write(ForcedEncounterStarted {
                battle: ForcedBattle::Inescapable { formation, stage },
            });
            steps.clear();
            return;
        }
        // Field units per second to raw fp8 units per frame: speed * 256 / 30.
        let raw_speed = (step.speed * 256.0 / 30.0).clamp(0.0, f32::from(u16::MAX)) as u16;
        // Danger pauses while random battles are off, so none is due when they start again.
        if rate.percent != 0 {
            state.danger = state.danger.wrapping_add(raw_speed / u16::from(table.rate));
        }
        let modifiers = match EncounterModifiers::party(&memory.memory, &catalog) {
            Ok(modifiers) => modifiers,
            Err(error) => {
                warn!("Random encounter skipped without party modifiers: {error:#}");
                continue;
            }
        };
        let rng = &mut random.rng;
        let preemptive = rng.random::<u8>() < modifiers.preemptive_chance;
        // The rate option scales the threshold, so 0 % never starts a battle.
        let threshold = ((u32::from(state.danger) * u32::from(modifiers.rate_factor)) >> 12)
            * u32::from(rate.percent)
            / 100;
        let forced_table = forced.pending == Some(ForcedBattle::Table);
        if u32::from(rng.random::<u8>()) >= threshold && !forced_table {
            continue;
        }
        let (formation, keeps_preemptive) = select(
            table,
            &mut state.last_formation,
            modifiers.halves_back_attacks,
            rng,
        );
        let mut flags = settings.flags;
        flags.preemptive |= preemptive && keeps_preemptive;
        state.danger = 0;
        state.frame_phase = 0;
        info!("Random encounter formation {formation}");
        let mut request = start_encounter(formation, &flags);
        request.rules.random = true;
        requests.write(request);
        exit.battle = true;
        if forced_table {
            forced.pending = None;
            started.write(ForcedEncounterStarted {
                battle: ForcedBattle::Table,
            });
        }
        steps.clear();
        return;
    }
}

/// Selects a formation from the table and reports whether a preemptive roll still applies.
///
/// Back attacks cancel the preemptive roll; side and pincer attacks keep it.
/// `halves_back_attacks` halves the back attack and pincer attack chances.
fn select(
    table: &EncounterTable,
    last_formation: &mut Option<u16>,
    halves_back_attacks: bool,
    rng: &mut SmallRng,
) -> (u16, bool) {
    let special = rng.random::<u8>() >> 2;
    let halving = u8::from(halves_back_attacks);
    let mut chance = 0_u8;
    for (slot, keeps_preemptive, shift) in [
        (&table.back_attacks[0], false, halving),
        (&table.back_attacks[1], false, halving),
        (&table.side_attack, true, 0),
        (&table.pincer_attack, true, halving),
    ] {
        chance = chance.wrapping_add(slot.probability >> shift);
        if special < chance {
            return (slot.formation, keeps_preemptive);
        }
    }
    // Rolls slots one to five; `None` leaves the remaining chance to the sixth slot.
    let roll_normal = |rng: &mut SmallRng| {
        let roll = rng.random::<u8>() >> 2;
        let mut chance = 0_u8;
        table.normal[..5]
            .iter()
            .find(|slot| {
                chance = chance.wrapping_add(slot.probability);
                roll < chance
            })
            .map(|slot| slot.formation)
    };
    let sixth = table.normal[5].formation;
    let formation = roll_normal(rng).unwrap_or(sixth);
    if *last_formation != Some(formation) {
        *last_formation = Some(formation);
        return (formation, true);
    }
    // A repeated formation rolls once more; the sixth slot then keeps the latch.
    match roll_normal(rng) {
        Some(formation) => {
            *last_formation = Some(formation);
            (formation, true)
        }
        None => (sixth, true),
    }
}
