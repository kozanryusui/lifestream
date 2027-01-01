//! Writes the definition as JSON for the APWorld.
//!
//! Rules become Archipelago Rule Builder dicts, which the APWorld reads with
//! `rule_from_dict`:
//!
//! | Rule | Dict |
//! | --- | --- |
//! | Item test | `Has` with `item_name` and `count` |
//! | Region, location | `CanReachRegion` with `region_name`, `CanReachLocation` with `location_name` |
//! | Event | `Has` of the event item, which carries the event name |
//! | And, or | `And`, `Or` with `children` |
//! | Constants | `True_`, `False_` |
//! | Option condition | `Option` with `option`, `value`, `at_least` and `negated` |
//!
//! A count that names an option exports as `{"option": KEY}`, and derived
//! counts such as `boss_defeated` export with their key as item name; the
//! APWorld resolves the option and places event items for the derived counts,
//! which the `derived` list names with their source. Items carry a
//! `character` flag for the `characters` count.
//! `Option` is not a Rule Builder rule: the APWorld replaces it with `True_`
//! or `False_` from the options of the slot before it calls `rule_from_dict`.
//! Names, not keys, appear in the dicts, because Archipelago identifies items,
//! locations and regions by name.
//!
//! `formations` lists the random encounter formations with the rule of their
//! sources and their enemy shuffle flags; `enemy_events` names the event of
//! each enemy. With the enemy shuffle, the APWorld gives each enemy event the
//! sources of the sites of the formations with the enemy.
//!
//! `options` carries the texts of the options window: page, help, value names,
//! help per value and `condition`, the text of the visibility rule (null for
//! always).
//!
//! `world_entrances` lists the entrances of the entrance shuffle with the
//! region names of their trigger, field side and arrival (null when the
//! party returns on its vehicle), the rule of their area and whether their
//! area is closed ([`closed_entrances`]). The APWorld joins every trigger to
//! the area that its draw gives it, as
//! [`crate::logic::Logic::with_entrances`] does.

use crate::definition::{Binding, Category, Definition, Derived, Effect, OptionKind};
use crate::generate::{closed_entrances, formation_pool};
use crate::logic::Logic;
use crate::rule::{Count, OptionValue, Rule};

use serde_json::{json, Value};
use std::collections::HashMap;

/// Version of the JSON layout; the APWorld rejects other versions.
pub const FORMAT_VERSION: u32 = 1;

/// Returns a Rule Builder leaf dict.
fn leaf(rule: &str, args: Value) -> Value {
    json!({ "rule": rule, "options": [], "filtered_resolution": false, "args": args })
}

/// Holds the display names of the keys that rules name.
struct Names<'d> {
    items: HashMap<&'d str, &'d str>,
    regions: HashMap<&'d str, &'d str>,
    locations: HashMap<&'d str, &'d str>,
    events: HashMap<&'d str, &'d str>,
}

impl Names<'_> {
    /// Returns the Rule Builder dict of a rule.
    fn rule(&self, rule: &Rule) -> Value {
        let name =
            |map: &HashMap<&str, &str>, key: &str| map.get(key).copied().unwrap_or(key).to_string();
        match rule {
            Rule::True => leaf("True_", json!({})),
            Rule::False => leaf("False_", json!({})),
            Rule::Has { item, count } => {
                let count = match count {
                    Count::Fixed(count) => json!(count),
                    Count::Option(option) => json!({ "option": option }),
                };
                leaf(
                    "Has",
                    json!({ "item_name": name(&self.items, item), "count": count }),
                )
            }
            Rule::Region(region) => leaf(
                "CanReachRegion",
                json!({ "region_name": name(&self.regions, region) }),
            ),
            Rule::Location(location) => leaf(
                "CanReachLocation",
                json!({ "location_name": name(&self.locations, location) }),
            ),
            Rule::Event(event) => leaf(
                "Has",
                json!({ "item_name": name(&self.events, event), "count": 1 }),
            ),
            Rule::Option {
                option,
                value,
                at_least,
                negated,
            } => {
                let value = match value {
                    None => Value::Null,
                    Some(OptionValue::Text(text)) => json!(text),
                    Some(OptionValue::Integer(number)) => json!(number),
                };
                leaf(
                    "Option",
                    json!({
                        "option": option,
                        "value": value,
                        "at_least": at_least,
                        "negated": negated,
                    }),
                )
            }
            Rule::And(parts) | Rule::Or(parts) => json!({
                "rule": if matches!(rule, Rule::And(_)) { "And" } else { "Or" },
                "options": [],
                "filtered_resolution": false,
                "children": parts.iter().map(|part| self.rule(part)).collect::<Vec<_>>(),
            }),
        }
    }
}

/// Returns the text of a visibility rule with the display names of the options,
/// such as `"Goal" is Sephiroth and "Jenova Hunt" is on`.
///
/// Returns `None` for a rule that always holds and for forms other than option
/// conditions, which have no text.
fn condition(definition: &Definition, rule: &Rule) -> Option<String> {
    match rule {
        Rule::Option {
            option,
            value,
            at_least,
            negated,
        } => {
            let option = definition.options.iter().find(|def| def.key == *option)?;
            let test = match (value, at_least, negated) {
                (None, _, false) => "is on".to_string(),
                (None, _, true) => "is off".to_string(),
                (Some(OptionValue::Integer(number)), true, false) => {
                    format!("is {number} or more")
                }
                (Some(OptionValue::Integer(number)), true, true) => format!("is below {number}"),
                (Some(value), _, negated) => {
                    let value = match (value, &option.kind) {
                        (OptionValue::Integer(number), _) => number.to_string(),
                        (OptionValue::Text(text), OptionKind::Choice { values, .. }) => {
                            let index = values.iter().position(|value| value == text)?;
                            option.kind.value_names().get(index)?.clone()
                        }
                        (OptionValue::Text(text), _) => text.clone(),
                    };
                    format!("is {}{value}", if *negated { "not " } else { "" })
                }
            };
            Some(format!("\"{}\" {test}", option.name))
        }
        Rule::And(parts) => {
            let parts: Option<Vec<String>> = parts
                .iter()
                .map(|part| {
                    let text = condition(definition, part)?;
                    Some(match part {
                        Rule::Or(_) => format!("({text})"),
                        _ => text,
                    })
                })
                .collect();
            Some(parts?.join(" and "))
        }
        Rule::Or(parts) => {
            let parts: Option<Vec<String>> = parts
                .iter()
                .map(|part| condition(definition, part))
                .collect();
            Some(parts?.join(", or "))
        }
        _ => None,
    }
}

/// Returns the JSON document of the definition.
pub fn to_json(logic: &Logic) -> Value {
    let definition: &Definition = logic.definition;
    let names = Names {
        items: definition
            .items
            .iter()
            .map(|item| (item.key.as_str(), item.name.as_str()))
            .collect(),
        regions: definition
            .regions
            .iter()
            .map(|region| (region.key.as_str(), region.name.as_str()))
            .collect(),
        locations: definition
            .locations
            .iter()
            .map(|location| (location.key.as_str(), location.name.as_str()))
            .collect(),
        events: definition
            .events
            .iter()
            .map(|event| (event.key.as_str(), event.name.as_str()))
            .collect(),
    };
    let items: Vec<Value> = definition
        .items
        .iter()
        .zip(&logic.pools)
        .zip(&logic.count_rules)
        .zip(&logic.start_rules)
        .zip(&logic.progression_rules)
        .map(|((((item, pool), count_rule), start_rule), progression)| {
            json!({
                "id": item.id,
                "key": item.key,
                "name": item.name,
                "count": item.count,
                "count_option": item.count_option,
                "count_when": names.rule(count_rule),
                "pool": names.rule(pool),
                // Absent: the item never starts.
                "start": start_rule.as_ref().map(|rule| names.rule(rule)),
                // Absent: the categories alone decide.
                "progression_when": progression.as_ref().map(|rule| names.rule(rule)),
                "categories": item.categories.iter().map(Category::name).collect::<Vec<_>>(),
                "character": matches!(item.effect, Effect::Character(_)),
                "effect_trap": match &item.effect {
                    Effect::Trap(trap) => Some(trap.key()),
                    _ => None,
                },
                // Toggle and count options of the area key group.
                "key_toggle": match &item.effect {
                    Effect::Key(key) => Some(key.group.toggle()),
                    _ => None,
                },
                "key_locked_count": match &item.effect {
                    Effect::Key(key) => key.group.locked_count(),
                    _ => None,
                },
            })
        })
        .collect();
    let locations: Vec<Value> = definition
        .locations
        .iter()
        .zip(&logic.locations)
        .zip(&logic.location_pools)
        .map(|((location, rule), pool)| {
            json!({
                "id": location.id,
                "key": location.key,
                "name": location.name,
                "region": names.regions.get(location.region.as_str()),
                "kind": location.kind.name(),
                "vanilla": location.vanilla.as_ref().and_then(|key| names.items.get(key.as_str())),
                "rule": names.rule(rule),
                "pool": names.rule(pool),
                "group": location.group,
                "shuffled": location.shuffled(),
                "shuffle_option": location.shuffle_option(),
                "binding": match &location.binding {
                    Binding::Site(_) => "site",
                    Binding::Battle(_) => "battle",
                    Binding::Enemy(_) => "enemy",
                    Binding::EnemySteal(_) => "enemy_steal",
                    Binding::EnemyMorph(_) => "enemy_morph",
                    Binding::EnemySkill(_) => "enemy_skill",
                    Binding::Shop(_) => "shop",
                },
            })
        })
        .collect();
    let regions: Vec<Value> = definition
        .regions
        .iter()
        .zip(&logic.exits)
        .map(|(region, rules)| {
            json!({
                "key": region.key,
                "name": region.name,
                "group": region.group,
                "start": region.start,
                "exits": region.exits.iter().zip(rules).map(|(exit, rule)| json!({
                    "to": names.regions.get(exit.to.as_str()),
                    "rule": names.rule(rule),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    // Entrances of the entrance shuffle, so the APWorld can draw the shuffle
    // and join the regions as `Logic::with_entrances` does.
    let closed = closed_entrances(definition);
    let world_entrances: Vec<Value> = definition
        .world_entrances
        .iter()
        .zip(&logic.entrance_rules)
        .map(|(entrance, rule)| {
            json!({
                "destination": entrance.destination,
                "name": entrance.name,
                "from": entrance.from.iter().map(|key| names.regions.get(key.as_str())).collect::<Vec<_>>(),
                "region": names.regions.get(entrance.region.as_str()),
                "arrival": entrance.arrival.as_deref().and_then(|key| names.regions.get(key)),
                "closed": closed.contains(&entrance.destination),
                "rule": names.rule(rule),
            })
        })
        .collect();
    let start_locations: Vec<Value> = definition
        .start_locations
        .iter()
        .map(|start| {
            json!({
                "key": start.key,
                "region": names.regions.get(start.region.as_str()),
                "area_key": names.items.get(start.area_key.as_str()),
                "early": start.early.iter().map(|key| names.items.get(key.as_str())).collect::<Vec<_>>(),
            })
        })
        .collect();
    let events: Vec<Value> = definition
        .events
        .iter()
        .zip(logic.events.iter().zip(&logic.event_pools))
        .map(|(event, (rule, pool))| {
            json!({
                "key": event.key,
                "name": event.name,
                "region": names.regions.get(event.region.as_str()),
                "rule": names.rule(rule),
                "pool": names.rule(pool),
            })
        })
        .collect();
    // Formations of the enemy shuffle with the source rules of every formation,
    // so the APWorld can draw the shuffle and rebuild the enemy events.
    let pool: Vec<u16> = formation_pool(logic)
        .iter()
        .map(|formation| formation.id)
        .collect();
    let formations: Vec<Value> = definition
        .formations
        .iter()
        .zip(logic.formation_rules.iter().zip(&logic.formation_pools))
        .map(|(formation, (rule, pool_rule))| {
            json!({
                "id": formation.id,
                "enemies": formation.enemies,
                "rule": names.rule(rule),
                "shuffled": pool.contains(&formation.id),
                "pool": names.rule(pool_rule),
            })
        })
        .collect();
    let enemy_events: Vec<Value> = definition
        .enemy_events
        .iter()
        .filter_map(|(enemy, event)| {
            let event = definition.events.get(*event)?;
            Some(json!({ "enemy": enemy, "name": event.name }))
        })
        .collect();
    let options: Vec<Value> = definition
        .options
        .iter()
        .zip(&logic.option_visibility)
        .map(|(option, visible)| {
            let kind = match &option.kind {
                OptionKind::Toggle { default } => json!({ "kind": "toggle", "default": default }),
                OptionKind::Choice {
                    values, default, ..
                } => json!({
                    "kind": "choice", "values": values, "default": default,
                    "labels": option.kind.value_names(), "value_help": option.value_help,
                }),
                OptionKind::Range {
                    min,
                    max,
                    default,
                    min_label,
                    ..
                } => json!({
                    "kind": "range", "min": min, "max": max, "default": default,
                    "min_label": min_label,
                }),
            };
            let mut value = json!({
                "key": option.key, "name": option.name, "page": option.page.name(),
                "help": option.help, "condition": condition(definition, visible),
            });
            if let (Value::Object(value), Value::Object(kind)) = (&mut value, kind) {
                value.extend(kind);
            }
            value
        })
        .collect();
    let derived: Vec<Value> = definition
        .derived
        .iter()
        .map(|derived| {
            let source = match &derived.source {
                Derived::Bosses => json!("bosses"),
                Derived::Characters => json!("characters"),
                Derived::Group(group) => json!({ "group": group }),
            };
            json!({ "key": derived.key, "source": source })
        })
        .collect();
    json!({
        "format": FORMAT_VERSION,
        "version": format!("{:016x}", definition.version),
        "game": "Lifestream",
        "items": items,
        "locations": locations,
        "regions": regions,
        "world_entrances": world_entrances,
        "start_locations": start_locations,
        "events": events,
        "formations": formations,
        "enemy_events": enemy_events,
        "options": options,
        "derived": derived,
    })
}
