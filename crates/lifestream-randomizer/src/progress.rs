//! Reports the progress of a randomizer game to the tracker and to other plugins.
//!
//! [`ProgressView`] returns the goal, its conditions, the checked locations
//! per area and the owned progression items. [`LocationChecked`] and
//! [`BossDefeated`] report changes. Nothing here names the item of a
//! location that the player did not check.

use crate::ending::{EMERALD_DEFEATED, RUBY_DEFEATED, WEAPON_FLAGS};
use crate::goal::owned_items;
use crate::session::RandomizerSession;
use crate::RandomizerDefinition;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_field::vm::FieldScriptAnswers;
use lifestream_randomizer_logic::definition::{Category, Definition, Location};
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::save::checks_needed;
use lifestream_state::{BankId, FF7Memory};
use log::error;
use std::collections::BTreeSet;

/// Tracker areas in the order in which the story visits them, after the
/// world map. An area without an entry follows the others.
const AREA_ORDER: [&str; 36] = [
    "World Map",
    "Midgar",
    "Kalm",
    "Chocobo Farm",
    "Mythril Mine",
    "Fort Condor",
    "Junon",
    "Old Man's House",
    "Cargo Ship",
    "Costa del Sol",
    "Mt. Corel",
    "North Corel",
    "Gold Saucer",
    "Corel Prison",
    "Gongaga",
    "Cosmo Canyon",
    "Nibelheim",
    "Mt. Nibel",
    "Rocket Town",
    "Wutai",
    "Weapon Seller",
    "Temple of the Ancients",
    "Bone Village",
    "Forgotten Capital",
    "Icicle Inn",
    "Great Glacier",
    "Gaea's Cliff",
    "Whirlwind Maze",
    "Mideel",
    "Gelnika",
    "Lucrecia's Cave",
    "Ancient Forest",
    "Chocobo Sage",
    "Materia Caves",
    "Northern Cave",
    "Random Encounters",
];

/// Returns the position of an area in the lists of the tracker.
pub(crate) fn area_rank(area: &str) -> usize {
    AREA_ORDER
        .iter()
        .position(|name| *name == area)
        .unwrap_or(AREA_ORDER.len())
}

/// Counts something against a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressCount {
    /// Display name.
    pub name: String,
    /// Reached count.
    pub current: u32,
    /// Count of the target.
    pub needed: u32,
}

/// Describes the progress of the running randomizer game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RandomizerProgress {
    /// Whether the game belongs to an Archipelago multiworld.
    pub archipelago: bool,
    /// Display name of the goal.
    pub goal: String,
    /// Whether the player reached the goal.
    pub goal_reached: bool,
    /// Conditions of the goal.
    pub conditions: Vec<ProgressCount>,
    /// Checked locations per tracker area, in story order.
    pub areas: Vec<ProgressCount>,
    /// Names and counts of the owned progression items, in definition order.
    pub items: Vec<(String, u32)>,
}

/// Reports a location that the player checked.
#[derive(Message, Debug, Clone)]
pub struct LocationChecked {
    /// Name of the location.
    pub location: String,
    /// Name of the item of this world that the location gave; `None` for an
    /// item of another world.
    pub item: Option<String>,
}

/// Reports the first victory over the boss of a boss location, also while
/// boss locations hold no items.
#[derive(Message, Debug, Clone)]
pub struct BossDefeated {
    /// Name of the boss location.
    pub location: String,
}

/// Returns the value of a text option; empty for a missing one.
fn text_option(definition: &Definition, session: &RandomizerSession, key: &str) -> String {
    match session.state.option(definition, key) {
        Some(OptionValue::Text(value)) => value,
        _ => String::new(),
    }
}

/// Returns the display name of the goal.
pub(crate) fn goal_name(definition: &Definition, session: &RandomizerSession) -> &'static str {
    match text_option(definition, session, "goal").as_str() {
        "holy" => "Holy Materia hunt",
        "weapon_hunt" => "Weapon Hunt",
        "item_collection" => "Item Collection",
        _ => "Beat Sephiroth",
    }
}

/// Returns the active counted conditions of the goal, from the goal query
/// answers and the checked locations.
pub(crate) fn counted_conditions(
    definition: &Definition,
    session: &RandomizerSession,
    answers: &FieldScriptAnswers,
) -> Vec<ProgressCount> {
    let answer = |query: u16| u32::from(answers.0 .0.get(&query).copied().unwrap_or(0));
    // Queries 3 to 12 hold owned and needed counts; a needed count of 0 marks
    // a condition that is off.
    let mut conditions: Vec<ProgressCount> = [
        ("Huge Materia", 3, 4),
        ("Jenova bosses", 5, 6),
        ("Bosses", 7, 8),
        ("Holy Materia fragments", 9, 10),
        ("Characters", 11, 12),
    ]
    .into_iter()
    .filter(|(_, _, needed)| answer(*needed) > 0)
    .map(|(name, owned, needed)| ProgressCount {
        name: name.to_string(),
        current: answer(owned),
        needed: answer(needed),
    })
    .collect();
    // The checks count past the 255 of a query answer, so they come from the save state.
    let goal = text_option(definition, session, "goal");
    let item_hunt = session.state.option(definition, "item_hunt") == Some(OptionValue::Integer(1));
    if goal == "item_collection" || (goal == "sephiroth" && item_hunt) {
        let percent = match session.state.option(definition, "item_collection_percent") {
            Some(OptionValue::Integer(value)) => u32::try_from(value).unwrap_or(0),
            _ => 0,
        };
        let (checked, total) = session.state.check_counts();
        conditions.push(ProgressCount {
            name: "Checks".to_string(),
            current: checked,
            needed: checks_needed(total, percent),
        });
    }
    conditions
}

/// Returns the WEAPONs of the Weapon Hunt goal and whether the party defeated
/// them; empty for the other goals.
pub(crate) fn hunted_weapons(
    definition: &Definition,
    session: &RandomizerSession,
    memory: &FF7Memory,
) -> Vec<(&'static str, bool)> {
    if text_option(definition, session, "goal") != "weapon_hunt" {
        return Vec::new();
    }
    let flags = memory.read_u8(&BankId::Bank1U8, WEAPON_FLAGS);
    let target = text_option(definition, session, "weapon_hunt_target");
    [
        ("Emerald WEAPON", EMERALD_DEFEATED, "ruby"),
        ("Ruby WEAPON", RUBY_DEFEATED, "emerald"),
    ]
    .into_iter()
    // The target option names one WEAPON or both.
    .filter(|(_, _, other)| target != *other)
    .map(|(name, bit, _)| (name, flags & bit != 0))
    .collect()
}

/// Returns the tracker area of a location: the group of its region, or the
/// region key for a region that the definition lacks.
pub(crate) fn area_name(definition: &Definition, location: &Location) -> String {
    definition
        .regions
        .iter()
        .find(|region| region.key == location.region)
        .map_or(location.region.clone(), |region| region.group.clone())
}

/// Returns the checked and all filled locations per area, in story order.
///
/// `areas` holds the area of each location of the definition in its order.
pub(crate) fn area_counts(
    definition: &Definition,
    session: &RandomizerSession,
    areas: &[String],
) -> Vec<ProgressCount> {
    let state = &session.state;
    let mut counts: Vec<ProgressCount> = Vec::new();
    for (location, area) in definition.locations.iter().zip(areas) {
        if !state.is_filled(location.id) {
            continue;
        }
        let checked = u32::from(state.checked.contains(&location.id));
        match counts.iter_mut().find(|count| count.name == *area) {
            Some(count) => {
                count.current += checked;
                count.needed += 1;
            }
            None => counts.push(ProgressCount {
                name: area.clone(),
                current: checked,
                needed: 1,
            }),
        }
    }
    counts.sort_by_key(|count| area_rank(&count.name));
    counts
}

/// Returns the area of each location of the definition.
///
/// A moved boss counts in the area of its site, so the areas do not tell
/// which boss fights there.
pub(crate) fn location_areas(logic: &Logic) -> Vec<String> {
    let definition = logic.definition;
    definition
        .locations
        .iter()
        .enumerate()
        .map(|(index, location)| area_name(definition, logic.site(index).unwrap_or(location)))
        .collect()
}

/// Reads the progress of the running randomizer game.
#[derive(SystemParam)]
pub struct ProgressView<'w, 's> {
    /// Running game.
    session: Option<Res<'w, RandomizerSession>>,
    /// Randomizer definition; absent when it did not load.
    definition: Option<Res<'w, RandomizerDefinition>>,
    /// Game memory with the owned characters and key items.
    memory: Option<Res<'w, GameMemory>>,
    /// Goal query answers.
    answers: Option<Res<'w, FieldScriptAnswers>>,
    /// Areas of the locations and the memory replacement count that they
    /// belong to. Only a load or a new game moves the bosses.
    areas: Local<'s, Option<(u32, Vec<String>)>>,
}

impl ProgressView<'_, '_> {
    /// Returns the progress; `None` without a randomizer game.
    pub fn read(&mut self) -> Option<RandomizerProgress> {
        let session = self.session.as_ref()?;
        let definition = &*self.definition.as_ref()?.0;
        let memory = &self.memory.as_ref()?.memory;
        let answers = self.answers.as_ref()?;
        let current = self
            .areas
            .as_ref()
            .is_some_and(|(replacements, _)| *replacements == session.replacements);
        if !current {
            let areas = match Logic::new(definition) {
                Ok(logic) => location_areas(&logic.with_bosses(&session.state.boss_map)),
                Err(failure) => {
                    error!("Randomizer progress: {failure:#}");
                    Vec::new()
                }
            };
            *self.areas = Some((session.replacements, areas));
        }
        let areas = self.areas.as_ref().map_or(Vec::new(), |(_, areas)| {
            area_counts(definition, session, areas)
        });
        let mut conditions = counted_conditions(definition, session, answers);
        conditions.extend(hunted_weapons(definition, session, memory).into_iter().map(
            |(name, defeated)| ProgressCount {
                name: name.to_string(),
                current: u32::from(defeated),
                needed: 1,
            },
        ));
        let owned = owned_items(definition, session, memory);
        let items = definition
            .items
            .iter()
            .filter(|item| item.categories.contains(&Category::Progression))
            .filter_map(|item| {
                let count = owned.get(item.key.as_str())?;
                Some((item.name.clone(), *count))
            })
            .collect();
        Some(RandomizerProgress {
            archipelago: session.state.remote.is_some(),
            goal: goal_name(definition, session).to_string(),
            goal_reached: session.state.goal_reached,
            conditions,
            areas,
            items,
        })
    }
}

/// Holds the locations that [`report_progress`] knows.
#[derive(Default)]
pub(crate) struct KnownProgress {
    /// Memory replacement count that the sets belong to.
    replacements: Option<u32>,
    /// Checked locations.
    checked: BTreeSet<u32>,
    /// Defeated boss locations.
    defeated: BTreeSet<u32>,
}

/// Reports newly checked locations and newly defeated bosses.
///
/// Runs after the systems that check locations. A load or a new game reports
/// nothing.
pub(crate) fn report_progress(
    session: Res<RandomizerSession>,
    definition: Res<RandomizerDefinition>,
    mut known: Local<KnownProgress>,
    mut locations: MessageWriter<LocationChecked>,
    mut bosses: MessageWriter<BossDefeated>,
) {
    let state = &session.state;
    let definition = &*definition.0;
    let name = |id: &u32| {
        definition
            .locations
            .iter()
            .find(|location| location.id == *id)
            .map(|location| location.name.clone())
    };
    if known.replacements == Some(session.replacements) {
        // The sets only grow during a game.
        if state.checked.len() == known.checked.len()
            && state.defeated.len() == known.defeated.len()
        {
            return;
        }
        for id in state.checked.difference(&known.checked) {
            let Some(location) = name(id) else {
                continue;
            };
            let item = state.placement.get(id).and_then(|item| {
                definition
                    .items
                    .iter()
                    .find(|candidate| candidate.id == *item)
                    .map(|item| item.name.clone())
            });
            locations.write(LocationChecked { location, item });
        }
        for location in state.defeated.difference(&known.defeated).filter_map(name) {
            bosses.write(BossDefeated { location });
        }
    }
    *known = KnownProgress {
        replacements: Some(session.replacements),
        checked: state.checked.clone(),
        defeated: state.defeated.clone(),
    };
}
