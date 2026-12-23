//! Starts randomizer games from the main screen.
//!
//! The plugin adds the `RANDOMIZER` variant to the `NEW GAME` row. Confirming
//! it starts a new game with the randomizer start profile:
//!
//! - game moment 1999, kept by the save extension's write guard; a few
//!   fields load with an earlier one ([`field_game_moment`]), and the world
//!   map loads with 1999 again ([`set_world_game_moment`])
//! - disc 3, so the field movies of the late game play from their disc; a
//!   few fields load with an earlier disc ([`field_disc`])
//! - PHS shown while more than one character is available; the world map
//!   and save points enable it as in the original game, and it is enabled
//!   while Save is
//! - the start roster as available characters, the first three as the party
//!   and the first one as its leader, without materia
//! - the randomizer save section with the seed, the options and the placement
//! - the start flags of the definition (`randomizer/data/start.toml`)
//! - all six chocobo stables rented
//! - the area key of the start location, also while its keys are off
//! - the start location that the generation drew
//!
//! The options window ([`crate::options`]) generates the state and starts
//! the game.

use crate::session::{character_id, RandomizerSession};
use crate::stables;
use crate::{RandomizerDefinition, SAVE_SECTION};

use anyhow::{bail, Result};
use bevy::prelude::{MessageWriter, Res, ResMut, Resource};
use lifestream_app::game::GameMemory;
use lifestream_app::scene::FieldSpawn;
use lifestream_field::Field;
use lifestream_formats::CharacterId;
use lifestream_menu::title::{StartNewGame, StartProfile};
use lifestream_randomizer_logic::definition::Preset;
use lifestream_randomizer_logic::save::SaveState;
use lifestream_state::{
    BankId, FF7Memory, MateriaStockIndex, PartyMenuCommand, PartyMenuStatus, ScriptWriteGuard,
};
use log::error;
use std::sync::Arc;

/// Id of the randomizer variant of the `NEW GAME` row.
pub(crate) const RANDOMIZER_VARIANT: u16 = 1;

/// Game moment of a randomizer game, the last one of the original game.
const RANDOMIZER_GAME_MOMENT: u16 = 1999;

/// Disc of a randomizer game, the disc of game moment 1999.
const RANDOMIZER_DISC: u8 = 3;

/// Field id of the Battle Square arena (`clsin2_1`) in `maplist`.
const ARENA_FIELD_ID: u16 = 502;

/// Field id of Dio's museum (`clsin2_2`) in `maplist`.
const DIO_FIELD_ID: u16 = 503;

/// Field id of the altar descent of the Temple of the Ancients (`jtmpin2`)
/// in `maplist`.
const ALTAR_DESCENT_FIELD_ID: u16 = 603;

/// Field id of the entrance of Reactor 5 (`smkin_1`) in `maplist`.
const REACTOR_5_ENTRANCE_FIELD_ID: u16 = 128;

/// Field id of the lower level of Reactor 5 (`smkin_2`) in `maplist`.
const REACTOR_5_LOWER_FIELD_ID: u16 = 129;

/// Field id of the last battlefield (`lastmap`) in `maplist`.
const LAST_BATTLE_FIELD_ID: u16 = 768;

/// Flag that marks Dio's event as complete: all three of his rewards are
/// given. The `clsin2_2` patch sets it.
const DIO_DONE: (u8, u8) = (186, 3);

/// Returns the game moment that a field loads with in randomizer games, so
/// that events which the last game moment turns off run.
///
/// | Field | Game moment | Event |
/// | --- | --- | --- |
/// | `mtcrl_4` | 1000 | The rails of Mt. Corel break under the player (all broken from 1008) |
/// | `mtcrl_8` | 426 | The bird's nest and its fight (off from 427) |
/// | `clsin2_1` from Dio's museum | 580 | Dio's fight in the arena |
/// | `clsin2_2` from the arena | 580 | Dio's rewards after his fight |
/// | `clsin2_2` otherwise, until Dio's event is complete | 570 | Dio and his showcase |
/// | `jtempl` | 604 | The Temple of the Ancients before its collapse (collapsed from 638) |
/// | `jtmpin1` from the altar descent (`jtmpin2`) | 609 | The fall from the altar into the temple |
/// | `kuro_82` | 627 | The mural room with the Red Dragon and the miniature temple, without its cutscene |
/// | `fr_e` | 1568 | The Diamond WEAPON fight after his contact on the world map |
/// | `fship_12` | 1598 | The jump from the Highwind deck that starts the Midgar Raid |
/// | `mrkt4` | 300 | Wall Market with the cable of the wire climb up to Sector 0 and without the kids and scenes of disc 1 |
/// | `blin59` to `blin70_4`, `eleout`, `blinele` | 285 | The Shinra Building of disc 1 without its scenes: the key card givers show, and the doors and elevator stops obey the access level. The 67th floor after the escape of Jenova (`blin671b`, `blin673b`) keeps the randomizer moment |
/// | `elevtr1` from Reactor 5 (`smkin_1`, `smkin_2`) | 1999 | The elevator of Reactor 5, which leads to `smkin_1` and `smkin_2` from moment 33 |
/// | `nrthmk`, `nmkin_1` to `nmkin_5`, `elevtr1` otherwise | 14 | Mako Reactor 1 during the bombing mission: no scenes, the elevator goes to the reactor and the explosion of the bridge does not play |
/// | `md8_1` | 36 | Sector 8 after the escape from the reactor, burning, without the briefing of moment 33 |
/// | `md8brdg` | 39 | The soldiers corner Cloud on the Sector 8 bridge |
/// | `las4_0` after the last battle (`lastmap`) | 1999 | The ending |
/// | `las4_0` otherwise | 1998 | The bottom of the Northern Cave before the final descent; at 1999 the field plays the ending |
/// | `colne_1` | 192 | The courtyard of Don Corneo's mansion, where the costume dresses Cloud |
/// | every other field | 1999 | |
fn field_game_moment(memory: &FF7Memory, field: &str) -> u16 {
    let previous = memory.last_field_id();
    let dio_done = memory.read_u8(&BankId::Bank5U8, DIO_DONE.0) & (1 << DIO_DONE.1) != 0;
    match field {
        "mtcrl_4" => 1000,
        "mtcrl_8" => 426,
        "clsin2_1" if previous == DIO_FIELD_ID => 580,
        "clsin2_2" if !dio_done && previous == ARENA_FIELD_ID => 580,
        "clsin2_2" if !dio_done => 570,
        "jtempl" => 604,
        "jtmpin1" if previous == ALTAR_DESCENT_FIELD_ID => 609,
        "kuro_82" => 627,
        "fr_e" => 1568,
        "fship_12" => 1598,
        "mrkt4" => 300,
        "colne_1" => 192,
        "las4_0" if previous == LAST_BATTLE_FIELD_ID => RANDOMIZER_GAME_MOMENT,
        "las4_0" => 1998,
        "elevtr1"
            if previous == REACTOR_5_ENTRANCE_FIELD_ID || previous == REACTOR_5_LOWER_FIELD_ID =>
        {
            RANDOMIZER_GAME_MOMENT
        }
        "nrthmk" | "nmkin_1" | "nmkin_2" | "nmkin_3" | "nmkin_4" | "nmkin_5" | "elevtr1" => 14,
        "md8_1" => 36,
        "md8brdg" => 39,
        "blin59" | "blin60_1" | "blin60_2" | "blin61" | "blin62_1" | "blin62_2" | "blin62_3"
        | "blin63_1" | "blin63_t" | "blin64" | "blin65_1" | "blin65_2" | "blin66_1"
        | "blin66_2" | "blin66_3" | "blin66_4" | "blin66_5" | "blin66_6" | "blin67_2"
        | "blin68_1" | "blin68_2" | "blin69_1" | "blin70_1" | "blin70_2" | "blin70_3"
        | "blin70_4" | "eleout" | "blinele" => 285,
        _ => RANDOMIZER_GAME_MOMENT,
    }
}

/// Returns the disc that a field loads with in randomizer games, so that its
/// movies play from the disc of the field.
///
/// Movie ids from `0x14` select a movie of the current disc, and disc 3 has
/// only ids `0x14` through `0x1D`.
///
/// | Field | Disc | Movies |
/// | --- | --- | --- |
/// | `southmk2` | 1 | 25 `smk.avi`, the bridge after Air Buster; 26 `southmk.avi`, the explosion of Reactor 5 |
/// | `mtcrl_3`, `mtcrl_4` | 1 | The movies of Mt. Corel, such as 39 `mtcrl.avi` of the rails that break under the player |
/// | `blin2_i` | 1 | 52, the Shinra advertisement on the TV of the Shinra Building shop |
/// | every other field | 3 | |
fn field_disc(field: &str) -> u8 {
    match field {
        "southmk2" | "mtcrl_3" | "mtcrl_4" | "md8brdg" | "blin2_i" => 1,
        _ => RANDOMIZER_DISC,
    }
}

/// Number of party materia stock positions.
const MATERIA_STOCK_SIZE: usize = 200;

/// Lists the characters with a savemap record.
const RECORD_CHARACTERS: [CharacterId; 9] = [
    CharacterId::Cloud,
    CharacterId::Barret,
    CharacterId::Tifa,
    CharacterId::Aeris,
    CharacterId::RedXIII,
    CharacterId::Yuffie,
    CharacterId::CaitSith,
    CharacterId::Vincent,
    CharacterId::Cid,
];

/// Returns the 8-bit bank selector of field bank 1 to 5.
pub(crate) fn bank_id(bank: u8) -> Result<BankId> {
    Ok(match bank {
        1 => BankId::Bank1U8,
        2 => BankId::Bank2U8,
        3 => BankId::Bank3U8,
        4 => BankId::Bank4U8,
        5 => BankId::Bank5U8,
        _ => bail!("field bank {bank} does not exist"),
    })
}

/// Changes the initial memory into the start state of a randomizer game.
fn prepare(memory: &mut FF7Memory, presets: &[Preset], state: &SaveState) -> Result<()> {
    for preset in presets {
        let bank = bank_id(preset.bank)?;
        let value = memory.read_u8(&bank, preset.address);
        memory.write_u8(&bank, preset.address, value | (1 << preset.bit));
    }
    memory.set_game_moment(RANDOMIZER_GAME_MOMENT);
    memory.set_disk(RANDOMIZER_DISC);
    stables::rent_stables(memory);
    memory.extension.write_guard = ScriptWriteGuard::game_moment();
    sync_phs(memory);

    for character in RECORD_CHARACTERS {
        memory.remove_all_equipped_materia(&character);
    }
    for index in (0..MATERIA_STOCK_SIZE).filter_map(MateriaStockIndex::new) {
        memory.discard_materia(&index);
    }
    for character in &RECORD_CHARACTERS {
        memory.set_character_available(character, false);
        memory.set_character_locked(character, false);
    }
    // The start roster is available at once; the first three members form
    // the party, and the first one leads. Their join levels, limits and
    // equipment follow on the first frame of the game, when the catalogs exist.
    let roster: Vec<CharacterId> = state.roster.iter().map(character_id).collect();
    for character in &roster {
        memory.set_character_available(character, true);
    }
    let member = |index: usize| roster.get(index).copied().unwrap_or(CharacterId::None);
    memory.set_phs_party([member(0), member(1), member(2)]);

    memory.set_save_section(SAVE_SECTION, state)
}

/// Replaces the start field and position of randomizer games.
///
/// Development tools insert it, so that scene tests start next to the
/// locations they check. The start state is otherwise unchanged.
#[derive(Resource, Debug, Clone)]
pub struct RandomizerStartOverride {
    /// Start field archive name.
    pub field: String,
    /// Start position in the field.
    pub spawn: FieldSpawn,
}

/// Starts a randomizer game with the generated state.
///
/// The development start override replaces the start position.
pub(crate) fn start_game(
    starts: &mut MessageWriter<StartNewGame>,
    start_override: Option<&RandomizerStartOverride>,
    definition: &RandomizerDefinition,
    state: SaveState,
) {
    let (field, spawn) = match start_override {
        Some(start) => (start.field.clone(), start.spawn),
        None => {
            let Some(start) = definition
                .0
                .start_locations
                .iter()
                .find(|start| start.key == state.start)
            else {
                error!("Randomizer start location {:?} does not exist", state.start);
                return;
            };
            (
                start.field.clone(),
                FieldSpawn {
                    x: start.x,
                    y: start.y,
                    walkmesh: start.triangle,
                    direction: start.facing,
                },
            )
        }
    };
    let definition = definition.0.clone();
    let mut state = state;
    // The keys of the open areas are owned from the start; Archipelago also
    // sends them as starting items, which only adds to the counts.
    for item in &definition.items {
        if state.open_keys.contains(&item.key) {
            state.owned.insert(item.id, 1);
        }
    }
    starts.write(StartNewGame(StartProfile {
        memory: Some(Arc::new(move |memory| {
            prepare(memory, &definition.presets, &state)
        })),
        field,
        spawn: Some(spawn),
    }));
}

/// Sets the game moment ([`field_game_moment`]) and the disc
/// ([`field_disc`]) of the loading field.
///
/// Runs on entering `FieldPhase::Load` before the field VM starts, so the
/// scripts of the field read the value; the previous field id already names
/// the field the player came from. The write bypasses the write guard of the
/// game moment, which keeps scripts from changing it. A save inside one of
/// these fields stores its values; the next field load sets them again.
///
/// A session of replaced memory does not count: New Game after the end of a
/// randomizer game loads its first field before
/// [`sync_session`](crate::session::sync_session) removes the
/// session.
pub(crate) fn set_field_game_moment(
    session: Option<Res<RandomizerSession>>,
    field: Res<Field>,
    mut memory: ResMut<GameMemory>,
) {
    if !session.is_some_and(|session| session.replacements == memory.replacements) {
        return;
    }
    let moment = field_game_moment(&memory.memory, &field.fld.name);
    if memory.memory.game_moment() != moment {
        memory.memory.set_game_moment(moment);
    }
    let disc = field_disc(&field.fld.name);
    if memory.memory.get_disk() != disc {
        memory.memory.set_disk(disc);
    }
}

/// Sets the game moment and disc of a randomizer game when the world map loads.
///
/// Runs when `WorldPhase::Load` begins, before the world resources and init
/// scripts read the moment. Some fields load with an earlier moment
/// ([`field_game_moment`]), such as the Temple of the Ancients (604) or the
/// deck of the Highwind (1598); without the reset the world map would keep
/// it and select the terrain, the crater barrier and the town entrances of
/// that moment.
pub(crate) fn set_world_game_moment(
    session: Option<Res<RandomizerSession>>,
    mut memory: ResMut<GameMemory>,
) {
    if !session.is_some_and(|session| session.replacements == memory.replacements) {
        return;
    }
    if memory.memory.game_moment() != RANDOMIZER_GAME_MOMENT {
        memory.memory.set_game_moment(RANDOMIZER_GAME_MOMENT);
    }
    if memory.memory.get_disk() != RANDOMIZER_DISC {
        memory.memory.set_disk(RANDOMIZER_DISC);
    }
}

/// Shows the PHS command while more than one character is available, so that
/// the player can choose the leader; hides it otherwise.
///
/// The original game shows it from the cargo ship on. Whether it can be used
/// follows the original rules: the world map and save points enable it. The
/// save points of the fields before the cargo ship enable only Save, so PHS
/// is also enabled while Save is.
fn sync_phs(memory: &mut FF7Memory) {
    let available = memory.available_characters().count();
    memory.set_menu_command_visible(&PartyMenuCommand::Phs, available > 1);
    if memory.menu_status(&PartyMenuCommand::Save) == PartyMenuStatus::Enabled
        && memory.menu_status(&PartyMenuCommand::Phs) == PartyMenuStatus::Disabled
    {
        memory.set_menu_command_enabled(&PartyMenuCommand::Phs, true);
    }
}

/// Keeps the PHS command visible while more than one character is available.
///
/// Runs every frame while a session exists; characters join through
/// received items at any time.
pub(crate) fn sync_phs_visibility(mut memory: ResMut<GameMemory>) {
    sync_phs(&mut memory.memory);
}
