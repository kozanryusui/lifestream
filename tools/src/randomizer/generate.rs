//! Generates many seeds per option set and reports the failures.
//!
//! Option set 0 holds the default options. The other sets draw every option
//! from its range with the set number as seed. For each set the command
//! generates the seeds `0..N` and checks each placement again: every open
//! location holds an item, and collecting the placed items reaches the goal.
//! `--extra-locations` adds test locations, so that the fill can run before
//! the definition holds enough content. `--option KEY=VALUE` fixes an option
//! in every set. It reads no game data.

use super::reach::parse_option;

use lifestream_randomizer_logic::definition::{
    Binding, Character, Definition, Location, LocationKind, OptionKind, Site,
};
use lifestream_randomizer_logic::generate::{generate, start_items, sweep, LIMITS, VICTORY};
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rng::SeedRng;
use lifestream_randomizer_logic::roster::RANDOM_SLOT;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::start_location::{random_option, with_start};
use lifestream_randomizer_logic::validate::validate;

use anyhow::{bail, Result};
use clap::Args;
use std::collections::{BTreeMap, HashMap};

/// Generate command line arguments.
#[derive(Args)]
pub struct Options {
    /// Option value as `KEY=VALUE` that every set uses; repeatable.
    #[arg(long)]
    option: Vec<String>,
    /// Seeds per option set.
    #[arg(long, default_value_t = 100)]
    seeds: u64,
    /// Option sets with random values, after the default set.
    #[arg(long, default_value_t = 20)]
    option_sets: u64,
    /// Prints the placement of the first seed of each set.
    #[arg(long)]
    verbose: bool,
    /// Adds test locations without requirements, spread over the regions in turn.
    #[arg(long, default_value_t = 0)]
    extra_locations: u32,
}

/// First id of the test locations; above the ids of the definition files.
const EXTRA_LOCATION_ID: u32 = 60000;

/// Returns the options of a set: the defaults for set 0, random values otherwise.
fn option_set<'d>(logic: &Logic<'d>, set: u64) -> HashMap<&'d str, OptionValue> {
    let mut options = logic.default_options();
    if set == 0 {
        return options;
    }
    let mut rng = SeedRng::new(set);
    for option in &logic.definition.options {
        let value = match &option.kind {
            OptionKind::Toggle { .. } => OptionValue::Integer(i64::from(rng.below(2) == 1)),
            OptionKind::Choice {
                values, default, ..
            } => OptionValue::Text(
                values
                    .get(rng.below(values.len()))
                    .unwrap_or(default)
                    .clone(),
            ),
            OptionKind::Range { min, max, .. } => {
                let span = usize::try_from(max - min + 1).unwrap_or(1);
                OptionValue::Integer(min + i64::try_from(rng.below(span)).unwrap_or(0))
            }
        };
        options.insert(option.key.as_str(), value);
    }
    // The random choice needs a start location.
    let start = rng.below(logic.definition.start_locations.len());
    for option in &logic.definition.options {
        let drawn = logic
            .definition
            .start_locations
            .get(start)
            .is_some_and(|location| option.key == random_option(&location.key));
        if drawn {
            options.insert(option.key.as_str(), OptionValue::Integer(1));
        }
    }
    // The party options must agree with each other: the roster fits the
    // enabled characters, and fixed slots name enabled characters once.
    let enabled: Vec<&str> = Character::ALL
        .into_iter()
        .map(|character| character.key())
        .filter(|key| {
            options.get(format!("character_{key}").as_str()) == Some(&OptionValue::Integer(1))
        })
        .collect();
    for key in ["roster_size", "roster_size_max"] {
        if let Some(OptionValue::Integer(size)) = options.get_mut(key) {
            *size = (*size).min(i64::try_from(enabled.len()).unwrap_or(0));
        }
    }
    // A random roster size needs its minimum at or below its maximum.
    if let (Some(OptionValue::Integer(min)), Some(OptionValue::Integer(max))) =
        (options.get("roster_size"), options.get("roster_size_max"))
    {
        if min > max {
            let min = *min;
            options.insert("roster_size_max", OptionValue::Integer(min));
        }
    }
    let mut free = enabled;
    for slot in 1..=10 {
        let key = format!("roster_slot_{slot}");
        let fixed = !free.is_empty() && rng.below(4) == 0;
        let value = if fixed {
            free.remove(rng.below(free.len())).to_string()
        } else {
            RANDOM_SLOT.to_string()
        };
        if let Some(option) = logic
            .definition
            .options
            .iter()
            .find(|option| option.key == key)
        {
            options.insert(option.key.as_str(), OptionValue::Text(value));
        }
    }
    // The options window keeps these pairs in order; the sets do the same.
    for (needed, total) in LIMITS {
        if let (Some(OptionValue::Integer(limit)), Some(OptionValue::Integer(value))) =
            (options.get(total).cloned(), options.get_mut(needed))
        {
            *value = (*value).min(limit);
        }
    }
    options
}

/// Prints the options of a set in definition order.
fn describe(definition: &Definition, options: &HashMap<&str, OptionValue>) -> String {
    definition
        .options
        .iter()
        .filter_map(|option| {
            let value = match options.get(option.key.as_str())? {
                OptionValue::Integer(value) => value.to_string(),
                OptionValue::Text(text) => text.clone(),
            };
            Some(format!("{}={value}", option.key))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Generates the seeds and prints a line per option set.
pub fn run(args: Options) -> Result<()> {
    let mut definition = Definition::load()?;
    validate(&definition)?;
    let regions: Vec<String> = definition
        .regions
        .iter()
        .map(|region| region.key.clone())
        .collect();
    for (index, region) in (0..args.extra_locations).zip(regions.iter().cycle()) {
        let id = EXTRA_LOCATION_ID + index;
        definition.locations.push(Location {
            key: format!("test_{id}"),
            id,
            name: format!("Test {id}"),
            region: region.clone(),
            kind: LocationKind::Original,
            vanilla: None,
            requires: None,
            group: None,
            pool: None,
            binding: Binding::Site(Site {
                field: String::new(),
                entity: String::new(),
                variants: Vec::new(),
                fields: Vec::new(),
                reward: 0,
                patch: String::new(),
            }),
        });
    }
    let logic = Logic::new(&definition)?;
    let name_of: HashMap<u32, &str> = definition
        .items
        .iter()
        .map(|item| (item.id, item.name.as_str()))
        .collect();
    let mut unbeatable = 0;
    for set in 0..=args.option_sets {
        let mut options = option_set(&logic, set);
        for text in &args.option {
            let (key, value) = parse_option(&definition, text)?;
            options.insert(key, value);
        }
        let mut generated = 0;
        // Generation errors by message, with the number of seeds.
        let mut errors: BTreeMap<String, u64> = BTreeMap::new();
        for seed in 0..args.seeds {
            match generate(&logic, &options, seed) {
                Ok(generated_seed) => {
                    let placement = &generated_seed.placement;
                    let options = with_start(&options, &generated_seed.start);
                    let start = start_items(
                        &logic,
                        &options,
                        &generated_seed.roster,
                        &generated_seed.open_keys,
                    );
                    // The sweep checks the placement with the bosses and the
                    // formations at their sites and the shuffled entrances.
                    let placed = logic
                        .with_bosses(&generated_seed.boss_map)
                        .with_formations(&generated_seed.formation_map)
                        .with_entrances(&generated_seed.entrance_map);
                    if !sweep(&placed, &options, start, placement)
                        .events
                        .contains(VICTORY)
                    {
                        unbeatable += 1;
                        println!("set {set} seed {seed}: placement does not reach the goal");
                    }
                    if args.verbose && seed == 0 {
                        for location in &definition.locations {
                            let item = placement
                                .get(&location.id)
                                .and_then(|item| name_of.get(item))
                                .unwrap_or(&"-");
                            println!("  {}: {item}", location.name);
                        }
                    }
                    generated += 1;
                }
                Err(error) => *errors.entry(format!("{error:#}")).or_insert(0) += 1,
            }
        }
        println!(
            "set {set}: {generated}/{} generated  [{}]",
            args.seeds,
            describe(&definition, &options)
        );
        for (error, count) in errors {
            println!("  {count} x {error}");
        }
    }
    if unbeatable > 0 {
        bail!("{unbeatable} placements do not reach the goal");
    }
    Ok(())
}
