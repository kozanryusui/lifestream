//! Checks the references and ids of a definition.
//!
//! [`validate`] checks what the definition alone can show: unique keys, ids
//! and names, one exit per region and destination, known references in
//! every rule and binding, valid raw ids of
//! the effects, area key entrances in 1 to 64 that no other key lists, world
//! entrances in 1 to 64 with known regions, one
//! start region, start locations with an area key item, their options and a
//! place for every vehicle, location ids below the stable and hint signals of `SIGNAL`
//! and unique hint ids. The checks against the game data and the patches run
//! in `tools randomizer build`.

use crate::definition::{
    Binding, Definition, Effect, OptionKind, HINT_SIGNAL_BASE, MAX_GP, STATE_SIGNAL_BASE,
};
use crate::generate::closed_entrances;
use crate::logic::Logic;
use crate::rule::{OptionValue, Rule};
use crate::start_location::{random_option, vehicle_place, RANDOM_START, START_OPTION};

use anyhow::{bail, Result};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Highest vanilla item id: the last accessory.
const MAX_ITEM_ID: u16 = 0x13F;

/// Highest vanilla materia id.
const MAX_MATERIA_ID: u8 = 0x7F;

/// Number of vanilla key item bits.
const KEY_ITEM_BITS: u8 = 64;

/// Highest world map field destination; destinations count from 1.
const MAX_WORLD_DESTINATION: u8 = 64;

/// Highest formation id.
const MAX_FORMATION: u16 = 1023;

/// Reports every value that appears more than once.
fn unique(problems: &mut Vec<String>, what: &str, values: impl Iterator<Item = String>) {
    let mut seen = HashSet::new();
    for value in values {
        if !seen.insert(value.clone()) {
            problems.push(format!("duplicate {what} {value}"));
        }
    }
}

/// Checks the definition and fails with every problem found.
pub fn validate(definition: &Definition) -> Result<()> {
    let mut problems = Vec::new();
    unique(
        &mut problems,
        "item key",
        definition.items.iter().map(|item| item.key.clone()),
    );
    unique(
        &mut problems,
        "item id",
        definition.items.iter().map(|item| item.id.to_string()),
    );
    unique(
        &mut problems,
        "item name",
        definition.items.iter().map(|item| item.name.clone()),
    );
    unique(
        &mut problems,
        "location key",
        definition
            .locations
            .iter()
            .map(|location| location.key.clone()),
    );
    unique(
        &mut problems,
        "location id",
        definition
            .locations
            .iter()
            .map(|location| location.id.to_string()),
    );
    unique(
        &mut problems,
        "location name",
        definition
            .locations
            .iter()
            .map(|location| location.name.clone()),
    );
    unique(
        &mut problems,
        "region key",
        definition.regions.iter().map(|region| region.key.clone()),
    );
    unique(
        &mut problems,
        "region name",
        definition.regions.iter().map(|region| region.name.clone()),
    );
    unique(
        &mut problems,
        "event key",
        definition.events.iter().map(|event| event.key.clone()),
    );
    unique(
        &mut problems,
        "option key",
        definition.options.iter().map(|option| option.key.clone()),
    );
    unique(
        &mut problems,
        "hint id",
        definition.hints.iter().map(|hint| hint.id.to_string()),
    );
    for hint in &definition.hints {
        if hint.id == 0 || hint.id > u16::MAX - HINT_SIGNAL_BASE {
            problems.push(format!(
                "hint {} needs an id from 1 to {}",
                hint.key,
                u16::MAX - HINT_SIGNAL_BASE
            ));
        }
    }
    for option in &definition.options {
        if let OptionKind::Choice {
            values,
            default,
            labels,
        } = &option.kind
        {
            if !values.contains(default) {
                problems.push(format!(
                    "option {} has the unknown default {default}",
                    option.key
                ));
            }
            if !option.value_help.is_empty() && option.value_help.len() != values.len() {
                problems.push(format!(
                    "option {} has {} value help texts for {} values",
                    option.key,
                    option.value_help.len(),
                    values.len()
                ));
            }
            if !labels.is_empty() && labels.len() != values.len() {
                problems.push(format!(
                    "option {} has {} labels for {} values",
                    option.key,
                    labels.len(),
                    values.len()
                ));
            }
        }
    }

    let items: HashSet<&str> = definition
        .items
        .iter()
        .map(|item| item.key.as_str())
        .chain(
            definition
                .derived
                .iter()
                .map(|derived| derived.key.as_str()),
        )
        .collect();
    let regions: HashSet<&str> = definition
        .regions
        .iter()
        .map(|region| region.key.as_str())
        .collect();
    let locations: HashSet<&str> = definition
        .locations
        .iter()
        .map(|location| location.key.as_str())
        .collect();
    let events: HashSet<&str> = definition
        .events
        .iter()
        .map(|event| event.key.as_str())
        .collect();
    let options: HashMap<&str, &OptionKind> = definition
        .options
        .iter()
        .map(|option| (option.key.as_str(), &option.kind))
        .collect();

    match definition
        .regions
        .iter()
        .filter(|region| region.start)
        .count()
    {
        1 => {}
        count => problems.push(format!("{count} start regions; exactly one region starts")),
    }
    for region in &definition.regions {
        // Archipelago names an exit after its source and destination.
        unique(
            &mut problems,
            &format!("exit of region {} to", region.key),
            region.exits.iter().map(|exit| exit.to.clone()),
        );
        for exit in &region.exits {
            if !regions.contains(exit.to.as_str()) {
                problems.push(format!(
                    "region {} exits to unknown region {}",
                    region.key, exit.to
                ));
            }
        }
    }
    for start in &definition.start_locations {
        if !regions.contains(start.region.as_str()) {
            problems.push(format!(
                "start location {} is in unknown region {}",
                start.key, start.region
            ));
        }
        let is_key = |key: &str| {
            definition
                .items
                .iter()
                .any(|item| item.key == key && matches!(item.effect, Effect::Key(_)))
        };
        if !is_key(&start.area_key) {
            problems.push(format!(
                "start location {} names {}, which is no area key item",
                start.key, start.area_key
            ));
        }
        for key in start
            .early
            .iter()
            .filter(|key| !items.contains(key.as_str()))
        {
            problems.push(format!(
                "start location {} names unknown item {key}",
                start.key
            ));
        }
        if !options.contains_key(random_option(&start.key).as_str()) {
            problems.push(format!(
                "start location {} has no option {}",
                start.key,
                random_option(&start.key)
            ));
        }
    }
    let starts: BTreeSet<&str> = definition
        .start_locations
        .iter()
        .map(|start| start.key.as_str())
        .collect();
    match options.get(START_OPTION) {
        Some(OptionKind::Choice { values, .. })
            if values.iter().map(String::as_str).collect::<BTreeSet<_>>()
                == starts.iter().copied().chain([RANDOM_START]).collect() => {}
        _ => problems.push(format!(
            "option {START_OPTION} needs the values {RANDOM_START} and every start location"
        )),
    }
    for place in &definition.vehicle_places {
        for start in place
            .starts
            .iter()
            .filter(|start| !starts.contains(start.as_str()))
        {
            problems.push(format!(
                "a place of the {:?} names unknown start location {start}",
                place.vehicle
            ));
        }
    }
    for start in &starts {
        for item in &definition.items {
            if let Effect::Vehicle(vehicle) = &item.effect {
                if vehicle_place(definition, vehicle, start).is_none() {
                    problems.push(format!(
                        "{} has no place for start location {start}",
                        item.name
                    ));
                }
            }
        }
    }
    unique(
        &mut problems,
        "world entrance destination",
        definition
            .world_entrances
            .iter()
            .map(|entrance| entrance.destination.to_string()),
    );
    for entrance in &definition.world_entrances {
        let named = entrance
            .from
            .iter()
            .chain([&entrance.region])
            .chain(entrance.arrival.as_ref());
        for key in named.filter(|key| !regions.contains(key.as_str())) {
            problems.push(format!(
                "world entrance {} names unknown region {key}",
                entrance.destination
            ));
        }
        if !(1..=64).contains(&entrance.destination) {
            problems.push(format!(
                "world entrance {} lies outside 1 to 64",
                entrance.destination
            ));
        }
    }
    // The draw gives a trigger without an arrival a closed area; its own
    // area must be one, so that each such trigger finds one.
    let closed = closed_entrances(definition);
    for entrance in &definition.world_entrances {
        if entrance.arrival.is_none() && !closed.contains(&entrance.destination) {
            problems.push(format!(
                "world entrance {} has no arrival, but other ways enter its area",
                entrance.destination
            ));
        }
    }
    for event in &definition.events {
        if !regions.contains(event.region.as_str()) {
            problems.push(format!(
                "event {} is in unknown region {}",
                event.key, event.region
            ));
        }
    }
    let sources = definition
        .formations
        .iter()
        .map(|formation| (format!("formation {}", formation.id), &formation.sources))
        .chain(
            definition
                .fights
                .iter()
                .map(|fight| (format!("fight {}", fight.key), &fight.sources)),
        );
    for (owner, sources) in sources {
        for source in sources
            .iter()
            .filter(|source| !regions.contains(source.region.as_str()))
        {
            problems.push(format!(
                "{owner} has a source in unknown region {}",
                source.region
            ));
        }
    }
    for encounters in &definition.encounters {
        if !regions.contains(encounters.region.as_str()) {
            problems.push(format!(
                "encounter areas of unknown region {}",
                encounters.region
            ));
        }
    }
    // An entrance or exit that two items list fails the second item. Area
    // keys list their exits in the key effect; only key items list item
    // gateways.
    let mut locked_entrances = HashSet::new();
    let mut locked_gateways = HashSet::new();
    for item in &definition.items {
        if item.id == 0 || item.count == 0 {
            problems.push(format!("item {} needs an id and a count above 0", item.key));
        }
        let valid = match &item.effect {
            Effect::Item(id) => *id <= MAX_ITEM_ID,
            Effect::ItemPack(pack) => pack.item <= MAX_ITEM_ID && (1..=99).contains(&pack.amount),
            Effect::Materia(id) => *id <= MAX_MATERIA_ID,
            Effect::KeyItem(bit) => *bit < KEY_ITEM_BITS,
            Effect::Gp(amount) => *amount <= MAX_GP,
            Effect::Flag(flag) => (1..=5).contains(&flag.bank) && flag.bit <= 7,
            Effect::Key(key) => {
                key.entrances.iter().all(|entrance| {
                    (1..=MAX_WORLD_DESTINATION).contains(entrance)
                        && locked_entrances.insert(*entrance)
                }) && key
                    .gateways
                    .iter()
                    .all(|gateway| locked_gateways.insert((gateway.field.clone(), gateway.exit)))
            }
            _ => true,
        } && (item.gateways.is_empty() || matches!(item.effect, Effect::KeyItem(_)))
            && item
                .gateways
                .iter()
                .all(|gateway| locked_gateways.insert((gateway.field.clone(), gateway.exit)));
        if !valid {
            problems.push(format!(
                "item {} has an invalid effect {:?}",
                item.key, item.effect
            ));
        }
    }
    for location in &definition.locations {
        if !regions.contains(location.region.as_str()) {
            problems.push(format!(
                "location {} is in unknown region {}",
                location.key, location.region
            ));
        }
        if let Some(vanilla) = &location.vanilla {
            if !items.contains(vanilla.as_str()) {
                problems.push(format!(
                    "location {} names unknown item {vanilla}",
                    location.key
                ));
            }
        }
        if location.id == 0 || location.id >= u32::from(STATE_SIGNAL_BASE) {
            problems.push(format!(
                "location {} needs an id from 1 to {}, below the stable and hint signals",
                location.key,
                STATE_SIGNAL_BASE - 1
            ));
        }
        if let Binding::Battle(battle) = &location.binding {
            for formation in battle.formations().filter(|id| *id > MAX_FORMATION) {
                problems.push(format!(
                    "location {} names formation {formation}",
                    location.key
                ));
            }
            if let Some(key) = &battle.shuffle_option {
                let toggle = definition.options.iter().any(|option| {
                    option.key == *key && matches!(option.kind, OptionKind::Toggle { .. })
                });
                if !toggle {
                    problems.push(format!(
                        "location {} names {key}, which is no toggle option",
                        location.key
                    ));
                }
            }
        }
    }

    let groups: HashSet<&str> = definition
        .groups
        .iter()
        .map(|group| group.key.as_str())
        .collect();
    for location in &definition.locations {
        if let Some(group) = &location.group {
            if !groups.contains(group.as_str()) {
                problems.push(format!(
                    "location {} names unknown group {group}",
                    location.key
                ));
            }
        }
    }
    for item in &definition.items {
        if let Some(option) = &item.count_option {
            if !matches!(
                definition
                    .options
                    .iter()
                    .find(|candidate| candidate.key == *option)
                    .map(|option| &option.kind),
                Some(OptionKind::Range { .. })
            ) {
                problems.push(format!(
                    "item {} counts by {option}, which is no range option",
                    item.key
                ));
            }
        }
    }
    for preset in &definition.presets {
        if !(1..=5).contains(&preset.bank) || preset.bit > 7 {
            problems.push(format!(
                "start flag bank {} bit {} is outside banks 1 to 5 and bits 0 to 7",
                preset.bank, preset.bit
            ));
        }
    }

    match Logic::new(definition) {
        Ok(logic) => {
            logic.rules(|owner, rule| {
                rule.visit(&mut |part| {
                    let problem = match part {
                        Rule::Has { item, .. } if !items.contains(item.as_str()) => {
                            Some(format!("unknown item {item}"))
                        }
                        Rule::Region(region) if !regions.contains(region.as_str()) => {
                            Some(format!("unknown region {region}"))
                        }
                        Rule::Location(location) if !locations.contains(location.as_str()) => {
                            Some(format!("unknown location {location}"))
                        }
                        Rule::Event(event) if !events.contains(event.as_str()) => {
                            Some(format!("unknown event {event}"))
                        }
                        Rule::Option {
                            option,
                            value,
                            at_least,
                            ..
                        } => match (options.get(option.as_str()), value) {
                            (Some(OptionKind::Range { .. }), Some(OptionValue::Integer(_)))
                                if *at_least =>
                            {
                                None
                            }
                            (_, _) if *at_least => {
                                Some(format!("option {option} is no range for a comparison"))
                            }
                            (None, _) => Some(format!("unknown option {option}")),
                            (Some(OptionKind::Toggle { .. }), None) => None,
                            (
                                Some(OptionKind::Choice { values, .. }),
                                Some(OptionValue::Text(text)),
                            ) if values.contains(text) => None,
                            (
                                Some(OptionKind::Range { min, max, .. }),
                                Some(OptionValue::Integer(number)),
                            ) if (min..=max).contains(&number) => None,
                            _ => Some(format!("option {option} has no value {value:?}")),
                        },
                        _ => None,
                    };
                    if let Some(problem) = problem {
                        problems.push(format!("{owner}: {problem}"));
                    }
                })
            });
            // Pools are fixed before the fill, so their rules can test options only.
            let owners = definition
                .items
                .iter()
                .map(|item| format!("item {}", item.key))
                .zip(&logic.pools)
                .chain(
                    definition
                        .locations
                        .iter()
                        .map(|location| format!("location {}", location.key))
                        .zip(&logic.location_pools),
                )
                .chain(
                    definition
                        .options
                        .iter()
                        .map(|option| format!("option {}", option.key))
                        .zip(&logic.option_visibility),
                );
            for (owner, rule) in owners {
                rule.visit(&mut |part| {
                    if matches!(
                        part,
                        Rule::Has { .. } | Rule::Region(_) | Rule::Location(_) | Rule::Event(_)
                    ) {
                        problems.push(format!("pool of {owner}: tests more than options"));
                    }
                });
            }
        }
        Err(error) => problems.push(format!("{error:#}")),
    }

    if !problems.is_empty() {
        bail!("randomizer definition:\n{}", problems.join("\n"));
    }
    Ok(())
}
