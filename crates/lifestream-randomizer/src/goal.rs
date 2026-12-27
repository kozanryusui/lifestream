//! Answers the goal queries of the field scripts.
//!
//! Field patches read the goal state with `QUERY`, for example to open the
//! crater barrier or the final descent. The answers follow the session: they
//! change when an item arrives or a boss battle is won, and they are empty
//! without a session.
//!
//! | Query | Answer |
//! | --- | --- |
//! | 1 | 1 when the final descent opens: the goal is Sephiroth and its conditions hold, else 0 |
//! | 2 | 1 when the Huge Materia condition holds or is off, else 0 ([`HUGE_MATERIA_MET_QUERY`]) |
//! | 3, 4 | Huge Materia owned, needed |
//! | 5, 6 | Jenova bosses defeated, needed |
//! | 7, 8 | Bosses defeated, needed |
//! | 9, 10 | Holy Materia fragments owned, needed |
//! | 11, 12 | Characters found, needed |
//! | 31 to 34 | Green, blue, black and gold chocobo waiting for a stable ([`stables::FIRST_CHOCOBO_QUERY`]) |
//! | 36 | Fort Condor bosses defeated ([`CONDOR_BOSS_QUERY`]) |
//! | 37 | 1 when the player may enter Junon: the Junon Key is owned ([`JUNON_KEY_QUERY`]) |
//! | 38 | 1 when the player may enter Costa del Sol: the Costa del Sol Key is owned ([`COSTA_KEY_QUERY`]) |
//! | 39 | 1 when the player may enter North Corel: the North Corel Key is owned ([`NORTH_COREL_KEY_QUERY`]) |
//! | 40 | 1 when the Corel train party can form: Cid and two more characters are available ([`TRAIN_PARTY_QUERY`]) |
//! | 41 to 45 | 1 when the prizes of a Gold Saucer minigame are checks: G-Bike, snowboard, submarine, Speed Square, Mog House ([`MINIGAME_QUERIES`]) |
//! | 46 | Huge Materia that the observatory room shows, 0 to 4 ([`HUGE_MATERIA_ROOM_QUERY`]) |
//! | 47 | 1 when the master materia merges of the observatory are checks ([`MATERIA_MERGE_QUERY`]) |
//! | 48 | 1 when the player may enter Corel Valley and the Forgotten Capital: the Forgotten Capital Key is owned ([`FORGOTTEN_CAPITAL_KEY_QUERY`]) |
//! | 50 | 1 when the player may climb Gaea's Cliff: the Gaea's Cliff Key is owned ([`GAEAS_CLIFF_KEY_QUERY`]) |
//! | 51 | 1 when the player may enter the Whirlwind Maze: the Whirlwind Maze Key is owned ([`WHIRLWIND_MAZE_KEY_QUERY`]) |
//! | 52 | 1 when the player ever received the Bahamut and the Neo Bahamut materia ([`BAHAMUT_SET_QUERY`]) |
//! | 53 | 1 when Cloud is available and the player ever received his Ultima Weapon ([`ULTIMA_WEAPON_QUERY`]) |
//! | 54 | 1 when the item condition of the Sephiroth goal holds or is off ([`ITEM_HUNT_QUERY`]) |
//! | 55 | Party leader as its script number, 0 for Cloud ([`LEADER_QUERY`]) |
//! | 56 | 1 when the sale of the Costa del Sol villa is a check ([`VILLA_SALE_QUERY`]) |
//! | 60 to 70 | 1 when the character with the script number 0 to 10 is available ([`FIRST_CHARACTER_QUERY`]) |
//!
//! A needed count is 0 when its condition is off; the sub-goals of the
//! Sephiroth goal count as off with the other goals. Counts above 255 answer 255.
//!
//! The same update sets [`FieldMasterMateriaCheck`]: while the merges are
//! checks, the field check of the magic, summon and command sets counts
//! materia at any AP, also those that the player no longer has.

use crate::session::{character_id, RandomizerSession};
use crate::stables;
use crate::RandomizerDefinition;

use bevy::prelude::{DetectChanges, Local, Res, ResMut};
use lifestream_app::game::GameMemory;
use lifestream_field::vm::{FieldMasterMateriaCheck, FieldScriptAnswers};
use lifestream_formats::{CharacterId, MateriaId};
use lifestream_randomizer_logic::definition::{
    Binding, Character, Definition, Derived, Effect, LocationKind,
};
use lifestream_randomizer_logic::generate::item_count;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rule::{OptionValue, State};
use lifestream_randomizer_logic::save::checks_needed;
use lifestream_randomizer_logic::start_location::with_start;
use lifestream_state::FF7Memory;
use lifestream_vm_field::ScriptAnswers;
use log::error;
use std::collections::{HashMap, HashSet};
use std::slice;
use std::sync::Arc;

/// Returns the number of won boss locations, all or of a group.
fn defeated(definition: &Definition, session: &RandomizerSession, group: Option<&str>) -> u32 {
    let count = definition
        .locations
        .iter()
        .filter(|location| location.kind == LocationKind::Boss)
        .filter(|location| group.is_none_or(|group| location.group.as_deref() == Some(group)))
        .filter(|location| session.state.defeated.contains(&location.id))
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Returns the number of available characters that character items give.
fn characters(definition: &Definition, memory: &FF7Memory) -> u32 {
    let count = definition
        .items
        .iter()
        .filter_map(|item| match &item.effect {
            Effect::Character(character) => Some(character_id(character)),
            _ => None,
        })
        .filter(|character| memory.is_character_available(character))
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Returns the option values of the session: the saved values over the
/// defaults, with the drawn start location.
pub(crate) fn session_options<'d>(
    logic: &Logic<'d>,
    session: &RandomizerSession,
) -> HashMap<&'d str, OptionValue> {
    let definition = logic.definition;
    let mut options = logic.default_options();
    for (key, value) in &session.state.options {
        // Only keys of the definition can be borrowed for the state.
        if let Some(option) = definition.options.iter().find(|option| option.key == *key) {
            options.insert(option.key.as_str(), value.clone());
        }
    }
    // The rules test the drawn start location.
    if !session.state.start.is_empty() {
        options = with_start(&options, &session.state.start);
    }
    options
}

/// Returns the counts of the definition items that the game holds, by item key.
///
/// Randomizer items count from the save state, characters from their
/// availability and vanilla key items from their ownership bits. Inventory
/// items count as received in the save state, or as held in the inventory
/// when that is more: saves from before the save state counted them hold
/// only the inventory. An item pack counts once when the inventory holds the
/// whole pack. Materia count once when the party has one that no check gave,
/// such as one from a shop. Other vanilla items do not count; no rule tests
/// them.
pub(crate) fn owned_items<'d>(
    definition: &'d Definition,
    session: &RandomizerSession,
    memory: &FF7Memory,
) -> HashMap<&'d str, u32> {
    let mut items: HashMap<&str, u32> = HashMap::new();
    for item in &definition.items {
        let count = match &item.effect {
            Effect::Character(character) => {
                u32::from(memory.is_character_available(&character_id(character)))
            }
            Effect::KeyItem(bit) => u32::from(memory.key_items().any(|owned| owned == *bit)),
            Effect::Item(id) => session
                .state
                .owned
                .get(&item.id)
                .copied()
                .unwrap_or(0)
                .max(u32::from(memory.item_count(*id))),
            // A full pack in the inventory counts for saves from before the
            // save state counted packs.
            Effect::ItemPack(pack) => session
                .state
                .owned
                .get(&item.id)
                .copied()
                .unwrap_or(0)
                .max(u32::from(memory.item_count(pack.item) >= pack.amount)),
            Effect::Materia(id) => {
                let received = session.state.owned.get(&item.id).copied().unwrap_or(0);
                let held = MateriaId::new(*id)
                    .is_some_and(|id| memory.owns_all_materia(slice::from_ref(&id), false));
                received.max(u32::from(held))
            }
            _ => session.state.owned.get(&item.id).copied().unwrap_or(0),
        };
        if count > 0 {
            items.insert(item.key.as_str(), count);
        }
    }
    items
}

/// Returns the materia that the player ever received from the randomizer.
fn received_materia(definition: &Definition, session: &RandomizerSession) -> HashSet<MateriaId> {
    definition
        .items
        .iter()
        .filter(|item| {
            session
                .state
                .owned
                .get(&item.id)
                .is_some_and(|count| *count > 0)
        })
        .filter_map(|item| match &item.effect {
            Effect::Materia(id) => MateriaId::new(*id),
            _ => None,
        })
        .collect()
}

/// Returns the rule state of the game: owned items, derived counts and options.
fn game_state<'d>(logic: &Logic<'d>, session: &RandomizerSession, memory: &FF7Memory) -> State<'d> {
    let definition = logic.definition;
    let options = session_options(logic, session);
    let mut items = owned_items(definition, session, memory);
    for derived in &definition.derived {
        let count = match &derived.source {
            Derived::Bosses => defeated(definition, session, None),
            Derived::Group(group) => defeated(definition, session, Some(group)),
            Derived::Characters => characters(definition, memory),
        };
        items.insert(derived.key.as_str(), count);
    }
    State {
        items,
        options,
        ..State::default()
    }
}

/// Query of the Huge Materia condition: 1 when it holds or is off, else 0.
pub(crate) const HUGE_MATERIA_MET_QUERY: u16 = 2;

/// Query of the number of Fort Condor bosses defeated, 0 to 3.
pub(crate) const CONDOR_BOSS_QUERY: u16 = 36;

/// Query of the Junon access: 1 when the Junon Key is owned, else 0.
///
/// The cargo ship sailor takes the player ashore in Junon only on 1.
pub(crate) const JUNON_KEY_QUERY: u16 = 37;

/// Query of the Costa del Sol access: 1 when the Costa del Sol Key is owned, else 0.
///
/// The cargo ship sailor takes the player ashore in Costa del Sol only on 1.
pub(crate) const COSTA_KEY_QUERY: u16 = 38;

/// Query of the North Corel access: 1 when the North Corel Key is owned, else 0.
///
/// The way from Mt. Corel into North Corel opens only on 1.
pub(crate) const NORTH_COREL_KEY_QUERY: u16 = 39;

/// Query of the Corel train party: 1 when Cid and at least two more
/// characters are available, else 0.
///
/// The train event needs a party of three with Cid in front, so the reactor
/// guards show only on 1.
pub(crate) const TRAIN_PARTY_QUERY: u16 = 40;

/// Queries of the Gold Saucer minigames whose prizes are checks, with the
/// option of each game; the answer is 1 while `minigame_checks` and the
/// game's option are on.
pub(crate) const MINIGAME_QUERIES: [(u16, &str); 5] = [
    (41, "minigame_bike"),
    (42, "minigame_snowboard"),
    (43, "minigame_submarine"),
    (44, "minigame_speed_square"),
    (45, "minigame_mog_house"),
];

/// Query of the Huge Materia in the observatory room: the Huge Materia items
/// owned, at most 4, and 4 once the player owns every placed Huge Materia,
/// so that the room fills even when fewer than 4 are placed.
///
/// The room shows the Corel materia from 1, the Fort Condor materia from 2,
/// the Junon materia from 3 and the Rocket materia at 4; its elevator goes up
/// from 1.
pub(crate) const HUGE_MATERIA_ROOM_QUERY: u16 = 46;

/// Query of the observatory merges: 1 while `huge_materia_merges` is on, else 0.
///
/// On 1 the master materia merges are checks that need the materia, received
/// once at any AP, and take nothing.
pub(crate) const MATERIA_MERGE_QUERY: u16 = 47;

/// Query of the Forgotten Capital access: 1 when the Forgotten Capital Key is owned, else 0.
///
/// The way from the Sleeping Forest into Corel Valley opens only on 1.
pub(crate) const FORGOTTEN_CAPITAL_KEY_QUERY: u16 = 48;

/// Query of the Gaea's Cliff access: 1 when the Gaea's Cliff Key is owned, else 0.
///
/// The line at the foot of the cliff starts the climb only on 1.
pub(crate) const GAEAS_CLIFF_KEY_QUERY: u16 = 50;

/// Query of the Whirlwind Maze access: 1 when the Whirlwind Maze Key is owned, else 0.
///
/// The lines at the top of Gaea's Cliff lead into the maze only on 1.
pub(crate) const WHIRLWIND_MAZE_KEY_QUERY: u16 = 51;

/// Query of the Bahamut set of the observatory: 1 when the player ever
/// received the Bahamut and the Neo Bahamut materia, else 0.
///
/// The Bahamut ZERO merge needs the set. Received materia count in the save
/// state, so a set that the player sold or lost still counts, as in the
/// logic.
pub(crate) const BAHAMUT_SET_QUERY: u16 = 52;

/// Query of the Gold Saucer Special Battle: 1 when Cloud is available and the
/// player ever received his Ultima Weapon, else 0.
///
/// The battle is Cloud's alone. Received items count in the save state, so an
/// equipped or sold weapon still counts, as in the logic.
pub(crate) const ULTIMA_WEAPON_QUERY: u16 = 53;

/// Query of the item condition of the Sephiroth goal: 1 when the checked
/// locations reach the share of the item condition, or the condition is off,
/// else 0.
///
/// The final descent names the condition while it fails.
pub(crate) const ITEM_HUNT_QUERY: u16 = 54;

/// Query whether the sale of the Costa del Sol villa is a check: 1 or 0.
///
/// The realtor stays away while it is none.
const VILLA_SALE_QUERY: u16 = 56;

/// Query of the party leader as its script number: 0 for Cloud to 8 for Cid,
/// 10 for Sephiroth.
pub(crate) const LEADER_QUERY: u16 = 55;

/// Query of the availability of Cloud, 1 or 0; the characters with the next
/// script numbers follow, up to 70 for Sephiroth.
///
/// The roster tests of the scripts see the leader in Cloud's place. These
/// answers name the real characters.
pub(crate) const FIRST_CHARACTER_QUERY: u16 = 60;

/// Event whose rule holds the conditions of the Sephiroth goal that open the final descent.
const DESCENT_EVENT: &str = "sephiroth_defeated";

/// Number of Huge Materia that the observatory room shows.
const HUGE_MATERIA_ROOM_SIZE: u32 = 4;

/// Returns the number of Huge Materia items that a game with these options
/// places, 0 when the definition has none.
pub(crate) fn huge_materia_placed(logic: &Logic, options: &HashMap<&str, OptionValue>) -> u32 {
    logic
        .definition
        .items
        .iter()
        .find(|item| item.key == HUGE_MATERIA)
        .and_then(|item| match item_count(logic, options, item) {
            Ok(count) => Some(count),
            Err(error) => {
                error!("Huge Materia count: {error:#}");
                None
            }
        })
        .unwrap_or(0)
}

/// Item key of the Huge Materia.
const HUGE_MATERIA: &str = "huge_materia";

/// Formations of the three Fort Condor boss battles, in their order.
const CONDOR_BOSSES: [u16; 3] = [288, 289, 290];

/// Returns the answers of the goal queries.
fn answers(logic: &Logic, session: &RandomizerSession, memory: &FF7Memory) -> HashMap<u16, u8> {
    let state = game_state(logic, session, memory);
    let sephiroth_goal =
        state.options.get("goal") == Some(&OptionValue::Text("sephiroth".to_string()));
    let conditions_met = logic
        .definition
        .events
        .iter()
        .zip(&logic.events)
        .any(|(event, rule)| event.key == DESCENT_EVENT && rule.holds(&state));
    let toggle = |key: &str| state.options.get(key) == Some(&OptionValue::Integer(1));
    let number = |key: &str| match state.options.get(key) {
        Some(OptionValue::Integer(value)) => u32::try_from(*value).unwrap_or(0),
        _ => 0,
    };
    let count = |key: &str| state.items.get(key).copied().unwrap_or(0);
    // The sub-goals belong to the Sephiroth goal; the Holy goal needs fragments only.
    let holy_goal = state.options.get("goal") == Some(&OptionValue::Text("holy".to_string()));
    let sub_goal = |key: &str| sephiroth_goal && toggle(key);
    let holy = holy_goal || sub_goal("holy_hunt");
    let needed = |on: bool, key: &str| if on { number(key) } else { 0 };
    let huge_needed = needed(sub_goal("find_huge_materia"), "huge_materia_needed");
    let (checked, total) = session.state.check_counts();
    let items_met = !(sephiroth_goal && toggle("item_hunt"))
        || checked >= checks_needed(total, number("item_collection_percent"));
    // The other goals keep the final descent closed.
    let descent_open = sephiroth_goal && conditions_met && items_met;
    let values = [
        u32::from(descent_open),
        u32::from(count("huge_materia") >= huge_needed),
        count("huge_materia"),
        huge_needed,
        count("jenova_defeated"),
        needed(sub_goal("jenova_hunt"), "jenova_count"),
        count("boss_defeated"),
        needed(sub_goal("boss_hunt"), "boss_hunt_count"),
        count("holy_fragment"),
        needed(holy, "holy_needed"),
        count("characters"),
        needed(sub_goal("friends"), "friends_count"),
    ];
    let mut answers: HashMap<u16, u8> = (1..)
        .zip(values)
        .map(|(query, value)| (query, u8::try_from(value).unwrap_or(u8::MAX)))
        .collect();
    answers.extend(stables::chocobo_answers(logic.definition, &session.state));
    // A Condor site counts once the boss fought there is won, also with boss
    // locations off; the boss shuffle can place another boss there.
    let save = &session.state;
    let condor_bosses = logic
        .definition
        .locations
        .iter()
        .filter(|location| {
            matches!(&location.binding, Binding::Battle(battle)
                if CONDOR_BOSSES.contains(&battle.formation))
                && save
                    .defeated
                    .contains(save.boss_map.get(&location.id).unwrap_or(&location.id))
        })
        .count();
    answers.insert(
        CONDOR_BOSS_QUERY,
        u8::try_from(condor_bosses).unwrap_or(u8::MAX),
    );
    // The keys of the open areas are owned from the start.
    let key_open = |key: &str| u8::from(count(key) > 0);
    answers.insert(JUNON_KEY_QUERY, key_open("key_junon"));
    answers.insert(COSTA_KEY_QUERY, key_open("key_costa_del_sol"));
    answers.insert(NORTH_COREL_KEY_QUERY, key_open("key_north_corel"));
    answers.insert(
        FORGOTTEN_CAPITAL_KEY_QUERY,
        key_open("key_forgotten_capital"),
    );
    answers.insert(GAEAS_CLIFF_KEY_QUERY, key_open("key_gaeas_cliff"));
    answers.insert(WHIRLWIND_MAZE_KEY_QUERY, key_open("key_whirlwind_maze"));
    let owned = count("huge_materia");
    let room = if owned >= huge_materia_placed(logic, &state.options) {
        HUGE_MATERIA_ROOM_SIZE
    } else {
        owned.min(HUGE_MATERIA_ROOM_SIZE)
    };
    answers.insert(
        HUGE_MATERIA_ROOM_QUERY,
        u8::try_from(room).unwrap_or(u8::MAX),
    );
    answers.insert(MATERIA_MERGE_QUERY, u8::from(toggle("huge_materia_merges")));
    answers.insert(
        BAHAMUT_SET_QUERY,
        u8::from(count("bahamut") > 0 && count("neo_bahamut") > 0),
    );
    answers.insert(
        ULTIMA_WEAPON_QUERY,
        u8::from(count("ultima_weapon") > 0 && count("character_cloud") > 0),
    );
    answers.insert(ITEM_HUNT_QUERY, u8::from(items_met));
    answers.insert(VILLA_SALE_QUERY, u8::from(toggle("villa_check")));
    for (query, option) in MINIGAME_QUERIES {
        answers.insert(query, u8::from(toggle("minigame_checks") && toggle(option)));
    }
    let leader = memory.leader().unwrap_or(CharacterId::Cloud);
    answers.insert(LEADER_QUERY, leader.to_raw());
    for character in Character::ALL {
        let character = character_id(&character);
        answers.insert(
            FIRST_CHARACTER_QUERY + u16::from(character.to_raw()),
            u8::from(memory.is_character_available(&character)),
        );
    }
    let train_members = memory
        .available_characters()
        .filter(|character| *character != CharacterId::Cid)
        .count();
    answers.insert(
        TRAIN_PARTY_QUERY,
        u8::from(memory.is_character_available(&CharacterId::Cid) && train_members >= 2),
    );
    answers
}

/// Replaces the query answers and the master materia check when the session
/// starts, changes or ends, and when the party leader changes.
///
/// Runs after the session systems of the frame, so the field scripts of the
/// next frame read the new state. Without a session the check is the
/// original one.
pub(crate) fn update_goal_answers(
    session: Option<Res<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    memory: Res<GameMemory>,
    mut script_answers: ResMut<FieldScriptAnswers>,
    mut master_check: ResMut<FieldMasterMateriaCheck>,
    mut active: Local<bool>,
    mut leader: Local<Option<CharacterId>>,
) {
    let Some(session) = session else {
        if *active {
            *active = false;
            script_answers.0 = ScriptAnswers::default();
            *master_check = FieldMasterMateriaCheck::Mastered;
        }
        return;
    };
    if *active && !session.is_changed() && *leader == memory.memory.leader() {
        return;
    }
    *active = true;
    *leader = memory.memory.leader();
    match Logic::new(&definition.0) {
        Ok(logic) => {
            let answers = answers(&logic, &session, &memory.memory);
            *master_check = if answers.get(&MATERIA_MERGE_QUERY) == Some(&1) {
                FieldMasterMateriaCheck::Received(received_materia(&definition.0, &session))
            } else {
                FieldMasterMateriaCheck::Mastered
            };
            script_answers.0 = ScriptAnswers(Arc::new(answers));
        }
        Err(failure) => error!("Randomizer rules: {failure:#}"),
    }
}
