//! Finds the formations and the enemy locations that need a character.
//!
//! [`analyze`] parses the definition with the generated texts in place of
//! their files and reaches with every item and every toggle on, once per
//! character group without the items of its members, as `tools randomizer build`
//! checks the pool rules. A formation or an enemy location that a group is
//! needed for gets the options of its members as its pool rule. The formation
//! then leaves the enemy shuffle and the location leaves the game when all of
//! them are switched off.

use lifestream_randomizer_logic::definition::{Character, Definition, Effect, LocationKind, FILES};
use lifestream_randomizer_logic::generate::item_count;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rule::{OptionValue, State};

use anyhow::{Context, Result};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

/// Directory of the definition files.
const DATA: &str = "randomizer/data";

/// Holds the character needs of the formations and the enemy locations.
pub struct Gates {
    /// Pool rule by formation id.
    pub formations: BTreeMap<u16, String>,
    /// Pool rule by enemy location key.
    pub locations: BTreeMap<String, String>,
}

/// Returns the character needs of the formations and the enemy locations.
///
/// `generated` holds texts by definition file path, such as
/// `enemies.generated.toml`; the other definition files are read from
/// `randomizer/data`.
pub fn analyze(generated: &[(&str, &str)]) -> Result<Gates> {
    let mut texts = Vec::new();
    for (path, _) in FILES {
        let text = match generated.iter().find(|(file, _)| file == path) {
            Some((_, text)) => text.to_string(),
            None => {
                let file = Path::new(DATA).join(path);
                fs::read_to_string(&file)
                    .with_context(|| format!("cannot read {}", file.display()))?
            }
        };
        texts.push((*path, text));
    }
    let files: Vec<(&str, &str)> = texts
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let definition = Definition::parse(&files)?;
    let logic = Logic::new(&definition)?;
    let mut options = logic.default_options();
    for value in options.values_mut() {
        if let OptionValue::Integer(0) = value {
            *value = OptionValue::Integer(1);
        }
    }
    let items: HashMap<&str, u32> = definition
        .items
        .iter()
        .map(|item| {
            let count = item_count(&logic, &options, item).unwrap_or(item.count);
            (item.key.as_str(), count)
        })
        .collect();
    let all = reached(&logic, &items, &options);
    // The single characters come first; what needs one of them needs no other
    // member of its group.
    let mut formation_needs: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    let mut location_needs: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for group in Character::needed_groups() {
        let without: HashMap<&str, u32> = items
            .iter()
            .filter(|(key, _)| {
                !definition.items.iter().any(|item| {
                    item.key == **key
                        && matches!(&item.effect, Effect::Character(owner) if group.contains(owner))
                })
            })
            .map(|(key, count)| (*key, *count))
            .collect();
        let state = reached(&logic, &without, &options);
        let members: Vec<String> = group
            .iter()
            .map(|character| format!("option.character_{}", character.key()))
            .collect();
        let option = match members.as_slice() {
            [member] => member.clone(),
            _ => format!("({})", members.join(" | ")),
        };
        for (formation, rule) in definition.formations.iter().zip(&logic.formation_rules) {
            if rule.holds(&all) && !rule.holds(&state) {
                let needs = formation_needs.entry(formation.id).or_default();
                if group.len() == 1 || needs.is_empty() {
                    needs.push(option.clone());
                }
            }
        }
        for location in definition
            .locations
            .iter()
            .filter(|location| location.kind == LocationKind::Enemy)
            .filter(|location| {
                all.locations.contains(location.key.as_str())
                    && !state.locations.contains(location.key.as_str())
            })
        {
            let needs = location_needs.entry(location.key.as_str()).or_default();
            if group.len() == 1 || needs.is_empty() {
                needs.push(option.clone());
            }
        }
    }
    Ok(Gates {
        formations: formation_needs
            .into_iter()
            .map(|(id, options)| (id, options.join(" & ")))
            .collect(),
        locations: location_needs
            .into_iter()
            .map(|(key, options)| (key.to_string(), options.join(" & ")))
            .collect(),
    })
}

/// Returns the state that an item set reaches with the options. Source rules
/// test the reached state, such as the Chocobo Lure.
fn reached<'d>(
    logic: &Logic<'d>,
    items: &HashMap<&'d str, u32>,
    options: &HashMap<&'d str, OptionValue>,
) -> State<'d> {
    let reach = logic.reach(items, options);
    State {
        items: items.clone(),
        regions: reach.regions,
        locations: reach.locations,
        events: reach.events,
        options: options.clone(),
    }
}
