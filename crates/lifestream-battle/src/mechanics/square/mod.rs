//! Runs Battle Square rounds inside a running battle.
//!
//! Mode bit `0x40` ([`EncounterMode::BattleSquare`](crate::state::EncounterMode::BattleSquare)) makes a victory continue
//! with another formation. Mode construction creates [`BattleSquare`] in
//! [`BattleMode::BattleSquare`] at battle entry. It latches the handicap set from the play time, as
//! `play_time_seconds & 0x7f`, and the participant, which is the last occupied
//! party slot. The outcome controller calls [`start`] on each victory:
//!
//! | Step | Behavior |
//! | --- | --- |
//! | Victory | Counts the battle. After the eighth victory, or when the formation names no Battle Square follower, the battle ends. |
//! | Window 28 | [`SquareRound`] holds timers while the player chooses to continue and stops the handicap reel ([`input`]). |
//! | Continue | Applies the landed handicap, adds its points and starts the formation transition to a random follower. |
//! | Quit | Ends the battle with the escape end flag, which the field reads as result `0x08`. |
//!
//! # Window 28
//!
//! | State | Text | Confirm |
//! | --- | --- | --- |
//! | [`SquareWindow::Greeting`] | `GREAT!!` | Opens the choice. |
//! | [`SquareWindow::Choice`] | `Keep goin'?`, `Of course!` / `No way!`, current points | Left and Right move the cursor; confirm continues or quits. |
//! | [`SquareWindow::Prompt`] | `Slot start!` | Starts the reel with sound `0x1d3` on channel 4. |
//! | [`SquareWindow::Spinning`] | Reel columns | Stops the current column with sound `0x1e3` after the stop delay; a later press shows the result. A held Switch button hides the window, holds the reel and blocks the stop. |
//! | [`SquareWindow::Result`] | Landed handicap text | Continues with the next formation. |
//!
//! # Field contract
//!
//! The arena field scripts read two values in field bank 1:
//!
//! - Bytes 112 through 115: the points as a little-endian `u32`. Each continued
//!   round adds the landed choice's points; a defeat makes the field clear them.
//! - Byte 116: the battles won. The choice writes the round count plus one; a
//!   continued round writes the count before the round. The field writes 8 when
//!   the result is a victory and 0 on a defeat.
//!
//! The participant's saved record does not change: the original restores it
//! from the copy taken at battle entry, so handicaps work on a battle copy.

mod handicap;
pub(crate) mod reels;

use self::{handicap::NextRound, reels::ReelColumn};
use crate::{
    catalog::FormationId,
    combatant::{party::PartyMember, state::LiveVitals},
    menu::{self, cadence::ReelCadence},
    mode::BattleMode,
    outcome::state::EndFlags,
    presentation,
    random::BattleRandom,
    turn::clock::TimerHolds,
    wave,
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{FixedPlayerInput, InputButton, PlayerInput};
use lifestream_app::vfs::VFS;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    kernel::kernel1::init::CharacterRecord, CharacterId, HandicapChoice, CO, HANDICAP_CANDIDATES,
    HANDICAP_ROUNDS, HANDICAP_SETS,
};
use lifestream_state::ActivePartySlot;
use lifestream_types::SoundChannel;
use log::{error, info};
use rand::RngExt;

/// VFS path of the handicap table.
const CO_PATH: &str = "ff7/data/lang/battle/co.bin";

/// Holds the formations that can follow a Battle Square round.
///
/// Enemy construction inserts it on the scene root when the formation names
/// followers (raw ids other than `0xffff`). Formation transitions replace it with
/// the followers of the new formation. [`start`] reads it.
#[derive(Component)]
pub(crate) struct ArenaFormations {
    /// Logical formation ids in configuration order; never empty.
    pub ids: Vec<FormationId>,
}

/// Retains Battle Square state across the rounds of a battle.
///
/// [`spawn`] inserts it at battle entry; it stays until scene teardown.
/// [`start`] counts victories and adds reel columns; [`input`] stops them and
/// applies the landed handicaps.
#[derive(Component)]
pub(crate) struct BattleSquare {
    /// Choices of the latched set, indexed `[candidate][round]`.
    choices: [[HandicapChoice; HANDICAP_ROUNDS]; HANDICAP_CANDIDATES],
    /// Victories counted in this battle, from zero through eight.
    victories: u8,
    /// Reel columns in round order; the last belongs to the latest draw.
    pub columns: Vec<ReelColumn>,
    /// Occupied party slot that receives the handicaps.
    slot: ActivePartySlot,
    /// Character in [`Self::slot`]; persistent writeback skips its record.
    pub character: CharacterId,
    /// Battle copy of the participant's saved record that handicaps change.
    record: CharacterRecord,
    /// Whether the player ended the rounds; the escape flag then stays an escape.
    pub quit: bool,
    /// Whether a landed handicap 7 disables the Item and W-Item commands.
    ///
    /// The handicap application sets it; the command menu reads it for every
    /// party member until the battle ends.
    pub item_seal: bool,
    /// Next-round effect of the latest landed handicap; applies when the next formation loads.
    next_round: NextRound,
}

/// Drives window 28 between two Battle Square rounds.
///
/// [`start`] inserts it on the scene root with timers held; [`input`] removes
/// it when the player continues or quits. The outcome controller does not
/// sample end conditions while it is present.
#[derive(Component)]
pub(crate) struct SquareRound {
    /// Formation that the next round fights.
    next: FormationId,
    /// Window state, advanced by confirmation.
    pub window: SquareWindow,
    /// 60 Hz menu updates since the window opened; text palettes cycle with `frame & 7`.
    pub frame: u32,
}

/// Lists the states of window 28.
pub(crate) enum SquareWindow {
    /// State 5: shows `GREAT!!`.
    Greeting,
    /// State 0: asks whether to continue and shows the current points.
    Choice {
        /// Whether the cursor rests on `No way!`.
        quit: bool,
    },
    /// State 2: shows `Slot start!`.
    Prompt,
    /// State 1: spins the reel of the current round.
    Spinning(ReelCadence),
    /// State 3: shows the landed handicap.
    Result,
}

/// Lists the button requests that window 28 accepts.
enum SquareAction {
    /// Confirm button.
    Confirm,
    /// Left or Right button, which moves the two-choice cursor.
    Toggle,
}

/// Lists the decisions that end window 28.
enum Decision {
    /// Applies the landed handicap and fights the next formation.
    Continue,
    /// Ends the battle as an escape.
    Quit,
}

impl BattleSquare {
    /// Latches the handicap set and the participant at battle entry.
    ///
    /// Fails when the handicap table, persistent memory or a party member is absent.
    pub(crate) fn new(world: &World) -> Result<Self> {
        let co: CO = world
            .get_resource::<VFS>()
            .context("battle VFS is absent")?
            .get_parsed(CO_PATH)?;
        let memory = &world
            .get_resource::<GameMemory>()
            .context("Battle Square requires persistent memory")?
            .memory;
        // The set index is the play time in seconds masked by 0x7f, from 0 through 127.
        let set = (memory.total_seconds_played() & 0x7f) as usize % HANDICAP_SETS;
        let choices = co
            .handicaps
            .get(set)
            .cloned()
            .context("handicap set is absent")?;
        let (slot, character) = [
            ActivePartySlot::First,
            ActivePartySlot::Second,
            ActivePartySlot::Third,
        ]
        .into_iter()
        .zip(memory.party_members())
        .rfind(|(_, character)| !matches!(character, CharacterId::None | CharacterId::Blocked))
        .context("Battle Square has no party member")?;
        let record = memory
            .character_snapshot(&character)
            .context("Battle Square participant has no saved record")?;
        info!("Battle Square uses handicap set {set}");
        Ok(Self {
            choices,
            victories: 0,
            columns: Vec::new(),
            slot,
            character,
            record,
            quit: false,
            item_seal: false,
            next_round: NextRound::None,
        })
    }
}

/// Starts the handicap window after a Battle Square victory.
///
/// The outcome controller calls this after it samples the end `flags`. It
/// returns `false`, so that the battle ends, after a defeat, escape, removal or
/// timeout, after a quit, without followers, or when the
/// victory is the eighth. Otherwise it saves the participant's HP and MP to the
/// battle copy of its record, picks a random follower, adds the reel column of
/// the round, holds timers, clears the ended flag from the AI end flags
/// and returns `true`.
pub(crate) fn start(world: &mut World, root: Entity, flags: &EndFlags) -> Result<bool> {
    if flags.interrupted() {
        return Ok(false);
    }
    let Some(ids) = world
        .get::<ArenaFormations>(root)
        .map(|arena| arena.ids.clone())
    else {
        return Ok(false);
    };
    let Some(character) = world
        .get::<BattleMode>(root)
        .and_then(BattleMode::square)
        .filter(|square| !square.quit)
        .map(|square| square.character)
    else {
        return Ok(false);
    };
    let mut members = world.query::<(&PartyMember, &LiveVitals)>();
    let vitals = members
        .iter(world)
        .find(|(member, _)| member.initial.identity == character)
        .map(|(_, vitals)| (vitals.0.hp, vitals.0.mp));
    {
        let mut mode = world
            .get_mut::<BattleMode>(root)
            .context("battle mode is absent")?;
        let square = mode
            .square_mut()
            .context("Battle Square state disappeared")?;
        if let Some((hp, mp)) = vitals {
            square.record.hp_current = u16::try_from(hp).unwrap_or(u16::MAX);
            square.record.mp_current = mp;
        }
        square.victories = square.victories.saturating_add(1);
        // Seven handicap draws separate eight battles; the eighth victory ends the battle.
        if usize::from(square.victories) > HANDICAP_ROUNDS {
            return Ok(false);
        }
        let round = square.columns.len();
        let candidates = [0, 1, 2].map(|candidate| {
            square
                .choices
                .get(candidate)
                .and_then(|rounds| rounds.get(round))
                .cloned()
                .unwrap_or(HandicapChoice { points: 0, icon: 0 })
        });
        square.columns.push(ReelColumn {
            candidates,
            counter: 0,
            stopped: false,
        });
    }
    let next = {
        let mut random = world
            .get_mut::<BattleRandom>(root)
            .context("battle random stream is absent")?;
        let index = random.rng.random_range(0..ids.len());
        ids.get(index)
            .cloned()
            .context("Battle Square follower is absent")?
    };
    let mut flags = EndFlags::read(world, root)?;
    flags.ended = false;
    flags.write(world, root)?;
    world
        .get_mut::<TimerHolds>(root)
        .context("battle timer holds are absent")?
        .phase
        .square = true;
    menu::close(world, root);
    info!(
        "Battle Square round continues toward formation {}",
        next.value
    );
    world.entity_mut(root).insert(SquareRound {
        next,
        window: SquareWindow::Greeting,
        frame: 0,
    });
    Ok(true)
}

/// Advances window 28 in [`FixedUpdate`] by two 60 Hz menu updates per fixed tick.
///
/// Each update advances the text palette frame and, while the reel spins, the
/// reel counters and the stop delay. Both also advance during pause, as in the
/// original. A held Switch button holds the reel counters and the stop delay.
pub(crate) fn advance(
    input: Option<Res<FixedPlayerInput>>,
    mut roots: Query<(&mut SquareRound, &mut BattleMode)>,
) {
    // The reel advances while window 28 draws; Switch hides the window.
    let switch = input.is_some_and(|input| input.is_held(InputButton::Switch));
    for (mut round, mut mode) in &mut roots {
        let Some(square) = mode.square_mut() else {
            continue;
        };
        if let SquareWindow::Spinning(cadence) = &mut round.window {
            // The tick records the drawn counters before the columns advance.
            cadence.mark(square.columns.iter().map(|column| column.counter));
        }
        for _ in 0..2 {
            round.frame = round.frame.wrapping_add(1);
            if switch {
                continue;
            }
            if let SquareWindow::Spinning(cadence) = &mut round.window {
                cadence.advance();
                for column in &mut square.columns {
                    column.advance();
                }
            }
        }
    }
}

/// Applies window 28 input from the per-frame input in [`Update`].
///
/// Runs in the menu input set; pause ignores the input.
pub(crate) fn input(world: &mut World) {
    let request = world.get_resource::<PlayerInput>().and_then(|input| {
        action(|button| input.was_pressed(button))
            .map(|action| (action, input.is_held(InputButton::Switch)))
    });
    if let Some((action, switch)) = request {
        step(world, &action, switch);
    }
}

/// Applies window 28 input from the fixed-tick input for the inspector.
#[cfg(feature = "dev-tools")]
pub(crate) fn input_fixed(world: &mut World) {
    let request = world.get_resource::<FixedPlayerInput>().and_then(|input| {
        action(|button| input.was_pressed(button))
            .map(|action| (action, input.is_held(InputButton::Switch)))
    });
    if let Some((action, switch)) = request {
        step(world, &action, switch);
    }
}

/// Maps button edges to a window 28 request.
fn action(pressed: impl Fn(InputButton) -> bool) -> Option<SquareAction> {
    if pressed(InputButton::Ok) {
        Some(SquareAction::Confirm)
    } else if pressed(InputButton::Left) || pressed(InputButton::Right) {
        Some(SquareAction::Toggle)
    } else {
        None
    }
}

/// Applies a request to window 28 and runs the decision it makes.
///
/// A held `switch` blocks only the column stop; the other steps take the
/// request.
fn step(world: &mut World, action: &SquareAction, switch: bool) {
    let mut roots = world.query::<(Entity, &mut SquareRound, &mut BattleMode, &TimerHolds)>();
    let Ok((root, mut round, mode, holds)) = roots.single_mut(world) else {
        return;
    };
    let Some(square) = mode.into_inner().square_mut() else {
        return;
    };
    if holds.paused {
        return;
    }
    let mut sound = None;
    let mut decision = None;
    let mut won = None;
    let next = match (&mut round.window, action) {
        (SquareWindow::Greeting, SquareAction::Confirm) => {
            // The choice shows the battles won so far: the round count plus one.
            won = Some(square.columns.len());
            Some(SquareWindow::Choice { quit: false })
        }
        (SquareWindow::Choice { quit }, SquareAction::Toggle) => {
            *quit = !*quit;
            None
        }
        (SquareWindow::Choice { quit: true }, SquareAction::Confirm) => {
            decision = Some(Decision::Quit);
            None
        }
        (SquareWindow::Choice { quit: false }, SquareAction::Confirm) => Some(SquareWindow::Prompt),
        (SquareWindow::Prompt, SquareAction::Confirm) => {
            sound = Some(0x1d3);
            Some(SquareWindow::Spinning(ReelCadence::new(
                square.columns.iter().map(|column| column.counter).collect(),
            )))
        }
        (SquareWindow::Spinning(cadence), SquareAction::Confirm) => {
            let ready = cadence.ready();
            match square.columns.last_mut() {
                // A press after the stop shows the result; the stopping press does not.
                Some(column) if column.stopped => Some(SquareWindow::Result),
                Some(column) if ready && !switch => {
                    column.stopped = true;
                    sound = Some(0x1e3);
                    None
                }
                _ => None,
            }
        }
        (SquareWindow::Result, SquareAction::Confirm) => {
            // A continued round stores the battles won before this round.
            won = Some(square.columns.len().saturating_sub(1));
            decision = Some(Decision::Continue);
            None
        }
        _ => None,
    };
    if let Some(next) = next {
        round.window = next;
    }
    // Window 28 sounds play on channel 4 under the scene root.
    if let Some(sound) = sound {
        world.spawn((
            presentation::sound::centered(sound, SoundChannel::Channel4),
            ChildOf(root),
        ));
    }
    if let Some(won) = won {
        if let Some(mut memory) = world.get_resource_mut::<GameMemory>() {
            memory
                .memory
                .set_battle_square_wins(u8::try_from(won).unwrap_or(u8::MAX));
        }
    }
    match decision {
        Some(Decision::Continue) => {
            if let Err(failure) = advance_round(world, root) {
                error!("Battle Square round failed: {failure:#}");
            }
        }
        Some(Decision::Quit) => quit(world, root),
        None => {}
    }
}

/// Applies the next-round effect of the latest handicap when the next formation loads.
///
/// The formation transition calls this after it drops the queued work.
pub(crate) fn next_round(world: &mut World, root: Entity) -> Result<()> {
    handicap::next_round(world, root)
}

/// Applies the landed handicap, adds its points and starts the next formation.
fn advance_round(world: &mut World, root: Entity) -> Result<()> {
    let round = world
        .entity_mut(root)
        .take::<SquareRound>()
        .context("Battle Square round disappeared")?;
    let points = world
        .get::<BattleMode>(root)
        .and_then(BattleMode::square)
        .and_then(|square| square.columns.last())
        .map(|column| column.landed().points)
        .context("Battle Square has no drawn handicap")?;
    if let Some(mut memory) = world.get_resource_mut::<GameMemory>() {
        let memory = &mut memory.memory;
        // The total wraps like the original four-byte addition.
        let total = memory.battle_square_points().wrapping_add(points);
        memory.set_battle_square_points(total);
    }
    if let Err(failure) = handicap::apply(world, root) {
        error!("Battle Square handicap failed: {failure:#}");
    }
    // The formation transition takes over the hold in the same call.
    if let Some(mut holds) = world.get_mut::<TimerHolds>(root) {
        holds.phase.square = false;
    }
    wave::begin(world, root, round.next)
}

/// Ends the rounds: the battle ends with the escape end flag.
///
/// The flag stays an escape because [`BattleSquare::quit`] is set. Timers stay
/// held until the ending takes over.
fn quit(world: &mut World, root: Entity) {
    world.entity_mut(root).remove::<SquareRound>();
    if let Some(square) = world
        .get_mut::<BattleMode>(root)
        .and_then(|mode| mode.into_inner().square_mut())
    {
        square.quit = true;
    }
    let quit = EndFlags::read(world, root).and_then(|mut flags| {
        flags.escape = true;
        flags.write(world, root)
    });
    if let Err(failure) = quit {
        error!("Battle Square quit failed: {failure:#}");
    }
}
