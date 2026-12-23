//! Prints the locations that the logic reaches with an item set.
//!
//! The options start at their defaults; `--option KEY=VALUE` changes one.
//! The start roster counts as owned; compare option sets with fixed roster
//! slots, because the random slots draw differently in the APWorld.
//! Only locations that hold an item are listed ([`location_filled`]), as
//! Archipelago creates only those. The output is the location names in name
//! order, one per line, for comparison with the APWorld logic. `--regions`
//! prints the reached region keys instead. It reads no game data.

use lifestream_randomizer_logic::definition::{Definition, OptionKind};
use lifestream_randomizer_logic::generate::{
    draw_boss_map, draw_entrance_map, draw_formation_map, draw_open_keys, location_filled,
    start_items,
};
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::rng::SeedRng;
use lifestream_randomizer_logic::roster::draw_roster;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_randomizer_logic::start_location::{draw_start, with_start};
use lifestream_randomizer_logic::validate::validate;

use anyhow::{bail, Context, Result};
use clap::Args;
use std::collections::HashMap;

/// Reach command line arguments.
#[derive(Args)]
pub struct Options {
    /// Item keys the player holds; repeat a key for several copies.
    #[arg(long, value_delimiter = ',')]
    items: Vec<String>,
    /// Option value as `KEY=VALUE`; repeatable.
    #[arg(long)]
    option: Vec<String>,
    /// Prints the reached region keys instead of the location names.
    #[arg(long)]
    regions: bool,
}

/// Parses an option value as `KEY=VALUE` against the options of the definition.
pub(super) fn parse_option<'d>(
    definition: &'d Definition,
    text: &str,
) -> Result<(&'d str, OptionValue)> {
    let (key, value) = text
        .split_once('=')
        .with_context(|| format!("option {text} must read KEY=VALUE"))?;
    let option = definition
        .options
        .iter()
        .find(|option| option.key == key)
        .with_context(|| format!("option {key} does not exist"))?;
    let value = match &option.kind {
        OptionKind::Choice { .. } => OptionValue::Text(value.to_string()),
        OptionKind::Toggle { .. } | OptionKind::Range { .. } => OptionValue::Integer(
            value
                .parse()
                .with_context(|| format!("option {key} needs a number"))?,
        ),
    };
    Ok((option.key.as_str(), value))
}

/// Prints the reachable location names.
pub fn run(args: Options) -> Result<()> {
    let definition = Definition::load()?;
    validate(&definition)?;
    let logic = Logic::new(&definition)?;
    let mut options = logic.default_options();
    for text in &args.option {
        let (key, value) = parse_option(&definition, text)?;
        options.insert(key, value);
    }
    // The start roster, the open area keys and the start items are owned from the start, and
    // the boss, enemy and entrance shuffles move the bosses, formations and areas; random
    // draws use seed 0.
    let mut rng = SeedRng::new(0);
    let start = draw_start(&definition, &options, &mut rng)?;
    let options = with_start(&options, &start);
    let roster = draw_roster(&options, &mut rng)?;
    let open_keys = draw_open_keys(&definition, &options, &mut rng)?;
    let boss_map = draw_boss_map(&logic, &options, &mut rng);
    let formation_map = draw_formation_map(&logic, &options, &mut rng)?;
    let entrance_map = draw_entrance_map(&definition, &options, &mut rng);
    let logic = logic
        .with_bosses(&boss_map)
        .with_formations(&formation_map)
        .with_entrances(&entrance_map);
    let mut items: HashMap<&str, u32> = start_items(&logic, &options, &roster, &open_keys);
    for key in args.items.iter().filter(|key| !key.is_empty()) {
        let Some(item) = definition.items.iter().find(|item| item.key == *key) else {
            bail!("item {key} does not exist");
        };
        *items.entry(item.key.as_str()).or_insert(0) += 1;
    }
    let reach = logic.reach(&items, &options);
    if args.regions {
        let mut regions: Vec<&str> = reach.regions.iter().copied().collect();
        regions.sort_unstable();
        for region in regions {
            println!("{region}");
        }
        return Ok(());
    }
    let mut names: Vec<&str> = definition
        .locations
        .iter()
        .filter(|location| location_filled(&logic, &options, location))
        .filter(|location| reach.locations.contains(location.key.as_str()))
        .map(|location| location.name.as_str())
        .collect();
    names.sort_unstable();
    for name in names {
        println!("{name}");
    }
    Ok(())
}
