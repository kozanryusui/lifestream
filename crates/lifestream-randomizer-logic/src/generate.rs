//! Places the items of a seed with assumed fill.
//!
//! 1. The start location is drawn ([`draw_start`]), then the start roster
//!    ([`draw_roster`]), the locked areas
//!    ([`draw_open_keys`]), the boss fights of the boss shuffle
//!    ([`draw_boss_map`]) and the formations of the enemy shuffle
//!    ([`draw_formation_map`]). Each placement attempt draws the areas of
//!    the entrance shuffle ([`draw_entrance_map`]). The roster characters and the area keys of
//!    the open areas are owned from the start and leave the item pool. A
//!    moved boss location takes the region and the rule of its site; a moved
//!    formation takes the sources of its site.
//! 2. Locations whose pool rule fails are not in the game. Locations of
//!    disabled kinds keep their original behavior: a disabled original
//!    location gives its vanilla item; disabled boss and enemy checks give
//!    nothing extra.
//! 3. The pool holds the progression and unique items whose pool rule holds,
//!    sized by their counts or count options, and filler for the remaining
//!    open locations.
//! 4. Progression items are placed first, each at a location that is
//!    reachable while every progression item not yet placed is assumed owned.
//! 5. Traps fill `trap_percent` of the open locations, drawn by their
//!    weights; unique items and filler fill the remaining open locations.
//! 6. A sweep from the start, collecting placed items, must reach the
//!    `victory` event; otherwise the attempt repeats with the next random
//!    numbers.
//!
//! The random numbers start from a hash of the share code of the seed and
//! the options ([`encode_share`]), so the same seed number gives other
//! placements with other options. Options outside the placement
//! ([`OptionDef::placement`](crate::definition::OptionDef::placement)) keep
//! their default in this hash.
//!
//! Shop and minigame locations do not take part yet.

use crate::definition::{
    Binding, Category, Character, Definition, Effect, Formation, Item, KeyGroup, Location,
    LocationKind, WorldEntrance,
};
use crate::logic::{Logic, Reach};
use crate::rng::SeedRng;
use crate::roster::{character_enabled, draw_roster};
use crate::rule::{OptionValue, Rule, State};
use crate::share::encode_share;
use crate::start_location::{draw_start, start_location, with_start};

use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Number of attempts before a generation fails.
const ATTEMPTS: u32 = 50;

/// Factor of [`ATTEMPTS`] while the entrance shuffle is on; each attempt
/// draws its own entrance map.
const ENTRANCE_ATTEMPT_FACTOR: u32 = 4;

/// Group of the world map regions: land, sea, vehicle and network regions.
const WORLD_GROUP: &str = "World Map";

/// Key of the event that every seed must reach.
pub const VICTORY: &str = "victory";

/// Pairs of range options where the first must not exceed the second.
pub const LIMITS: [(&str, &str); 2] = [
    ("huge_materia_needed", "huge_materia_total"),
    ("holy_needed", "holy_total"),
];

/// Returns whether a toggle option is on.
fn toggle(options: &HashMap<&str, OptionValue>, key: &str) -> bool {
    options.get(key) == Some(&OptionValue::Integer(1))
}

/// Returns the value of a range option.
fn integer(options: &HashMap<&str, OptionValue>, key: &str) -> Result<i64> {
    match options.get(key) {
        Some(OptionValue::Integer(value)) => Ok(*value),
        _ => bail!("option {key} has no number"),
    }
}

/// Returns whether locations of a kind take part in the fill; minigame
/// locations do not take part yet.
pub fn kind_enabled(options: &HashMap<&str, OptionValue>, kind: &LocationKind) -> bool {
    match kind {
        LocationKind::Original => toggle(options, "locations_original"),
        LocationKind::Boss => toggle(options, "locations_boss"),
        LocationKind::Enemy => toggle(options, "locations_enemy"),
        LocationKind::EnemySteal => toggle(options, "locations_enemy_steals"),
        LocationKind::EnemyMorph => toggle(options, "locations_enemy_morphs"),
        LocationKind::EnemySkill => toggle(options, "locations_enemy_skills"),
        LocationKind::Shop => toggle(options, "locations_shop"),
        LocationKind::Minigame => false,
    }
}

/// Returns the rule state that holds only the options, for pool rules.
fn option_state<'d>(options: &HashMap<&'d str, OptionValue>) -> State<'d> {
    State {
        options: options.clone(),
        ..State::default()
    }
}

/// Returns whether a location is in a game with these options: its pool
/// rule holds.
pub fn location_in_game(
    logic: &Logic,
    options: &HashMap<&str, OptionValue>,
    location: &Location,
) -> bool {
    logic
        .definition
        .locations
        .iter()
        .position(|candidate| candidate.id == location.id)
        .and_then(|index| logic.location_pools.get(index))
        .is_none_or(|rule| rule.holds(&option_state(options)))
}

/// Returns whether an item is in the pool of a game with these options: its
/// pool rule holds.
pub fn item_in_game(logic: &Logic, options: &HashMap<&str, OptionValue>, item: &Item) -> bool {
    logic
        .definition
        .items
        .iter()
        .position(|candidate| candidate.id == item.id)
        .and_then(|index| logic.pools.get(index))
        .is_none_or(|rule| rule.holds(&option_state(options)))
}

/// Returns the number of copies of an item in the pool of a game with these
/// options: the value of its count option while its count rule holds, else
/// its count.
pub fn item_count(logic: &Logic, options: &HashMap<&str, OptionValue>, item: &Item) -> Result<u32> {
    let index = logic
        .definition
        .items
        .iter()
        .position(|candidate| candidate.id == item.id)
        .context("item of another definition")?;
    let applies = logic
        .count_rules
        .get(index)
        .is_none_or(|rule| rule.holds(&option_state(options)));
    match &item.count_option {
        Some(option) if applies => u32::try_from(integer(options, option)?)
            .with_context(|| format!("option {option} is negative")),
        _ => Ok(item.count),
    }
}

/// Returns whether a location holds an item in a game with these options:
/// locations in the game of kinds that take part, and original locations of
/// other kinds that keep their vanilla item. Archipelago creates exactly
/// these locations.
pub fn location_filled(
    logic: &Logic,
    options: &HashMap<&str, OptionValue>,
    location: &Location,
) -> bool {
    location_in_game(logic, options, location)
        && (kind_enabled(options, &location.kind)
            || (location.kind == LocationKind::Original && location.vanilla.is_some()))
}

/// Holds the result of a generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated {
    /// Item id by location id.
    pub placement: BTreeMap<u32, u32>,
    /// Key of the start location.
    pub start: String,
    /// Characters of the start roster in slot order; the first one leads.
    pub roster: Vec<Character>,
    /// Keys of the area key items owned from the start, in definition order.
    pub open_keys: Vec<String>,
    /// Boss location id by site location id of the boss shuffle; empty
    /// while the shuffle is off.
    pub boss_map: BTreeMap<u32, u32>,
    /// Placed formation id by site formation id of the enemy shuffle; empty
    /// while the shuffle is off.
    pub formation_map: BTreeMap<u16, u16>,
    /// Area destination by trigger destination of the entrance shuffle;
    /// empty while the shuffle is off.
    pub entrance_map: BTreeMap<u8, u8>,
}

/// Returns the formations that the enemy shuffle can move: the formations of
/// the random encounters without the chocobo and boss formations and without
/// the formations of [`Logic::held_enemies`], which stay at their sites. The
/// [`Formation::pool`] rule decides per game which of them take part.
pub fn formation_pool<'a>(logic: &Logic<'a>) -> Vec<&'a Formation> {
    let definition = logic.definition;
    let held = logic.held_enemies();
    let bosses: BTreeSet<u16> = definition
        .locations
        .iter()
        .filter_map(|location| match &location.binding {
            Binding::Battle(battle) => Some(battle),
            _ => None,
        })
        .flat_map(|battle| battle.formations())
        .collect();
    definition
        .formations
        .iter()
        .filter(|formation| {
            !formation.chocobo
                && !bosses.contains(&formation.id)
                && !formation.enemies.iter().any(|enemy| held.contains(enemy))
        })
        .collect()
}

/// Draws the formations of the enemy shuffle and returns the placed
/// formation id by site formation id.
///
/// The map is a permutation of the formations of the [`formation_pool`]
/// whose [`Formation::pool`] rule holds. Returns an empty map while the
/// `enemy_shuffle` option is off; it then draws no random numbers.
pub fn draw_formation_map(
    logic: &Logic,
    options: &HashMap<&str, OptionValue>,
    rng: &mut SeedRng,
) -> Result<BTreeMap<u16, u16>> {
    if !toggle(options, "enemy_shuffle") {
        return Ok(BTreeMap::new());
    }
    let pools: HashMap<u16, &Rule> = logic
        .definition
        .formations
        .iter()
        .map(|formation| formation.id)
        .zip(&logic.formation_pools)
        .collect();
    let state = option_state(options);
    let pool: Vec<&Formation> = formation_pool(logic)
        .into_iter()
        .filter(|formation| {
            pools
                .get(&formation.id)
                .is_none_or(|rule| rule.holds(&state))
        })
        .collect();
    let sites: Vec<u16> = pool.iter().map(|formation| formation.id).collect();
    let mut placed = sites.clone();
    rng.shuffle(&mut placed);
    Ok(sites.into_iter().zip(placed).collect())
}

/// Draws the bosses of the boss shuffle and returns the boss location id by
/// site location id.
///
/// The shuffle holds the [`Location::shuffled`] boss locations that are in
/// the game and whose [`Location::shuffle_option`] is on, so every boss of the shuffle fights exactly once. Returns an
/// empty map while the `boss_shuffle` option is off; it then draws no random
/// numbers.
pub fn draw_boss_map(
    logic: &Logic,
    options: &HashMap<&str, OptionValue>,
    rng: &mut SeedRng,
) -> BTreeMap<u32, u32> {
    if !toggle(options, "boss_shuffle") {
        return BTreeMap::new();
    }
    let sites: Vec<u32> = logic
        .definition
        .locations
        .iter()
        .filter(|location| {
            location.shuffled()
                && location
                    .shuffle_option()
                    .is_none_or(|key| toggle(options, key))
                && location_in_game(logic, options, location)
        })
        .map(|location| location.id)
        .collect();
    let mut bosses = sites.clone();
    rng.shuffle(&mut bosses);
    sites.into_iter().zip(bosses).collect()
}

/// Draws the areas of the entrance shuffle and returns the area destination
/// by trigger destination.
///
/// The map is a permutation of the [`Definition::world_entrances`] other
/// than the entrance of the start region, which stays so that the first
/// sphere keeps the land region around the start. Every shuffled area
/// returns to the land region of the trigger that leads to it, so the
/// shuffle adds no way that leads only one way. A trigger without an
/// arrival, where the party returns on its vehicle, takes a closed area
/// ([`closed_entrances`]) first, so that no other way leads the party out at
/// that arrival. Returns an empty map while the `entrance_shuffle` option is
/// off; it then draws no random numbers.
pub fn draw_entrance_map(
    definition: &Definition,
    options: &HashMap<&str, OptionValue>,
    rng: &mut SeedRng,
) -> BTreeMap<u8, u8> {
    if !toggle(options, "entrance_shuffle") {
        return BTreeMap::new();
    }
    let start = start_location(definition, options).map(|start| start.region.as_str());
    let pool: Vec<&WorldEntrance> = definition
        .world_entrances
        .iter()
        .filter(|entrance| start != Some(entrance.region.as_str()))
        .collect();
    let closed = closed_entrances(definition);
    let mut map = BTreeMap::new();
    let mut areas: Vec<u8> = pool.iter().map(|entrance| entrance.destination).collect();
    for entrance in pool.iter().filter(|entrance| entrance.arrival.is_none()) {
        let candidates: Vec<usize> = (0..areas.len())
            .filter(|index| areas.get(*index).is_some_and(|area| closed.contains(area)))
            .collect();
        // Validation makes the own area of such a trigger closed, so a
        // candidate is left for each of them.
        if let Some(index) = candidates.get(rng.below(candidates.len())) {
            map.insert(entrance.destination, areas.remove(*index));
        }
    }
    rng.shuffle(&mut areas);
    let triggers: Vec<u8> = pool
        .iter()
        .map(|entrance| entrance.destination)
        .filter(|destination| !map.contains_key(destination))
        .collect();
    map.extend(triggers.into_iter().zip(areas));
    map
}

/// Returns the world entrances whose area is closed: the regions joined to
/// the field side of the entrance by exits outside the world map hold no
/// other world entrance, and no exit from a world map region enters them.
///
/// The party then reaches the area only through the trigger that the
/// shuffle gives it and leaves it only at the arrival of that trigger.
pub fn closed_entrances<'d>(definition: &'d Definition) -> BTreeSet<u8> {
    let world: HashSet<&str> = definition
        .regions
        .iter()
        .filter(|region| region.group == WORLD_GROUP)
        .map(|region| region.key.as_str())
        .collect();
    // Exits outside the world map join regions both ways into groups.
    let mut links: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut entered = HashSet::new();
    // The start region leads to every start location, but only once.
    for region in definition.regions.iter().filter(|region| !region.start) {
        let from = region.key.as_str();
        for exit in &region.exits {
            let to = exit.to.as_str();
            match (world.contains(from), world.contains(to)) {
                (false, false) => {
                    links.entry(from).or_default().push(to);
                    links.entry(to).or_default().push(from);
                }
                (true, false) => {
                    entered.insert(to);
                }
                _ => {}
            }
        }
    }
    let group_of = |start: &'d str| {
        let mut group = HashSet::from([start]);
        let mut open = vec![start];
        while let Some(region) = open.pop() {
            for next in links.get(region).into_iter().flatten() {
                if group.insert(*next) {
                    open.push(*next);
                }
            }
        }
        group
    };
    definition
        .world_entrances
        .iter()
        .filter(|entrance| {
            let group = group_of(entrance.region.as_str());
            let entrances = definition
                .world_entrances
                .iter()
                .filter(|other| group.contains(other.region.as_str()))
                .count();
            entrances == 1 && group.iter().all(|region| !entered.contains(region))
        })
        .map(|entrance| entrance.destination)
        .collect()
}

/// Draws the locked areas and returns the keys of the area key items that
/// the player owns from the start, in definition order.
///
/// The area of the start location is open, so `options` name the drawn
/// location. A group whose toggle option is off
/// is open; otherwise the range option of the group (all areas without one)
/// gives the number of locked areas, drawn from the areas other than the
/// start area. Fails when an option of a group is missing.
pub fn draw_open_keys(
    definition: &Definition,
    options: &HashMap<&str, OptionValue>,
    rng: &mut SeedRng,
) -> Result<Vec<String>> {
    let start_key = start_location(definition, options).map(|start| start.area_key.as_str());
    let mut locked = BTreeSet::new();
    for group in [KeyGroup::Town, KeyGroup::Dungeon, KeyGroup::Midgar] {
        if !toggle(options, group.toggle()) {
            continue;
        }
        let mut lockable: Vec<&str> = definition
            .items
            .iter()
            .filter(|item| matches!(&item.effect, Effect::Key(key) if key.group == group))
            .map(|item| item.key.as_str())
            .filter(|key| Some(*key) != start_key)
            .collect();
        let count = match group.locked_count() {
            Some(option) => usize::try_from(integer(options, option)?).unwrap_or(0),
            None => lockable.len(),
        };
        rng.shuffle(&mut lockable);
        locked.extend(lockable.into_iter().take(count));
    }
    Ok(definition
        .items
        .iter()
        .filter(|item| matches!(item.effect, Effect::Key(_)) && !locked.contains(item.key.as_str()))
        .map(|item| item.key.clone())
        .collect())
}

/// Returns the item keys that the player owns from the start: the character
/// items of the start roster, the keys of the open areas and the items whose
/// start rule holds ([`starts_with`]).
pub fn start_items<'d>(
    logic: &Logic<'d>,
    options: &HashMap<&str, OptionValue>,
    roster: &[Character],
    open_keys: &[String],
) -> HashMap<&'d str, u32> {
    logic
        .definition
        .items
        .iter()
        .enumerate()
        .filter(|(index, item)| {
            matches!(&item.effect, Effect::Character(character) if roster.contains(character))
                || open_keys.contains(&item.key)
                || starts_with(logic, options, *index)
        })
        .map(|(_, item)| (item.key.as_str(), 1))
        .collect()
}

/// Returns whether the start rule of the item at `index` holds for these options.
pub fn starts_with(logic: &Logic, options: &HashMap<&str, OptionValue>, index: usize) -> bool {
    logic
        .start_rules
        .get(index)
        .and_then(Option::as_ref)
        .is_some_and(|rule| rule.holds(&option_state(options)))
}

/// Returns whether the item at `index` opens checks in a game with these
/// options: by its categories or by its progression rule.
pub fn is_progression(
    logic: &Logic,
    options: &HashMap<&str, OptionValue>,
    index: usize,
    item: &Item,
) -> bool {
    item.categories.contains(&Category::Progression)
        || logic
            .progression_rules
            .get(index)
            .and_then(Option::as_ref)
            .is_some_and(|rule| rule.holds(&option_state(options)))
}

/// Returns what owning the start items and collecting every reachable placed item reaches.
pub fn sweep<'d>(
    logic: &Logic<'d>,
    options: &HashMap<&'d str, OptionValue>,
    mut items: HashMap<&'d str, u32>,
    placement: &BTreeMap<u32, u32>,
) -> Reach<'d> {
    let definition = logic.definition;
    let key_of: HashMap<u32, &'d str> = definition
        .items
        .iter()
        .map(|item| (item.id, item.key.as_str()))
        .collect();
    let mut collected = BTreeSet::new();
    loop {
        let reach = logic.reach(&items, options);
        let mut changed = false;
        for location in &definition.locations {
            if collected.contains(&location.id) || !reach.locations.contains(location.key.as_str())
            {
                continue;
            }
            collected.insert(location.id);
            if let Some(key) = placement
                .get(&location.id)
                .and_then(|item| key_of.get(item))
            {
                *items.entry(key).or_insert(0) += 1;
                changed = true;
            }
        }
        if !changed {
            return reach;
        }
    }
}

/// Generates the start roster and the placement of a seed.
///
/// Fails when the options are inconsistent, when the progression items do
/// not fit the open locations, when the goal is out of reach with every
/// item, or when no attempt reaches the goal. The options mix into the
/// seed, so a seed number gives the same placement only with the same options
/// that enter the placement.
pub fn generate<'d>(
    logic: &Logic<'d>,
    options: &HashMap<&'d str, OptionValue>,
    seed: u64,
) -> Result<Generated> {
    let definition = logic.definition;
    for (needed, total) in LIMITS {
        if integer(options, needed)? > integer(options, total)? {
            bail!("option {needed} is above {total}");
        }
    }

    // Disabled original locations keep their vanilla item.
    let id_of: HashMap<&str, u32> = definition
        .items
        .iter()
        .map(|item| (item.key.as_str(), item.id))
        .collect();
    let mut fixed = BTreeMap::new();
    let mut open = Vec::new();
    // Options outside the placement keep their default here, so they do not change it.
    let named = options
        .iter()
        .filter(|(key, _)| {
            !definition
                .options
                .iter()
                .any(|option| option.key == **key && !option.placement)
        })
        .map(|(key, value)| (key.to_string(), value.clone()))
        .collect();
    // FNV-1a over the share code, which holds the version, the seed and every
    // option that enters the placement.
    let mixed = encode_share(definition, seed, &named)
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let mut rng = SeedRng::new(mixed);
    // The rules test the drawn location from here on.
    let location = draw_start(definition, options, &mut rng)?;
    let options = &with_start(options, &location);
    let roster = draw_roster(options, &mut rng)?;
    let open_keys = draw_open_keys(definition, options, &mut rng)?;
    let boss_map = draw_boss_map(logic, options, &mut rng);
    let formation_map = draw_formation_map(logic, options, &mut rng)?;
    let placed = logic.with_bosses(&boss_map).with_formations(&formation_map);
    let logic = &placed;
    let start = start_items(logic, options, &roster, &open_keys);
    for location in &definition.locations {
        if !location_in_game(logic, options, location) {
            continue;
        }
        if kind_enabled(options, &location.kind) {
            open.push(location.id);
        } else if location.kind == LocationKind::Original {
            if let Some(item) = location.vanilla.as_deref().and_then(|key| id_of.get(key)) {
                fixed.insert(location.id, *item);
            }
        }
    }

    let mut progression = Vec::new();
    let mut unique = Vec::new();
    let mut filler = Vec::new();
    let mut traps = Vec::new();
    let state = option_state(options);
    for (index, (item, pool)) in definition.items.iter().zip(&logic.pools).enumerate() {
        if !pool.holds(&state) || start.contains_key(item.key.as_str()) {
            continue;
        }
        // Characters that are off do not exist, so their items leave the pool too.
        if let Effect::Character(character) = &item.effect {
            if !character_enabled(options, character) {
                continue;
            }
        }
        let count = item_count(logic, options, item)?;
        if is_progression(logic, options, index, item) {
            progression.extend((0..count).map(|_| item.id));
        } else if item.categories.contains(&Category::Unique) {
            unique.extend((0..count).map(|_| item.id));
        }
        if item.categories.contains(&Category::Filler) {
            filler.push(item.id);
        }
        if let Effect::Trap(trap) = &item.effect {
            let weight = u32::try_from(integer(options, &format!("trap_weight_{}", trap.key()))?)
                .unwrap_or(0);
            if weight > 0 {
                traps.push((item.id, weight));
            }
        }
    }
    let fillers = Fillers {
        filler,
        traps,
        trap_percent: usize::try_from(integer(options, "trap_percent")?).unwrap_or(0),
    };
    // A vanilla item that a disabled location keeps leaves the pool once.
    for item in fixed.values() {
        if let Some(position) = unique.iter().position(|candidate| candidate == item) {
            unique.remove(position);
        }
    }
    if progression.len() > open.len() {
        bail!(
            "{} progression items do not fit {} open locations",
            progression.len(),
            open.len()
        );
    }
    if fillers.filler.is_empty() {
        bail!("the definition has no filler items");
    }

    // Owning the whole pool must reach the goal, or no fill can.
    let mut everything = start.clone();
    for item in progression.iter().chain(&unique).chain(fixed.values()) {
        if let Some(key) = definition
            .items
            .iter()
            .find(|candidate| candidate.id == *item)
        {
            *everything.entry(key.key.as_str()).or_insert(0) += 1;
        }
    }
    if !logic.reach(&everything, options).events.contains(VICTORY) {
        bail!("the goal is not reachable with these options, even with every item");
    }

    // An entrance map can leave the start in a small land region whose
    // areas are locked, so the shuffle draws more maps.
    let attempts = if toggle(options, "entrance_shuffle") {
        ATTEMPTS * ENTRANCE_ATTEMPT_FACTOR
    } else {
        ATTEMPTS
    };
    for _ in 0..attempts {
        // A drawn entrance map can leave the goal out of reach, so each
        // attempt draws its own.
        let entrance_map = draw_entrance_map(definition, options, &mut rng);
        let shuffled = logic.with_entrances(&entrance_map);
        if let Some(placement) = attempt(
            &shuffled,
            options,
            &mut rng,
            &start,
            &fixed,
            &open,
            &progression,
            &unique,
            &fillers,
        ) {
            return Ok(Generated {
                placement,
                start: location,
                roster,
                open_keys,
                boss_map,
                formation_map,
                entrance_map,
            });
        }
    }
    bail!("no placement reached the goal in {attempts} attempts")
}

/// Holds the traps and the items that fill the locations that progression
/// and unique items leave.
struct Fillers {
    /// Filler items; drawn evenly.
    filler: Vec<u32>,
    /// Trap items with their weights, all above 0.
    traps: Vec<(u32, u32)>,
    /// Share of the open locations that hold traps, in percent.
    trap_percent: usize,
}

impl Fillers {
    /// Draws a trap by the weights; `None` when every trap weight is 0.
    fn draw_trap(&self, rng: &mut SeedRng) -> Option<u32> {
        let total: u32 = self.traps.iter().map(|(_, weight)| weight).sum();
        if total == 0 {
            return None;
        }
        let mut pick = u32::try_from(rng.below(total as usize)).unwrap_or(0);
        for (item, weight) in &self.traps {
            if pick < *weight {
                return Some(*item);
            }
            pick -= weight;
        }
        None
    }
}

/// Runs one fill attempt; returns `None` when it cannot place or reach the goal.
#[allow(clippy::too_many_arguments)]
fn attempt<'d>(
    logic: &Logic<'d>,
    options: &HashMap<&'d str, OptionValue>,
    rng: &mut SeedRng,
    start: &HashMap<&'d str, u32>,
    fixed: &BTreeMap<u32, u32>,
    open: &[u32],
    progression: &[u32],
    unique: &[u32],
    fillers: &Fillers,
) -> Option<BTreeMap<u32, u32>> {
    let definition = logic.definition;
    let key_of: HashMap<u32, &'d str> = definition
        .items
        .iter()
        .map(|item| (item.id, item.key.as_str()))
        .collect();
    let key_of_location: HashMap<u32, &str> = definition
        .locations
        .iter()
        .map(|location| (location.id, location.key.as_str()))
        .collect();
    let mut placement = fixed.clone();
    let mut remaining: Vec<u32> = progression.to_vec();
    rng.shuffle(&mut remaining);

    while let Some(item) = remaining.pop() {
        let mut assumed = start.clone();
        for other in &remaining {
            if let Some(key) = key_of.get(other) {
                *assumed.entry(key).or_insert(0) += 1;
            }
        }
        let reach = sweep(logic, options, assumed, &placement);
        let candidates: Vec<u32> = open
            .iter()
            .copied()
            .filter(|location| !placement.contains_key(location))
            .filter(|location| {
                key_of_location
                    .get(location)
                    .is_some_and(|key| reach.locations.contains(key))
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        placement.insert(candidates[rng.below(candidates.len())], item);
    }

    let mut rest: Vec<u32> = open
        .iter()
        .copied()
        .filter(|location| !placement.contains_key(location))
        .collect();
    rng.shuffle(&mut rest);
    // Traps take their share of the open locations before the unique items,
    // so the share holds however many unique items the pool has.
    let trap_count = (open.len() * fillers.trap_percent / 100).min(rest.len());
    let mut pool: Vec<u32> = (0..trap_count)
        .map_while(|_| fillers.draw_trap(rng))
        .collect();
    let mut unique = unique.to_vec();
    rng.shuffle(&mut unique);
    unique.truncate(rest.len() - pool.len());
    pool.extend(unique);
    while pool.len() < rest.len() {
        pool.push(fillers.filler[rng.below(fillers.filler.len())]);
    }
    placement.extend(rest.into_iter().zip(pool));

    sweep(logic, options, start.clone(), &placement)
        .events
        .contains(VICTORY)
        .then_some(placement)
}
