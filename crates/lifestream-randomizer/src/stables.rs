//! Places the received progressive chocobos in the stables.
//!
//! The field patch of the stables (`frcyo`) does the work that needs the
//! original scripts; this module keeps the save state around it:
//!
//! | Step | Owner |
//! | --- | --- |
//! | A Progressive Chocobo counts in [`SaveState::owned`] | item grant |
//! | Queries from [`FIRST_CHOCOBO_QUERY`] tell which colors wait for a stable | this module |
//! | The patch places them through the original stat routine and signals each | `frcyo` patch |
//! | [`SaveState::placed_chocobos`] counts the placed chocobos | this module |
//! | Caught chocobos run off on dismount instead of going to the farm | this module |
//!
//! The copies give the colors in a fixed order: green, blue, black, gold.
//! Breeding is closed, so no stable chocobo leaves.

use crate::session::RandomizerSession;
use crate::SAVE_SECTION;

use bevy::prelude::{DetectChangesMut, MessageReader, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_field::vm::FieldScriptSignal;
use lifestream_randomizer_logic::definition::{Definition, Effect, STABLE_SIGNAL_BASE};
use lifestream_randomizer_logic::save::SaveState;
use lifestream_state::{BankId, FF7Memory};
use lifestream_vm_world::CaughtChocobo;
use lifestream_worldmap::WorldChocoboCatch;
use log::{error, info};

/// Query of the green chocobo; the queries of the blue, black and gold
/// chocobos follow. The answer is the color (1 green, 2 blue, 3 black,
/// 4 gold) while the chocobo of that color is received and not yet in a
/// stable, else 0.
pub(crate) const FIRST_CHOCOBO_QUERY: u16 = 31;

/// Number of stable chocobo colors, which is also the number of queries.
const COLOR_COUNT: u8 = 4;

/// Number of stables.
const STABLE_COUNT: u8 = 6;

/// Signal of a chocobo that moved into a stable.
const PLACED_SIGNAL: u16 = STABLE_SIGNAL_BASE + 1;

/// Rents all stables, as the first rent of the original does: the stable
/// count and the empty name area of the six stables.
pub(crate) fn rent_stables(memory: &mut FF7Memory) {
    memory.write_u8(&BankId::Bank2U8, 88, STABLE_COUNT);
    // Names are 6 bytes per stable from bank4[32]; 0xFF marks an empty name.
    memory.write_bank_slice(&BankId::Bank4U8, 32, &[0xFF; 36]);
}

/// Keeps caught chocobos out of the farm while a session exists.
///
/// Runs every frame in `Last`, after the session follows the memory and before
/// the world map accepts an arrival. Only the chocobo items fill the stables, so the stable
/// chocobos stay in the logic: a chocobo caught in battle can be ridden and
/// stays on the map when the player dismounts it, so the player is never
/// stranded. A stable chocobo out on the map removes it.
pub(crate) fn sync_chocobo_catch(
    session: Option<Res<RandomizerSession>>,
    catch: Option<ResMut<WorldChocoboCatch>>,
) {
    if let Some(mut catch) = catch {
        let caught = match session {
            Some(_) => CaughtChocobo::Kept,
            None => CaughtChocobo::FarmTransfer,
        };
        catch.set_if_neq(WorldChocoboCatch { caught });
    }
}

/// Returns the number of received progressive chocobos, at most 4.
fn received(definition: &Definition, state: &SaveState) -> u8 {
    let count: u32 = definition
        .items
        .iter()
        .filter(|item| item.effect == Effect::ProgressiveChocobo)
        .filter_map(|item| state.owned.get(&item.id))
        .sum();
    u8::try_from(count).unwrap_or(u8::MAX).min(COLOR_COUNT)
}

/// Returns the answers of the chocobo queries, by query id.
pub(crate) fn chocobo_answers(
    definition: &Definition,
    state: &SaveState,
) -> impl Iterator<Item = (u16, u8)> {
    let received = received(definition, state);
    let placed = state.placed_chocobos;
    (FIRST_CHOCOBO_QUERY..)
        .zip(1..=COLOR_COUNT)
        .map(move |(query, color)| {
            // Chocobo k of the copies has color k, so the answers do not
            // shift while the patch places the chocobos.
            let waits = color > placed && color <= received;
            (query, if waits { color } else { 0 })
        })
}

/// Records the chocobos that the stables patch placed.
///
/// Runs while a session exists, next to the location signals, which ignore
/// these ids.
pub(crate) fn handle_stable_signals(
    mut signals: MessageReader<FieldScriptSignal>,
    mut session: ResMut<RandomizerSession>,
    mut memory: ResMut<GameMemory>,
) {
    for FieldScriptSignal(signal) in signals.read() {
        if signal.id != PLACED_SIGNAL {
            continue;
        }
        let state = &mut session.state;
        state.placed_chocobos = state.placed_chocobos.saturating_add(1).min(COLOR_COUNT);
        info!(
            "Randomizer chocobo {} moves into a stable",
            state.placed_chocobos
        );
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}
