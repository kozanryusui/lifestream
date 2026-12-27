//! Finds the checks that lead to a location.
//!
//! [`chain`] answers "what did the player need for this item?" for the
//! statistics at the end of a game. It sweeps the placement from the start
//! and notes the sphere in which each location is reached: sphere 0 is
//! reached with the start items, sphere `n` with the items of spheres below
//! `n`. Every progression item reached before the target is a candidate.
//! From the highest sphere down, a candidate leaves the chain when the target
//! is still reached without it. The result is a chain from which no single
//! item can be removed; it is not always the shortest chain.
//!
//! Items that the player received from other worlds of an Archipelago game
//! count as owned from the start and leave the chain the same way; the steps
//! that remain name no location.

use crate::generate::{is_progression, sweep};
use crate::logic::Logic;
use crate::rule::OptionValue;

use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Holds a check of a chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainStep {
    /// Location id that holds the item; `None` for an item received from
    /// another world.
    pub location: Option<u32>,
    /// Item id.
    pub item: u32,
}

/// Returns the checks that the target location needs, in sphere order and
/// then in definition order; `None` when the placement does not reach the
/// target.
///
/// `logic` must hold the bosses and formations at their sites. `start`
/// holds the start items. `received` holds the items from other worlds by
/// key; they count as owned from the start.
pub fn chain<'d>(
    logic: &Logic<'d>,
    options: &HashMap<&'d str, OptionValue>,
    start: &HashMap<&'d str, u32>,
    received: &HashMap<&'d str, u32>,
    placement: &BTreeMap<u32, u32>,
    target: u32,
) -> Option<Vec<ChainStep>> {
    let definition = logic.definition;
    let key_of_location: HashMap<u32, &str> = definition
        .locations
        .iter()
        .map(|location| (location.id, location.key.as_str()))
        .collect();
    let target_key = *key_of_location.get(&target)?;
    let progression: HashMap<u32, &'d str> = definition
        .items
        .iter()
        .enumerate()
        .filter(|(index, item)| is_progression(logic, options, *index, item))
        .map(|(_, item)| (item.id, item.key.as_str()))
        .collect();
    let mut owned = start.clone();
    for (key, count) in received {
        *owned.entry(key).or_insert(0) += count;
    }
    let spheres = spheres(logic, options, owned.clone(), placement);
    let target_sphere = *spheres.get(&target)?;

    // Candidates: progression items reached before the target, highest sphere first.
    let mut candidates: Vec<(usize, ChainStep)> = placement
        .iter()
        .filter(|(location, item)| *location != &target && progression.contains_key(item))
        .filter_map(|(location, item)| {
            let sphere = *spheres.get(location)?;
            (sphere < target_sphere).then_some((
                sphere,
                ChainStep {
                    location: Some(*location),
                    item: *item,
                },
            ))
        })
        .collect();
    let id_of: HashMap<&str, u32> = definition
        .items
        .iter()
        .map(|item| (item.key.as_str(), item.id))
        .collect();
    for (key, count) in received {
        if let Some(item) = id_of.get(key).filter(|id| progression.contains_key(id)) {
            candidates.extend((0..*count).map(|_| {
                (
                    0,
                    ChainStep {
                        location: None,
                        item: *item,
                    },
                )
            }));
        }
    }
    candidates.sort_by_key(|(sphere, step)| (*sphere, step.location));

    let mut placement = placement.clone();
    let mut kept = Vec::new();
    while let Some((sphere, step)) = candidates.pop() {
        let mut without = owned.clone();
        match step.location {
            Some(location) => {
                placement.remove(&location);
            }
            None => {
                if let Some(count) = progression
                    .get(&step.item)
                    .and_then(|key| without.get_mut(key))
                {
                    *count = count.saturating_sub(1);
                }
            }
        }
        let reached = sweep(logic, options, without.clone(), &placement)
            .locations
            .contains(target_key);
        if reached {
            // The target does not need this item; it stays out.
            if step.location.is_none() {
                owned = without;
            }
            continue;
        }
        if let Some(location) = step.location {
            placement.insert(location, step.item);
        }
        kept.push((sphere, step));
    }
    kept.sort_by_key(|(sphere, step)| (*sphere, step.location));
    Some(kept.into_iter().map(|(_, step)| step).collect())
}

/// Returns the sphere of each location that the placement reaches.
fn spheres<'d>(
    logic: &Logic<'d>,
    options: &HashMap<&'d str, OptionValue>,
    mut items: HashMap<&'d str, u32>,
    placement: &BTreeMap<u32, u32>,
) -> BTreeMap<u32, usize> {
    let definition = logic.definition;
    let key_of: HashMap<u32, &'d str> = definition
        .items
        .iter()
        .map(|item| (item.id, item.key.as_str()))
        .collect();
    let mut spheres = BTreeMap::new();
    for sphere in 0.. {
        let reach = logic.reach(&items, options);
        let new: BTreeSet<u32> = definition
            .locations
            .iter()
            .filter(|location| !spheres.contains_key(&location.id))
            .filter(|location| reach.locations.contains(location.key.as_str()))
            .map(|location| location.id)
            .collect();
        if new.is_empty() {
            break;
        }
        for location in new {
            spheres.insert(location, sphere);
            if let Some(key) = placement.get(&location).and_then(|item| key_of.get(item)) {
                *items.entry(key).or_insert(0) += 1;
            }
        }
    }
    spheres
}
