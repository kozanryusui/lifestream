//! Computes what an item set reaches under the rules of the definition.
//!
//! [`Logic::new`] parses every rule of a validated [`Definition`] once.
//! [`Logic::reach`] grows the reachable regions, events and locations from the
//! start region until nothing changes. The generator, the tracker and the
//! hint texts all use this one evaluation, so they follow the same rules as
//! the Archipelago generation.
//!
//! The boss shuffle moves boss fights to other sites. [`Logic::with_bosses`]
//! gives each moved boss location the region and the rule of its site.
//!
//! The enemy shuffle moves random encounter formations to the encounter slots
//! of others. [`Logic::with_formations`] gives each moved formation the
//! sources of its site, so the enemy events follow the formations.

use crate::definition::{
    enemy_event_key, Definition, Derived, Effect, EncounterSource, Location, LocationKind,
    OptionKind, RANDOM_BATTLES,
};
use crate::rule::{OptionValue, Rule, State};

use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Holds a definition with its parsed rules.
#[derive(Clone)]
pub struct Logic<'d> {
    /// The definition.
    pub definition: &'d Definition,
    /// Rule of each exit, by region index and exit index.
    pub exits: Vec<Vec<Rule>>,
    /// Rule of each location, by location index.
    pub locations: Vec<Rule>,
    /// Rule of each event, by event index.
    pub events: Vec<Rule>,
    /// Pool rule of each item, by item index; tests options only.
    pub pools: Vec<Rule>,
    /// Rule of each item that decides whether its count option applies, by
    /// item index; tests options only.
    pub count_rules: Vec<Rule>,
    /// Rule of each item that makes it a start item, by item index; tests
    /// options only. An item without a start rule never starts.
    pub start_rules: Vec<Option<Rule>>,
    /// Rule of each item that makes it progression, by item index; tests
    /// options only. An item without the rule follows its categories.
    pub progression_rules: Vec<Option<Rule>>,
    /// Pool rule of each location, by location index; tests options only.
    pub location_pools: Vec<Rule>,
    /// Visibility rule of each option in the options window, by option index; tests options only.
    pub option_visibility: Vec<Rule>,
    /// Index of the location whose region and rule apply, by location index:
    /// the site of the fight for a boss that the boss shuffle moves, else
    /// the location itself.
    pub sites: Vec<usize>,
    /// Rule of the sources of each formation, by formation index.
    pub formation_rules: Vec<Rule>,
    /// Pool rule of each formation, by formation index; tests options only.
    pub formation_pools: Vec<Rule>,
    /// Pool rule of each event, by event index; tests options only.
    pub event_pools: Vec<Rule>,
    /// Index of the formation whose sources apply, by formation index: the
    /// site of a formation that the enemy shuffle moves, else the formation
    /// itself.
    pub formation_sites: Vec<usize>,
    /// Rule of entering the area of each world entrance, by index in
    /// [`Definition::world_entrances`].
    pub entrance_rules: Vec<Rule>,
    /// Index of the world entrance whose area each trigger enters, by
    /// trigger index in [`Definition::world_entrances`]: the area of the
    /// entrance shuffle, else the trigger itself.
    pub entrance_areas: Vec<usize>,
}

/// Lists what an item set reaches.
#[derive(Debug, Default)]
pub struct Reach<'d> {
    /// Reachable region keys.
    pub regions: HashSet<&'d str>,
    /// Reachable location keys.
    pub locations: HashSet<&'d str>,
    /// Reached event keys.
    pub events: HashSet<&'d str>,
}

impl<'d> Logic<'d> {
    /// Parses the rules of the definition.
    pub fn new(definition: &'d Definition) -> Result<Self> {
        let parse = |text: &Option<String>, owner: &str| {
            Rule::parse(text.as_deref().unwrap_or("")).with_context(|| owner.to_string())
        };
        let exits = definition
            .regions
            .iter()
            .map(|region| {
                region
                    .exits
                    .iter()
                    .map(|exit| {
                        parse(
                            &exit.requires,
                            &format!("exit {} -> {}", region.key, exit.to),
                        )
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        let locations = definition
            .locations
            .iter()
            .map(|location| parse(&location.requires, &format!("location {}", location.key)))
            .collect::<Result<Vec<_>>>()?;
        let events = definition
            .events
            .iter()
            .map(|event| parse(&event.requires, &format!("event {}", event.key)))
            .collect::<Result<Vec<_>>>()?;
        let event_pools = definition
            .events
            .iter()
            .map(|event| parse(&event.pool, &format!("pool of event {}", event.key)))
            .collect::<Result<Vec<_>>>()?;
        let pools = definition
            .items
            .iter()
            .map(|item| parse(&item.pool, &format!("item {}", item.key)))
            .collect::<Result<Vec<_>>>()?;
        let count_rules = definition
            .items
            .iter()
            .map(|item| parse(&item.count_when, &format!("count of item {}", item.key)))
            .collect::<Result<Vec<_>>>()?;
        let optional = |rule: &Option<String>, what: String| {
            rule.as_deref()
                .map(|rule| Rule::parse(rule).context(what))
                .transpose()
        };
        let start_rules = definition
            .items
            .iter()
            .map(|item| optional(&item.start, format!("start of item {}", item.key)))
            .collect::<Result<Vec<_>>>()?;
        let progression_rules = definition
            .items
            .iter()
            .map(|item| {
                optional(
                    &item.progression_when,
                    format!("progression of item {}", item.key),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let option_visibility = definition
            .options
            .iter()
            .map(|option| {
                parse(
                    &option.visible,
                    &format!("visibility of option {}", option.key),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let location_pools = definition
            .locations
            .iter()
            .map(|location| {
                parse(
                    &location.pool,
                    &format!("pool of location {}", location.key),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let sites = (0..definition.locations.len()).collect();
        let random_battles = Rule::parse(RANDOM_BATTLES).context("random battle rule")?;
        let formation_rules = definition
            .formations
            .iter()
            .map(|formation| {
                formation
                    .sources
                    .iter()
                    .map(|source| {
                        let region = Rule::Region(source.region.clone());
                        match &source.requires {
                            Some(requires) => Rule::parse(requires)
                                .map(|rule| Rule::And(vec![region, rule]))
                                .with_context(|| format!("source of formation {}", formation.id)),
                            None => Ok(region),
                        }
                    })
                    .collect::<Result<Vec<_>>>()
                    // A random battle formation needs random battles.
                    .map(|sources| Rule::And(vec![random_battles.clone(), Rule::Or(sources)]))
            })
            .collect::<Result<Vec<_>>>()?;
        let formation_pools = definition
            .formations
            .iter()
            .map(|formation| {
                parse(
                    &formation.pool,
                    &format!("pool of formation {}", formation.id),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let formation_sites = (0..definition.formations.len()).collect();
        let entrance_rules = definition
            .world_entrances
            .iter()
            .map(|entrance| {
                parse(
                    &entrance.requires,
                    &format!("world entrance {}", entrance.destination),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let entrance_areas = (0..definition.world_entrances.len()).collect();
        let mut logic = Self {
            definition,
            exits,
            locations,
            events,
            pools,
            count_rules,
            start_rules,
            progression_rules,
            location_pools,
            option_visibility,
            sites,
            formation_rules,
            formation_pools,
            event_pools,
            formation_sites,
            entrance_rules,
            entrance_areas,
        };
        logic.place_enemies();
        Ok(logic)
    }

    /// Returns the logic with the formations of the enemy shuffle at their
    /// sites.
    ///
    /// `formation_map` holds the placed formation id by site formation id;
    /// an empty map keeps every formation at its own sources. Ids that the
    /// definition does not list are ignored.
    pub fn with_formations(&self, formation_map: &BTreeMap<u16, u16>) -> Self {
        let index_of = |id: u16| {
            self.definition
                .formations
                .iter()
                .position(|formation| formation.id == id)
        };
        let mut placed = self.clone();
        for (site, formation) in formation_map {
            if let (Some(site), Some(formation)) = (index_of(*site), index_of(*formation)) {
                if let Some(cell) = placed.formation_sites.get_mut(formation) {
                    *cell = site;
                }
            }
        }
        placed.place_enemies();
        placed
    }

    /// Sets the rule of each enemy event: a source of a placed formation with
    /// the enemy holds.
    fn place_enemies(&mut self) {
        for (enemy, event) in &self.definition.enemy_events {
            let parts = self
                .definition
                .formations
                .iter()
                .zip(&self.formation_sites)
                .filter(|(formation, _)| formation.enemies.contains(enemy))
                .filter_map(|(_, site)| self.formation_rules.get(*site).cloned())
                .collect();
            if let Some(rule) = self.events.get_mut(*event) {
                *rule = Rule::Or(parts);
            }
        }
    }

    /// Returns the sources whose random encounters contain the enemy, after
    /// the enemy shuffle.
    pub fn enemy_sources(&self, enemy: u16) -> impl Iterator<Item = &'d EncounterSource> + '_ {
        let definition = self.definition;
        definition
            .formations
            .iter()
            .zip(&self.formation_sites)
            .filter(move |(formation, _)| formation.enemies.contains(&enemy))
            .filter_map(move |(_, site)| definition.formations.get(*site))
            .flat_map(|site| &site.sources)
    }

    /// Returns the enemies that must stay at their sites for progression.
    ///
    /// Enemy drops, steals, Morph and Enemy Skill checks follow shuffled formations.
    /// Other requirements keep their sources in place, such as the Ghost
    /// Ship for the Guide Book.
    pub fn held_enemies(&self) -> BTreeSet<u16> {
        let keys: HashMap<String, u16> = self
            .definition
            .enemy_events
            .iter()
            .map(|(enemy, _)| (enemy_event_key(*enemy), *enemy))
            .collect();
        let locations = self
            .definition
            .locations
            .iter()
            .zip(&self.locations)
            .filter(|(location, _)| {
                !matches!(
                    location.kind,
                    LocationKind::Enemy
                        | LocationKind::EnemySteal
                        | LocationKind::EnemyMorph
                        | LocationKind::EnemySkill
                )
            })
            .map(|(_, rule)| rule);
        let mut enemies = BTreeSet::new();
        for rule in self
            .exits
            .iter()
            .flatten()
            .chain(&self.events)
            .chain(locations)
        {
            rule.visit(&mut |part| {
                if let Rule::Event(key) = part {
                    enemies.extend(keys.get(key));
                }
            });
        }
        enemies
    }

    /// Returns the logic with the bosses of the boss shuffle at their sites.
    ///
    /// `boss_map` holds the boss location id by site location id; an empty
    /// map keeps every fight at its own site. Ids of other definitions are
    /// ignored.
    pub fn with_bosses(&self, boss_map: &BTreeMap<u32, u32>) -> Self {
        let index_of = |id: u32| {
            self.definition
                .locations
                .iter()
                .position(|location| location.id == id)
        };
        let mut placed = self.clone();
        for (site, boss) in boss_map {
            if let (Some(site), Some(boss)) = (index_of(*site), index_of(*boss)) {
                if let Some(cell) = placed.sites.get_mut(boss) {
                    *cell = site;
                }
            }
        }
        placed
    }

    /// Returns the logic with the areas of the entrance shuffle.
    ///
    /// `entrance_map` holds the area destination by trigger destination; an
    /// empty map keeps every trigger at its own area. Destinations that
    /// [`Definition::world_entrances`] does not list are ignored.
    pub fn with_entrances(&self, entrance_map: &BTreeMap<u8, u8>) -> Self {
        let index_of = |destination: u8| {
            self.definition
                .world_entrances
                .iter()
                .position(|entrance| entrance.destination == destination)
        };
        let mut placed = self.clone();
        for (trigger, area) in entrance_map {
            if let (Some(trigger), Some(area)) = (index_of(*trigger), index_of(*area)) {
                if let Some(cell) = placed.entrance_areas.get_mut(trigger) {
                    *cell = area;
                }
            }
        }
        placed
    }

    /// Returns the location whose region and rule apply to the location at
    /// `index`: its site in the boss shuffle, else the location itself.
    pub fn site(&self, index: usize) -> Option<&'d Location> {
        self.sites
            .get(index)
            .and_then(|site| self.definition.locations.get(*site))
    }

    /// Returns the default value of every option.
    pub fn default_options(&self) -> HashMap<&'d str, OptionValue> {
        self.definition
            .options
            .iter()
            .map(|option| {
                let value = match &option.kind {
                    OptionKind::Toggle { default } => OptionValue::Integer(i64::from(*default)),
                    OptionKind::Choice { default, .. } => OptionValue::Text(default.clone()),
                    OptionKind::Range { default, .. } => OptionValue::Integer(*default),
                };
                (option.key.as_str(), value)
            })
            .collect()
    }

    /// Returns the regions, events and locations that the items reach.
    ///
    /// `items` holds item counts by item key; `options` holds option values
    /// by key, toggles as 0 or 1.
    pub fn reach(
        &self,
        items: &HashMap<&'d str, u32>,
        options: &HashMap<&'d str, OptionValue>,
    ) -> Reach<'d> {
        let definition = self.definition;
        let mut state = State {
            items: items.clone(),
            options: options.clone(),
            ..State::default()
        };
        state.regions.extend(
            definition
                .regions
                .iter()
                .filter(|region| region.start)
                .map(|region| region.key.as_str()),
        );
        loop {
            let mut changed = false;
            for derived in &definition.derived {
                let count = self.derived_count(&derived.source, items, &state);
                state.items.insert(derived.key.as_str(), count);
            }
            for (region, rules) in definition.regions.iter().zip(&self.exits) {
                if !state.regions.contains(region.key.as_str()) {
                    continue;
                }
                for (exit, rule) in region.exits.iter().zip(rules) {
                    if !state.regions.contains(exit.to.as_str()) && rule.holds(&state) {
                        state.regions.insert(exit.to.as_str());
                        changed = true;
                    }
                }
            }
            // A trigger leads into the region of its area under the rule of
            // the area, and the area back to the arrival of the trigger.
            for (trigger, area) in definition.world_entrances.iter().zip(&self.entrance_areas) {
                let (Some(entered), Some(rule)) = (
                    definition.world_entrances.get(*area),
                    self.entrance_rules.get(*area),
                ) else {
                    continue;
                };
                let region = entered.region.as_str();
                if !state.regions.contains(region)
                    && trigger
                        .from
                        .iter()
                        .any(|from| state.regions.contains(from.as_str()))
                    && rule.holds(&state)
                {
                    state.regions.insert(region);
                    changed = true;
                }
                if let Some(arrival) = &trigger.arrival {
                    if state.regions.contains(region) && state.regions.insert(arrival.as_str()) {
                        changed = true;
                    }
                }
            }
            for (event, rule) in definition.events.iter().zip(&self.events) {
                if !state.events.contains(event.key.as_str())
                    && state.regions.contains(event.region.as_str())
                    && rule.holds(&state)
                {
                    state.events.insert(event.key.as_str());
                    changed = true;
                }
            }
            for (location, site) in definition.locations.iter().zip(&self.sites) {
                // A moved boss takes the region and the rule of its site.
                let (Some(region), Some(rule)) = (
                    definition
                        .locations
                        .get(*site)
                        .map(|site| site.region.as_str()),
                    self.locations.get(*site),
                ) else {
                    continue;
                };
                if !state.locations.contains(location.key.as_str())
                    && state.regions.contains(region)
                    && rule.holds(&state)
                {
                    state.locations.insert(location.key.as_str());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Reach {
            regions: state.regions,
            locations: state.locations,
            events: state.events,
        }
    }

    /// Returns the value of a derived count in the current state.
    fn derived_count(&self, source: &Derived, items: &HashMap<&'d str, u32>, state: &State) -> u32 {
        let definition = self.definition;
        let reached = |filter: &dyn Fn(&Location) -> bool| {
            definition
                .locations
                .iter()
                .filter(|location| filter(location))
                .filter(|location| state.locations.contains(location.key.as_str()))
                .count() as u32
        };
        match source {
            Derived::Bosses => reached(&|location| location.kind == LocationKind::Boss),
            Derived::Group(group) => {
                reached(&|location| location.group.as_deref() == Some(group.as_str()))
            }
            Derived::Characters => definition
                .items
                .iter()
                .filter(|item| matches!(item.effect, Effect::Character(_)))
                .map(|item| items.get(item.key.as_str()).copied().unwrap_or(0))
                .sum(),
        }
    }

    /// Calls `visit` with the owner and rule of every exit, location and event.
    pub fn rules(&self, mut visit: impl FnMut(String, &Rule)) {
        for (region, rules) in self.definition.regions.iter().zip(&self.exits) {
            for (exit, rule) in region.exits.iter().zip(rules) {
                visit(format!("exit {} -> {}", region.key, exit.to), rule);
            }
        }
        for (entrance, rule) in self
            .definition
            .world_entrances
            .iter()
            .zip(&self.entrance_rules)
        {
            visit(format!("world entrance {}", entrance.destination), rule);
        }
        for (location, rule) in self.definition.locations.iter().zip(&self.locations) {
            visit(format!("location {}", location.key), rule);
        }
        for (event, rule) in self.definition.events.iter().zip(&self.events) {
            visit(format!("event {}", event.key), rule);
        }
        for (item, rule) in self.definition.items.iter().zip(&self.pools) {
            visit(format!("pool of item {}", item.key), rule);
        }
        for (location, rule) in self.definition.locations.iter().zip(&self.location_pools) {
            visit(format!("pool of location {}", location.key), rule);
        }
        for (event, rule) in self.definition.events.iter().zip(&self.event_pools) {
            visit(format!("pool of event {}", event.key), rule);
        }
        for (formation, rule) in self.definition.formations.iter().zip(&self.formation_pools) {
            visit(format!("pool of formation {}", formation.id), rule);
        }
        for (option, rule) in self.definition.options.iter().zip(&self.option_visibility) {
            visit(format!("visibility of option {}", option.key), rule);
        }
    }
}
