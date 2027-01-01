//! Validates the randomizer definition against the game data and writes its JSON.
//!
//! The command checks, in order:
//!
//! 1. that `randomizer/data/world.generated.toml` and
//!    `enemies.generated.toml` match a new generation from `world.toml`,
//!    `regions.toml`, the terrain and the encounter tables
//!    ([`world::check`]),
//! 2. the definition itself ([`validate`]),
//! 3. that every location is reachable when every item is owned and every
//!    toggle option is on,
//! 4. for every field site, that its patch applies to the field of the data
//!    set and that the patched entity sends `SIGNAL` with the location id,
//!    Hint sites count as sites that send 60000 plus their hint id and must
//!    report a hint message.
//! 5. that every `SIGNAL` of the patches names a location of that field and
//!    entity,
//! 6. that the formations and enemies of battle locations exist in the scene
//!    data,
//! 7. that the patch folder matches the embedded [`PATCH_FILES`] and that
//!    every embedded patch applies to the data set and to each
//!    `--also-data-path`.
//!
//! On success it writes `randomizer/generated/lifestream.json` for the APWorld.
//! Run it once per release and language; the patches must accept each of them.

use super::compare::language;
use super::world;
use crate::data::DataPath;

use anyhow::{bail, Context, Result};
use clap::Args;
use lifestream_formats::{Scene, FLD};
use lifestream_lang::field::lower::Op;
use lifestream_lang::field::patch::{self, decode_entity, entity_index, Patch};
use lifestream_randomizer_logic::definition::{
    Binding, Character, Definition, Effect, HINT_SIGNAL_BASE, STABLE_SIGNAL_BASE, STATE_SIGNAL_BASE,
};
use lifestream_randomizer_logic::export::to_json;
use lifestream_randomizer_logic::generate::item_count;
use lifestream_randomizer_logic::logic::Logic;
use lifestream_randomizer_logic::patches::PATCH_FILES;
use lifestream_randomizer_logic::rule::{OptionValue, Rule};
use lifestream_randomizer_logic::validate::validate;
use lifestream_vfs::{VFSPath, STEAM, VFS};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::iter;
use std::ops::Range;
use std::path::PathBuf;

/// Build command line arguments.
#[derive(Args)]
pub struct Options {
    /// Language of the data set: `en`, `fr`, `de`, `es` or `ja`.
    #[arg(long, default_value = "en")]
    language: String,
    /// Folder of the patch files.
    #[arg(long, default_value = "randomizer/patches")]
    patches: PathBuf,
    /// JSON file to write.
    #[arg(long, default_value = "randomizer/generated/lifestream.json")]
    output: PathBuf,
    /// Another data set, such as a second installation, that every patch
    /// must accept as well; repeatable.
    #[arg(long, value_name = "PATH")]
    also_data_path: Vec<PathBuf>,
}

/// Checks the patch folder against the embedded patch list and applies every
/// embedded patch to each data set.
///
/// A file that the list misses never reaches the game, and a list entry
/// whose text differs from its file means the tools embed an old patch.
fn check_patch_files(
    args: &Options,
    data_sets: &[(String, VFS)],
    problems: &mut Vec<String>,
) -> Result<()> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(&args.patches)
        .with_context(|| format!("reading {}", args.patches.display()))?
    {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "fpatch")
        {
            if let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) {
                files.insert(name.to_string(), fs::read_to_string(&path)?);
            }
        }
    }
    for name in files.keys() {
        if !PATCH_FILES.iter().any(|(listed, _)| listed == name) {
            problems.push(format!(
                "patch {name}: not in PATCH_FILES, so the game never applies it"
            ));
        }
    }
    for (name, text) in PATCH_FILES {
        match files.get(*name) {
            None => problems.push(format!("patch {name}: PATCH_FILES names a missing file")),
            Some(file) if file != text => problems.push(format!(
                "patch {name}: the tools embed an old version; build the tools again"
            )),
            Some(_) => {}
        }
        let patch = patch::parse(PathBuf::from(format!("{name}.fpatch")), text.to_string())?;
        for (label, vfs) in data_sets {
            let mut field =
                vfs.get_parsed::<FLD>(&VFSPath::from(format!("ff7/data/field/{}", patch.field)))?;
            if let Err(error) = patch::apply(&patch, &mut field, &|other| {
                vfs.get_parsed::<FLD>(&VFSPath::from(format!("ff7/data/field/{other}")))
            }) {
                problems.push(format!("patch {name} on {label}: {error:#}"));
            }
        }
    }
    Ok(())
}

/// Signals that change the game state and report no site.
const STATE_SIGNALS: Range<u16> = STATE_SIGNAL_BASE..STABLE_SIGNAL_BASE;

/// Returns the `SIGNAL` ids in the code of an entity that report a site.
fn signals(field: &FLD, entity: &str) -> Result<BTreeSet<u32>> {
    let index = entity_index(field, entity)
        .with_context(|| format!("field {} entity {entity}", field.name))?;
    Ok(decode_entity(field, index)?
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Instruction(instruction) if instruction.mnemonic == "SIGNAL" => instruction
                .value("id")
                .filter(|id| !STATE_SIGNALS.contains(id))
                .map(u32::from),
            _ => None,
        })
        .collect())
}

/// Checks that every location is reachable with every item and every toggle on.
fn check_reach(logic: &Logic, problems: &mut Vec<String>) {
    let definition: &Definition = logic.definition;
    let mut options = logic.default_options();
    for value in options.values_mut() {
        if let OptionValue::Integer(0) = value {
            *value = OptionValue::Integer(1);
        }
    }
    // An item with a count option, such as the Huge Materia, has as many
    // copies as the default of that option while its count rule holds.
    let items: HashMap<&str, u32> = definition
        .items
        .iter()
        .map(|item| {
            let count = item_count(logic, &options, item).unwrap_or(item.count);
            (item.key.as_str(), count)
        })
        .collect();
    let reach = logic.reach(&items, &options);
    for location in &definition.locations {
        if !reach.locations.contains(location.key.as_str()) {
            problems.push(format!(
                "location {} is unreachable with every item",
                location.key
            ));
        }
    }
    // A location that needs a character group must leave the game with it, so
    // its pool rule names the options of the members.
    let mut needed: HashSet<&str> = HashSet::new();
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
        let reach = logic.reach(&without, &options);
        for (location, pool) in definition.locations.iter().zip(&logic.location_pools) {
            if reach.locations.contains(location.key.as_str()) {
                continue;
            }
            // The single characters come first; a location that needs one of
            // them needs no other member of its group.
            if !needed.insert(location.key.as_str()) && group.len() > 1 {
                continue;
            }
            for character in &group {
                let option = format!("character_{}", character.key());
                let mut named = false;
                pool.visit(&mut |part| {
                    named |= matches!(part, Rule::Option { option: name, .. } if *name == option);
                });
                if !named {
                    problems.push(format!(
                        "location {} needs {} but its pool rule lacks option.{option}",
                        location.key,
                        character.key()
                    ));
                }
            }
        }
    }
}

/// Checks that the formations and enemies of battle locations exist in the scene data.
fn check_battles(vfs: &VFS, definition: &Definition, problems: &mut Vec<String>) -> Result<()> {
    let scene = vfs.get_parsed::<Scene>(&VFSPath::from("ff7/data/lang/battle/scene.bin"))?;
    let enemies: BTreeSet<u16> = scene
        .battle_collections
        .iter()
        .flat_map(|collection| collection.enemy_ids)
        .filter(|id| *id != u16::MAX)
        .collect();
    for location in &definition.locations {
        match &location.binding {
            Binding::Battle(battle) => {
                for formation in battle.formations() {
                    let exists = scene
                        .battle_collections
                        .get(usize::from(formation / 4))
                        .and_then(|collection| {
                            collection.battle_configs.get(usize::from(formation % 4))
                        })
                        .is_some_and(|config| config.location_id.is_some());
                    if !exists {
                        problems.push(format!(
                            "location {}: formation {formation} does not exist",
                            location.key
                        ));
                    }
                }
            }
            Binding::EnemySkill(index) if *index >= 24 => {
                problems.push(format!(
                    "location {}: invalid Enemy Skill {index}",
                    location.key
                ));
            }
            Binding::Enemy(check) | Binding::EnemySteal(check) | Binding::EnemyMorph(check) => {
                for enemy in check
                    .enemies
                    .iter()
                    .filter(|enemy| !enemies.contains(enemy))
                {
                    problems.push(format!(
                        "location {}: enemy {enemy} is in no formation",
                        location.key
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Validates the definition and writes the JSON file.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = VFS::localized(&data.data_path, &STEAM, language(&args.language)?)?;
    world::check(data, &vfs)?;
    let definition = Definition::load()?;
    validate(&definition)?;
    let logic = Logic::new(&definition)?;
    let mut problems = Vec::new();
    check_reach(&logic, &mut problems);

    // Sites by patch, then by entity: the location ids that each entity reports.
    let mut sites: BTreeMap<&str, BTreeMap<(&str, &str), BTreeSet<u32>>> = BTreeMap::new();
    for location in &definition.locations {
        if let Binding::Site(site) = &location.binding {
            let patch = sites.entry(site.patch.as_str()).or_default();
            for entity in iter::once(&site.entity).chain(&site.variants) {
                patch
                    .entry((site.field.as_str(), entity.as_str()))
                    .or_default()
                    .insert(location.id);
            }
            // The other fields of a site have patches of their own name.
            for field in &site.fields {
                sites
                    .entry(field.as_str())
                    .or_default()
                    .entry((field.as_str(), site.entity.as_str()))
                    .or_default()
                    .insert(location.id);
            }
        }
    }
    for hint in &definition.hints {
        sites
            .entry(hint.patch.as_str())
            .or_default()
            .entry((hint.field.as_str(), hint.entity.as_str()))
            .or_default()
            .insert(u32::from(HINT_SIGNAL_BASE + hint.id));
    }
    for (name, entities) in &sites {
        let path = args.patches.join(format!("{name}.fpatch"));
        let text =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let patch: Patch = patch::parse(path.clone(), text)?;
        let mut field =
            vfs.get_parsed::<FLD>(&VFSPath::from(format!("ff7/data/field/{}", patch.field)))?;
        let applied = match patch::apply(&patch, &mut field, &|other| {
            vfs.get_parsed::<FLD>(&VFSPath::from(format!("ff7/data/field/{other}")))
        }) {
            Ok(applied) => applied,
            Err(error) => {
                problems.push(format!("patch {name}: {error:#}"));
                continue;
            }
        };
        for hint in definition.hints.iter().filter(|hint| hint.patch == *name) {
            if !applied.hints.iter().any(|site| site.entity == hint.entity) {
                problems.push(format!(
                    "patch {name}: entity {} reports no hint message",
                    hint.entity
                ));
            }
        }
        // A received message names its check by its dialog, so rewards of
        // different locations must not share one.
        let mut reward_dialogs: BTreeMap<u16, u32> = BTreeMap::new();
        for (position, reward) in applied.rewards.iter().enumerate() {
            let index = applied.rewards[..position]
                .iter()
                .filter(|earlier| earlier.entity == reward.entity && earlier.template.is_none())
                .count();
            let Some(location) = definition.locations.iter().find(|location| {
                matches!(&location.binding, Binding::Site(site)
                    if site.reported_by(&patch.field, &reward.entity, index))
            }) else {
                // The game fails to load the field for such a reward.
                problems.push(format!(
                    "patch {name}: reward {index} of entity {} reports no location",
                    reward.entity
                ));
                continue;
            };
            let first = *reward_dialogs.entry(reward.dialog).or_insert(location.id);
            if first != location.id {
                problems.push(format!(
                    "patch {name}: locations {first} and {} report dialog {}",
                    location.id, reward.dialog
                ));
            }
        }
        for ((site_field, entity), ids) in entities {
            if *site_field != patch.field {
                problems.push(format!(
                    "patch {name} changes field {}, but a site names {site_field}",
                    patch.field
                ));
                continue;
            }
            let found = signals(&field, entity)?;
            for id in ids.difference(&found) {
                problems.push(format!(
                    "patch {name}: entity {entity} sends no SIGNAL {id}"
                ));
            }
            for id in found.difference(ids) {
                problems.push(format!(
                    "patch {name}: entity {entity} sends SIGNAL {id}, which is no location of it"
                ));
            }
        }
        for entity_patch in &patch.entities {
            if !entities.contains_key(&(patch.field.as_str(), entity_patch.name.as_str()))
                && !signals(&field, &entity_patch.name)?.is_empty()
            {
                problems.push(format!(
                    "patch {name}: entity {} sends SIGNAL without a location",
                    entity_patch.name
                ));
            }
        }
    }
    check_battles(&vfs, &definition, &mut problems)?;
    let mut data_sets = vec![(data.data_path.display().to_string(), vfs)];
    for path in &args.also_data_path {
        let other = VFS::localized(path, &STEAM, language(&args.language)?)?;
        data_sets.push((path.display().to_string(), other));
    }
    check_patch_files(&args, &data_sets, &mut problems)?;
    if !problems.is_empty() {
        bail!("randomizer build:\n{}", problems.join("\n"));
    }

    let json = serde_json::to_string_pretty(&to_json(&logic))?;
    if let Some(parent) = args.output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&args.output, json + "\n")?;
    println!(
        "{} items, {} locations, {} regions; wrote {}",
        definition.items.len(),
        definition.locations.len(),
        definition.regions.len(),
        args.output.display()
    );
    Ok(())
}
