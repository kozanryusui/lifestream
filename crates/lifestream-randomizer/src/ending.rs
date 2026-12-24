//! Ends randomizer games: the goal, the credits skip and the statistics.
//!
//! - **Holy, Weapon Hunt and Item Collection goals:** in the field or on the
//!   world map, the condition of the goal starts the ending credits once and
//!   reports the goal ([`GoalReached`]):
//!
//!   | Goal | Condition |
//!   | --- | --- |
//!   | Holy | The needed Holy Materia fragments are owned |
//!   | Weapon Hunt | The selected WEAPONs are defeated: Emerald `Bank1U8[123]` bit 4, Ruby bit 3 |
//!   | Item Collection | The checked locations reach the selected share of the locations ([`checks_needed`]) |
//! - **Sephiroth goal:** with `goal` set to Sephiroth, the start of the
//!   credits reports the goal. The field script of `las4_0` starts them after
//!   the last battle (formation 925). That battle ends as an escape, because
//!   the AI of Sephiroth sets the removal end flag; a defeat leads to the game
//!   over screen.
//! - **Skip:** Cancel may skip the credits of randomizer games
//!   ([`CreditsSkip`]).
//! - **Statistics:** when the credits end, an option list shows the checks,
//!   the items from other worlds (Archipelago games), the play time, the
//!   battles and the levels of the game. Its "Not found" row lists the
//!   unchecked locations with their items; OK on one of them shows its logic
//!   chain ([`chain`]), the checks that lead to it, and last the location
//!   with its item. A boss that the boss shuffle moved shows its site first
//!   and itself second, such as `Boss at Bottomswell: Jenova-BIRTH`. Cancel
//!   returns to the previous list. Cancel on the statistics asks "Return to
//!   title screen?" in a dialog above them; Yes closes the window over the
//!   title, No and Cancel return. The lists open above the statistics, so the statistics
//!   stay on screen in between.

use crate::archipelago::GoalReached;
use crate::goal::{owned_items, session_options};
use crate::session::{character_id, RandomizerSession};
use crate::{RandomizerDefinition, SAVE_SECTION};

use bevy::prelude::{DetectChangesMut, MessageReader, MessageWriter, Res, ResMut, State};
use lifestream_app::game::GameMemory;
use lifestream_app::scene::{Scene, SceneRequest, SceneStack};
use lifestream_credits::{CreditsFinished, CreditsSkip};
use lifestream_menu::option_list::{
    CloseOptionList, OpenOptionList, OptionList, OptionListCancel, OptionListEvent,
    OptionListEventKind, OptionListLayout, OptionListPage, OptionListRow, OptionListValue,
    PushOptionList,
};
use lifestream_randomizer_logic::chain::chain;
use lifestream_randomizer_logic::definition::{Character, Definition};
use lifestream_randomizer_logic::generate::start_items;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::{checks_needed, SaveState};
use lifestream_state::BankId;
use log::{error, info};
use std::collections::HashMap;
use std::iter;

/// Owner id of the statistics window.
const STATISTICS_OWNER: u16 = 4;
/// Owner id of the list of the unchecked locations.
const NOT_FOUND_OWNER: u16 = 6;
/// Owner id of the confirmation before the statistics close.
const CONFIRM_OWNER: u16 = 7;
/// Owner id of the logic chain of an unchecked location.
const CHAIN_OWNER: u16 = 11;
/// Row key prefix of the unchecked locations, followed by the location id.
const CHAIN_ROW: &str = "chain:";
/// Row key of the statistics row that opens the unchecked locations.
const NOT_FOUND_ROW: &str = "not_found";
/// Row key of the confirmation answer that closes the statistics.
const YES_ROW: &str = "yes";

/// Allows the credits skip while a randomizer game runs.
pub(crate) fn sync_credits_skip(
    session: Option<Res<RandomizerSession>>,
    mut skip: ResMut<CreditsSkip>,
) {
    skip.set_if_neq(CreditsSkip {
        allowed: session.is_some(),
    });
}

/// Byte of the WEAPON defeat flags in bank 1.
pub(crate) const WEAPON_FLAGS: u8 = 123;
/// Bit of [`WEAPON_FLAGS`] that Ultimate WEAPON's defeat sets.
pub(crate) const ULTIMATE_DEFEATED: u8 = 1 << 0;
/// Bit of [`WEAPON_FLAGS`] that starts the last fight with Ultimate WEAPON.
/// Its battle script sets it at 20000 HP or less, the randomizer after the first fight.
pub(crate) const ULTIMATE_LAST_FIGHT: u8 = 1 << 2;
/// Bit of [`WEAPON_FLAGS`] that Emerald WEAPON's defeat sets.
pub(crate) const EMERALD_DEFEATED: u8 = 1 << 4;
/// Bit of [`WEAPON_FLAGS`] that Ruby WEAPON's defeat sets.
pub(crate) const RUBY_DEFEATED: u8 = 1 << 3;

/// Starts the credits once when the Holy, Weapon Hunt or Item Collection
/// goal is met in the field or on the world map.
pub(crate) fn finish_field_goal(
    mut session: ResMut<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    stack: Res<State<SceneStack>>,
    mut memory: ResMut<GameMemory>,
    mut goals: MessageWriter<GoalReached>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    if session.state.goal_reached || !matches!(stack.get().active, Scene::Field | Scene::World) {
        return;
    }
    let text = |key: &str| match session.state.option(&definition.0, key) {
        Some(OptionValue::Text(value)) => value,
        _ => String::new(),
    };
    let number = |key: &str| match session.state.option(&definition.0, key) {
        Some(OptionValue::Integer(value)) => u32::try_from(value).unwrap_or(0),
        _ => 0,
    };
    let reached = match text("goal").as_str() {
        "holy" => {
            let owned = owned_items(&definition.0, &session, &memory.memory)
                .get("holy_fragment")
                .copied()
                .unwrap_or(0);
            owned >= number("holy_needed")
        }
        "weapon_hunt" => {
            let flags = memory.memory.read_u8(&BankId::Bank1U8, WEAPON_FLAGS);
            let needed = match text("weapon_hunt_target").as_str() {
                "emerald" => EMERALD_DEFEATED,
                "ruby" => RUBY_DEFEATED,
                _ => EMERALD_DEFEATED | RUBY_DEFEATED,
            };
            flags & needed == needed
        }
        "item_collection" => {
            let (checked, total) = session.state.check_counts();
            checked >= checks_needed(total, number("item_collection_percent"))
        }
        _ => false,
    };
    if !reached {
        return;
    }
    info!("Randomizer goal {} reached", text("goal"));
    session.state.goal_reached = true;
    if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
        error!("Randomizer save section: {failure:#}");
    }
    goals.write(GoalReached);
    scenes.write(SceneRequest::Goto(Scene::Credits));
}

/// Reports the Sephiroth goal once when the credits start.
///
/// The field script of `las4_0` starts the credits after the last battle
/// and goes on to the ending as in the original; this system only marks the
/// goal and tells the Archipelago session. The other goals start the
/// credits too, but those games have another `goal` value.
pub(crate) fn finish_sephiroth_goal(
    mut session: ResMut<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    stack: Res<State<SceneStack>>,
    mut memory: ResMut<GameMemory>,
    mut goals: MessageWriter<GoalReached>,
) {
    if session.state.goal_reached
        || stack.get().active != Scene::Credits
        || session.state.option(&definition.0, "goal")
            != Some(OptionValue::Text("sephiroth".into()))
    {
        return;
    }
    info!("Randomizer Sephiroth goal reached");
    session.state.goal_reached = true;
    if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
        error!("Randomizer save section: {failure:#}");
    }
    goals.write(GoalReached);
}

/// Returns the display name of a character.
fn character_name(character: &Character) -> &'static str {
    match character {
        Character::Cloud => "Cloud",
        Character::Barret => "Barret",
        Character::Tifa => "Tifa",
        Character::Aerith => "Aerith",
        Character::RedXiii => "Red XIII",
        Character::Yuffie => "Yuffie",
        Character::CaitSith => "Cait Sith",
        Character::Vincent => "Vincent",
        Character::Cid => "Cid",
        Character::Sephiroth => "Sephiroth",
    }
}

/// Returns a row that shows a value.
fn value_row(label: &str, value: String) -> OptionListRow {
    OptionListRow {
        key: String::new(),
        label: label.to_string(),
        help: String::new(),
        hidden: false,
        indent: 0,
        value: OptionListValue::Choice {
            values: vec![value],
            selected: 0,
        },
    }
}

/// Returns an action row.
fn action_row(key: &str, label: &str, help: &str) -> OptionListRow {
    OptionListRow::new(key, label, help, OptionListValue::Action)
}

/// Returns the statistics window of the session.
fn statistics_list(
    definition: &Definition,
    session: &RandomizerSession,
    memory: &GameMemory,
) -> OptionList {
    let state = &session.state;
    let filled: Vec<u32> = definition
        .locations
        .iter()
        .map(|location| location.id)
        .filter(|id| state.is_filled(*id))
        .collect();
    let checked = filled
        .iter()
        .filter(|id| state.checked.contains(id))
        .count();
    let seconds = memory.memory.total_seconds_played();
    let game = match &state.remote {
        Some(remote) => value_row("Archipelago slot", remote.slot.clone()),
        None => value_row("Seed", state.seed.to_string()),
    };
    let mut rows = vec![
        game,
        value_row("Checks", format!("{checked}/{}", filled.len())),
        value_row(
            "Play time",
            format!(
                "{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            ),
        ),
        value_row("Battles won", state.battles_won.to_string()),
        value_row("Escapes", memory.memory.battle_escape_count().to_string()),
    ];
    // Only Archipelago games receive items from other worlds.
    if state.remote.is_some() {
        rows.insert(2, value_row("Items received", state.received.to_string()));
    }
    for character in iter::once(Character::Cloud)
        .chain(Character::OTHERS)
        .chain(iter::once(Character::Sephiroth))
    {
        let id = character_id(&character);
        if !memory.memory.is_character_available(&id) {
            continue;
        }
        if let Some(record) = memory.memory.character_record(&id) {
            rows.push(value_row(
                character_name(&character),
                format!("Level {}", record.level),
            ));
        }
    }
    rows.push(action_row(
        NOT_FOUND_ROW,
        "Not found",
        "Lists the locations not checked and their items.",
    ));
    OptionList {
        owner: STATISTICS_OWNER,
        title: "Statistics".to_string(),
        pages: vec![OptionListPage {
            name: "Game".to_string(),
            rows,
        }],
        page: 0,
        row: 0,
        layout: OptionListLayout::Screen,
        // Cancel asks before the statistics close.
        cancel: OptionListCancel::Report,
    }
}

/// Returns the list of the unchecked locations with their items; items of
/// other worlds name their player.
fn not_found_list(definition: &Definition, session: &RandomizerSession) -> OptionList {
    let state = &session.state;
    let rows: Vec<OptionListRow> = definition
        .locations
        .iter()
        .filter(|location| state.is_filled(location.id) && !state.checked.contains(&location.id))
        .filter_map(|location| {
            let item = placed_item(definition, state, location.id)?;
            Some(OptionListRow::new(
                &format!("{CHAIN_ROW}{}", location.id),
                &location_label(definition, state, location.id),
                "Shows the checks that lead to this location.",
                OptionListValue::Detail(item),
            ))
        })
        .collect();
    OptionList {
        owner: NOT_FOUND_OWNER,
        title: "Not found".to_string(),
        pages: vec![OptionListPage {
            name: "Locations".to_string(),
            rows: if rows.is_empty() {
                vec![value_row("Every location", "Checked".to_string())]
            } else {
                rows
            },
        }],
        page: 0,
        row: 0,
        layout: OptionListLayout::Screen,
        cancel: OptionListCancel::Close,
    }
}

/// Returns the name of an item of the definition.
fn item_name(definition: &Definition, item: u32) -> String {
    definition
        .items
        .iter()
        .find(|candidate| candidate.id == item)
        .map_or_else(|| format!("Item {item}"), |item| item.name.clone())
}

/// Returns the display name of a location. A boss that the boss shuffle
/// moved names its site first and itself second, such as
/// `Boss at Bottomswell: Jenova-BIRTH`; the site is the place of the fight.
fn location_label(definition: &Definition, state: &SaveState, id: u32) -> String {
    let find = |id: u32| {
        definition
            .locations
            .iter()
            .find(|location| location.id == id)
    };
    let Some(location) = find(id) else {
        return format!("Location {id}");
    };
    let site = state
        .boss_map
        .iter()
        .find(|(site, boss)| **boss == id && **site != id)
        .and_then(|(site, _)| find(*site));
    match site {
        Some(site) => format!("Boss at {}: {}", site.short_name(), location.short_name()),
        None => location.name.clone(),
    }
}

/// Returns the name of the item at a location; items of other worlds name
/// their player.
fn placed_item(definition: &Definition, state: &SaveState, id: u32) -> Option<String> {
    match state.placement.get(&id) {
        Some(item) => Some(item_name(definition, *item)),
        None => {
            let remote = state.remote.as_ref()?.items.get(&id)?;
            Some(format!("{} ({})", remote.name, remote.player))
        }
    }
}

/// Returns the logic chain of a location: the checks that lead to it in
/// playthrough order, then the location itself with its item.
///
/// Items from other worlds of an Archipelago game count as received from the
/// start: owned progression items that no start item or checked location of
/// this world explains.
fn chain_list(
    definition: &Definition,
    session: &RandomizerSession,
    memory: &GameMemory,
    target: u32,
) -> OptionList {
    let state = &session.state;
    let name = location_label(definition, state, target);
    let mut rows = match Logic::new(definition) {
        Ok(logic) => {
            let logic = logic
                .with_bosses(&state.boss_map)
                .with_formations(&state.formation_map)
                .with_entrances(&state.entrance_map);
            let options = session_options(&logic, session);
            let start = start_items(&logic, &options, &state.roster, &state.open_keys);
            let mut received = HashMap::new();
            if state.remote.is_some() {
                let mut explained = start.clone();
                for (location, item) in &state.placement {
                    if state.checked.contains(location) {
                        if let Some(item) = definition.items.iter().find(|i| i.id == *item) {
                            *explained.entry(item.key.as_str()).or_insert(0) += 1;
                        }
                    }
                }
                for (key, count) in owned_items(definition, session, &memory.memory) {
                    let rest = count.saturating_sub(explained.get(key).copied().unwrap_or(0));
                    if rest > 0 {
                        received.insert(key, rest);
                    }
                }
            }
            match chain(
                &logic,
                &options,
                &start,
                &received,
                &state.placement,
                target,
            ) {
                Some(steps) if steps.is_empty() => {
                    vec![value_row("Reachable", "from the start".to_string())]
                }
                Some(steps) => steps
                    .into_iter()
                    .map(|step| {
                        let label = step.location.map_or_else(
                            || "Received".to_string(),
                            |location| location_label(definition, state, location),
                        );
                        value_row(&label, item_name(definition, step.item))
                    })
                    .collect(),
                None => vec![value_row("Not in logic", "-".to_string())],
            }
        }
        Err(error) => {
            error!("Randomizer logic for the chain of location {target} failed: {error:#}");
            vec![value_row("Logic", "unavailable".to_string())]
        }
    };
    // The checked location closes the chain.
    if let Some(item) = placed_item(definition, state, target) {
        rows.push(value_row(&name, item));
    }
    OptionList {
        owner: CHAIN_OWNER,
        title: "Logic".to_string(),
        pages: vec![OptionListPage { name, rows }],
        page: 0,
        row: 0,
        layout: OptionListLayout::Screen,
        cancel: OptionListCancel::Close,
    }
}

/// Returns the confirmation before the statistics close.
fn confirm_list() -> OptionList {
    OptionList {
        owner: CONFIRM_OWNER,
        title: "Statistics".to_string(),
        pages: vec![OptionListPage {
            name: "Return to title screen?".to_string(),
            rows: vec![action_row(YES_ROW, "Yes", ""), action_row("no", "No", "")],
        }],
        page: 0,
        // The cursor starts on No, so a stray OK keeps the statistics.
        row: 1,
        layout: OptionListLayout::Dialog,
        cancel: OptionListCancel::Close,
    }
}

/// Opens the statistics window when the credits of a randomizer game end,
/// and opens the unchecked locations, their logic chains and the
/// confirmation above it.
pub(crate) fn show_statistics(
    mut finished: MessageReader<CreditsFinished>,
    mut events: MessageReader<OptionListEvent>,
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    memory: Res<GameMemory>,
    mut lists: MessageWriter<OpenOptionList>,
    mut pushes: MessageWriter<PushOptionList>,
    mut closes: MessageWriter<CloseOptionList>,
) {
    let Some(session) = session else {
        return;
    };
    let statistics = || statistics_list(&definition.0, &session, &memory);
    if finished.read().count() > 0 {
        lists.write(OpenOptionList(statistics()));
    }
    // Cancel on the pushed lists returns to the statistics by itself.
    for event in events.read() {
        let activated = event.kind == OptionListEventKind::Activated;
        match event.owner {
            STATISTICS_OWNER if activated && event.key == NOT_FOUND_ROW => {
                pushes.write(PushOptionList(not_found_list(&definition.0, &session)));
            }
            NOT_FOUND_OWNER if activated => {
                if let Some(target) = event
                    .key
                    .strip_prefix(CHAIN_ROW)
                    .and_then(|id| id.parse().ok())
                {
                    pushes.write(PushOptionList(chain_list(
                        &definition.0,
                        &session,
                        &memory,
                        target,
                    )));
                }
            }
            STATISTICS_OWNER if event.kind == OptionListEventKind::Cancelled => {
                pushes.write(PushOptionList(confirm_list()));
            }
            CONFIRM_OWNER if activated && event.key == YES_ROW => {
                closes.write(CloseOptionList);
            }
            // The statistics replace the dialog and the list below it at once.
            CONFIRM_OWNER if activated => {
                lists.write(OpenOptionList(statistics()));
            }
            _ => {}
        }
    }
}
