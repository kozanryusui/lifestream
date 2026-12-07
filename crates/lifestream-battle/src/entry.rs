//! Prepares formation assets before lifecycle accepts a battle and builds the scene.
//!
//! The development viewer and source encounters select a formation and its
//! options. Preparation loads the stage, actors, party, timers, AI and effects
//! into the [`PreparedBattle`] resource. After acceptance, [`spawn`] consumes it
//! in `Spawn`, creates the scene root and passes the root to the scene builders
//! in a fixed order:
//!
//! | Order | Builder | Input |
//! | --- | --- | --- |
//! | 1 | [`arena::spawn`] | Stage; returns the scene root |
//! | 2 | Common effect registrations | Effect assets |
//! | 3 | [`effect::dispatch::register`] | None |
//! | 4 | [`actor::spawn`] | Actor models |
//! | 5 | [`combatant::party::spawn`] | Party snapshots |
//! | 6 | [`combatant::enemy::spawn`] | Enemy combatants |
//! | 7 | [`action::spawn::spawn`], [`turn::spawn::spawn`] | Timer and command state |
//! | 8 | [`message::spawn`], [`menu::spawn`] | None |
//! | 9 | [`ai::spawn::spawn`] | Actor scripts |
//!
//! Later systems of the `Spawn` chain complete the scene from the components
//! these builders insert.

use super::{
    action, actor, ai, arena,
    catalog::{self, party::PartySetup, BattleCatalog, FormationId, FormationView},
    clock::BattleClock,
    combatant::{self, enemy::PreparedEnemies},
    effect, menu, message,
    mode::RequestedMode,
    state::{BattleReturn, BattleRules, BattleSession},
    turn::{self, PreparedTurns},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_app::vfs::VFS;

use anyhow::{anyhow, Result};
use bevy::prelude::*;
use lifestream_app::game::encounter::EncounterRules;
use log::error;

/// Selects which parts of a formation preparation loads.
pub(super) struct EntryOptions {
    /// Whether the persistent active party joins the formation.
    pub party: bool,
    /// Whether occupied formation slots get actors, timers and AI.
    pub actors: bool,
    /// Optional split model package shown at the battle origin when actors are absent.
    pub model: Option<u16>,
    /// Weapon mesh index of the development model package, from zero through fifteen.
    pub weapon: Option<u8>,
    /// Base motion slot of the development model package.
    pub motion: u16,
    /// Gameplay random seed.
    pub seed: u64,
}

/// Holds the prepared formation assets and source rules until scene construction.
///
/// Preparation inserts it in `Prepare` before lifecycle accepts the request.
/// [`spawn`] removes it in `Spawn` of the same frame. Without an accepted
/// session the assets are dropped.
#[derive(Resource)]
pub(super) struct PreparedBattle {
    /// Stage geometry and camera.
    stage: arena::PreparedStage,
    /// Actor models and motions.
    actors: Option<actor::PreparedActors>,
    /// Party models and combatants.
    party: Option<PartySetup>,
    /// Enemy combatants.
    enemies: Option<PreparedEnemies>,
    /// Timer and command state.
    turns: Option<PreparedTurns>,
    /// Actor scripts.
    ai: Option<ai::catalog::PreparedAi>,
    /// Effect assets.
    effects: Option<effect::PreparedEffects>,
    /// Entry and ending rules that the source selected.
    rules: EncounterRules,
}

/// Loads the formation's assets with the selected options.
pub(super) fn prepare(
    vfs: &VFS,
    battle: &BattleCatalog,
    memory: &GameMemory,
    catalog: &ItemCatalog,
    id: &FormationId,
    view: FormationView,
    options: &EntryOptions,
    rules: EncounterRules,
) -> Result<PreparedBattle> {
    let party = if options.party {
        Some(catalog::party::prepare(&memory.memory, catalog, id, &view)?)
    } else {
        None
    };
    let actors = if options.actors {
        let mut setups = match &party {
            Some(party) => party.actors.clone(),
            None => Vec::new(),
        };
        setups.extend(view.enemies.iter().cloned());
        Some(actor::prepare(vfs, &setups, options.motion)?)
    } else {
        options
            .model
            .map(|model| actor::preview(vfs, model, options.motion, options.weapon))
            .transpose()?
    };
    let turns = if options.actors {
        Some(turn::prepare(
            &memory.memory,
            party.as_ref().map(|party| &party.party),
            &view.layout,
            id,
            view.escape_counter,
            options.seed,
        )?)
    } else {
        None
    };
    let ai = if options.actors {
        Some(ai::catalog::prepare(battle, id, &view.layout)?)
    } else {
        None
    };
    let stage = arena::prepare(vfs, &view)?;
    let enemies = options.actors.then_some(view.combat);
    let effects = actors.as_ref().map(|_| effect::prepare(vfs)).transpose()?;
    Ok(PreparedBattle {
        stage,
        actors,
        party,
        enemies,
        turns,
        ai,
        effects,
        rules,
    })
}

/// Builds the accepted scene from [`PreparedBattle`] in `Spawn`.
///
/// It runs every frame and does nothing without prepared assets. With an
/// accepted session it resets [`BattleClock`], so the first fixed tick of every
/// battle runs a battle frame, and inserts [`BattleRules`] and [`RequestedMode`]
/// on the new root. When a builder cannot run, the battle writes
/// [`BattleReturn`] so that lifecycle restores the source in `Finish` of the
/// same frame.
pub(super) fn spawn(world: &mut World) {
    let Some(prepared) = world.remove_resource::<PreparedBattle>() else {
        return;
    };
    let Some(session) = world
        .get_resource::<BattleSession>()
        .map(|session| session.id)
    else {
        return;
    };
    world.insert_resource(BattleClock::default());
    if let Err(failure) = build(world, prepared) {
        error!("Battle scene construction failed: {failure:#}");
        world.write_message(BattleReturn { session });
    }
}

/// Runs the scene builders in order on the root that [`arena::spawn`] creates.
fn build(world: &mut World, prepared: PreparedBattle) -> Result<()> {
    let root = world
        .run_system_cached_with(arena::spawn, prepared.stage)
        .map_err(|failure| anyhow!("stage: {failure}"))?;
    let rules = prepared.rules;
    world.entity_mut(root).insert((
        BattleRules {
            disable_escape: rules.disable_escape,
            suppress_rewards: rules.suppress_rewards,
            skip_victory_music: rules.skip_victory_music,
            skip_victory_pose: rules.skip_victory_pose,
        },
        RequestedMode(rules.mode),
    ));
    if let Some(effects) = prepared.effects {
        world
            .run_system_cached_with(effect::common::register, (root, effects.sprites))
            .map_err(|failure| anyhow!("common sprites: {failure}"))?;
        world
            .run_system_cached_with(
                effect::common::appearance::register,
                (root, effects.appearance),
            )
            .map_err(|failure| anyhow!("appearance: {failure}"))?;
        world
            .run_system_cached_with(effect::common::defense::register, (root, effects.defense))
            .map_err(|failure| anyhow!("defense: {failure}"))?;
        world
            .run_system_cached_with(effect::common::gunfire::register, (root, effects.gunfire))
            .map_err(|failure| anyhow!("gun-fire: {failure}"))?;
    }
    world
        .run_system_cached(effect::dispatch::register)
        .map_err(|failure| anyhow!("indexed effects: {failure}"))?;
    if let Some(actors) = prepared.actors {
        world
            .run_system_cached_with(actor::spawn, (root, actors))
            .map_err(|failure| anyhow!("actors: {failure}"))?;
    }
    if let Some(party) = prepared.party {
        world
            .run_system_cached_with(combatant::party::spawn, party.party)
            .map_err(|failure| anyhow!("party: {failure}"))?;
    }
    if let Some(enemies) = prepared.enemies {
        world
            .run_system_cached_with(combatant::enemy::spawn, (root, enemies))
            .map_err(|failure| anyhow!("enemies: {failure}"))?;
    }
    if let Some(turns) = prepared.turns {
        let input = (root, turns);
        world
            .run_system_cached_with(action::spawn::spawn, &input)
            .map_err(|failure| anyhow!("target groups: {failure}"))?;
        world
            .run_system_cached_with(turn::spawn::spawn, input)
            .map_err(|failure| anyhow!("timers: {failure}"))?;
    }
    world
        .run_system_cached(message::spawn)
        .map_err(|failure| anyhow!("messages: {failure}"))?;
    world
        .run_system_cached(menu::spawn)
        .map_err(|failure| anyhow!("menu: {failure}"))?;
    if let Some(ai) = prepared.ai {
        world
            .run_system_cached_with(ai::spawn::spawn, (root, ai))
            .map_err(|failure| anyhow!("AI: {failure}"))?;
    }
    Ok(())
}
