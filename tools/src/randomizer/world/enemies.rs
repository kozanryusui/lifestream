//! Derives the formations of the random encounters per logic region and writes them as TOML.
//!
//! Sources of a formation:
//!
//! | Source | Tables | Rule |
//! | --- | --- | --- |
//! | World land region, on foot | Table of each covered area and terrain type | Normal and alternate slots free; the two-member slot `multiple_party` |
//! | World land region, chocobo triangles | Chocobo slots of the same tables | `wild_chocobo` |
//! | Buggy network | Table of each covered area and terrain type | As on foot, without chocobo slots |
//! | Field of a logic region | Table 0, or the table that `world.toml` names for a field with `BTLTB` | Free |
//!
//! A slot counts when its weight can win a roll. The enemies of a formation
//! are the enemies of its slots and of the formations that it chains to. The
//! Yuffie formations of the forest and jungle terrain are not sources.
//!
//! A formation is regular when a normal slot without a rule holds it: one of
//! the six normal field slots or of the normal world slots. The back,
//! side and pincer attack slots of the fields, the alternate and two-member
//! world slots and the chocobo slots are special.
//!
//! [`collect`] fails when a field with an encounter table is in no logic
//! region and not in an excluded list of `world.toml`, when a region field
//! switches tables without a `[[field_table]]` entry, and when an input names
//! a field that does not exist or that needs no entry.

use super::encounters::{Coverage, Travel};
use super::input::WorldInput;
use super::reveal::RevealRules;
use super::write::quote;

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::fld::EncounterTable;
use lifestream_formats::world::encounter::formation::PackedWorldFormation;
use lifestream_formats::world::encounter::table::WorldEncounterTable;
use lifestream_formats::world::terrain::attributes::TerrainType;
use lifestream_formats::{MapList, Scene, WorldEncounters, FLD};
use lifestream_randomizer_logic::definition::{enemy_event_key, RANDOM_BATTLES};
use lifestream_vfs::{VFSPath, VFS};
use lifestream_vm_field::{FieldOpcode, ParsedArena};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Rolls of the normal, alternate and two-member world slots: a random byte
/// shifted by 8. A mastered Pre-Emptive materia shifts the alternate rolls by
/// 9, which only removes rolls that a shift by 8 gives as well.
const SLOT_ROLL: Roll = Roll {
    step: 0x100,
    highest: 0xff << 8,
};

/// Rolls of the chocobo world slots with the lowest Chocobo Lure rating: a
/// random byte times `0x1000 / rating`. A Chocobo Lure at level 1 gives
/// rating 8 (kernel materia 9), so the roll is the byte times `0x200`. Higher
/// ratings shorten the range of the rolls.
const CHOCOBO_ROLL: Roll = Roll {
    step: 0x200,
    highest: 0xff << 9,
};

/// Describes the roll values of a weighted world slot list: multiples of
/// `step` up to `highest`.
struct Roll {
    step: u32,
    highest: u32,
}

/// Sum of the field slot chances out of 64.
const FIELD_CHANCE: u32 = 64;

/// Holds the encounter tables of a field.
struct FieldEncounters {
    /// Table 0 and table 1.
    tables: [EncounterTable; 2],
    /// Whether a script of the field selects a table with `BTLTB`.
    switches: bool,
}

/// Holds the rules of a formation source in a region: any of the rules
/// gives the formation; `None` when a slot without a rule gives it.
type Source = Option<BTreeSet<String>>;

/// Holds a formation of the random encounters.
#[derive(Default)]
struct Formation {
    /// Enemies that can die in the formation and in its chained formations.
    enemies: BTreeSet<u16>,
    /// Sources by region and field. World encounters have no field.
    sources: BTreeMap<(String, Option<String>), Source>,
    /// Whether a normal slot without a rule holds the formation.
    regular: bool,
    /// Whether a chocobo slot holds the formation.
    chocobo: bool,
}

/// Lists the slot kinds of the encounter tables.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// Normal field or world slot.
    Normal,
    /// Back, side or pincer attack field slot; alternate or two-member world slot.
    Special,
    /// Chocobo world slot.
    Chocobo,
}

/// First id of the enemy locations; the id adds the lowest enemy id of the
/// location, which must be below 1000 to stay in the 7000 block.
const ENEMY_LOCATION_BASE: u32 = 7000;
/// Steal location IDs add the lowest enemy ID in the group to this base.
const STEAL_LOCATION_BASE: u32 = 9000;
/// Morph location IDs add the lowest enemy ID in the group to this base.
const MORPH_LOCATION_BASE: u32 = 10000;

/// Region of the enemy locations. The start region has an exit without a
/// rule to it; the rule of each location decides the access.
const ENEMY_REGION: &str = "random_encounters";

/// Key of the generated Yuffie fight, which the definition turns into an
/// event of the same key.
const YUFFIE_FIGHT: &str = "yuffie_fight";

/// Display name of the Yuffie fight event.
const YUFFIE_FIGHT_NAME: &str = "Yuffie Fight";

/// Resolves formations to the enemies that can die in them.
struct Resolver<'a> {
    scene: &'a Scene,
    reveal: RevealRules<'a>,
}

/// Holds the formations of the random encounters.
pub struct Enemies {
    /// Formations by id.
    formations: BTreeMap<u16, Formation>,
    /// Regions whose random encounters can start the Yuffie fight.
    yuffie: BTreeSet<String>,
    /// Name in the data set language and formations of every enemy of the
    /// scene data.
    scene: BTreeMap<u16, (String, BTreeSet<u16>)>,
}

/// Holds the field list of a region of `regions.toml`.
#[derive(Deserialize)]
struct RegionFields {
    key: String,
    #[serde(default)]
    fields: Vec<String>,
}

/// Holds the regions of `regions.toml`.
#[derive(Deserialize)]
struct RegionsFile {
    region: Vec<RegionFields>,
}

/// Returns the enemies of the random encounters of the regions.
///
/// `random` holds the generated regions with random encounters; `regions`
/// is the path of `regions.toml`, whose regions list their fields.
pub fn collect(
    vfs: &VFS,
    input: &WorldInput,
    random: &[(String, Travel, Coverage)],
    regions: &Path,
) -> Result<Enemies> {
    let scene = vfs.get_parsed::<Scene>(&VFSPath::from("ff7/data/lang/battle/scene.bin"))?;
    let world = vfs.get_parsed::<WorldEncounters>(&VFSPath::from("ff7/data/wm/enc_w.bin"))?;
    let mut enemies = Enemies {
        formations: BTreeMap::new(),
        yuffie: BTreeSet::new(),
        scene: scene_enemies(&scene),
    };
    let mut resolver = Resolver {
        scene: &scene,
        reveal: RevealRules::new(&input.hidden_enemies),
    };
    for (region, travel, coverage) in random {
        for (area, terrain) in &coverage.terrains {
            let table = world.table(*area, *terrain);
            for (formation, rule, slot) in world_formations(table, input) {
                enemies.add(&mut resolver, region, None, formation, rule, slot)?;
            }
            // The Yuffie branch needs a successful roll of an enabled table
            // on forest or jungle terrain of an area with a chance.
            if table.enabled()
                && matches!(terrain, TerrainType::Forest | TerrainType::Jungle)
                && WorldEncounters::yuffie_chance(*area) > 0
            {
                enemies.yuffie.insert(region.clone());
            }
        }
        if *travel == Travel::Foot {
            for (area, terrain) in &coverage.chocobo_terrains {
                let table = world.table(*area, *terrain);
                if !table.enabled() {
                    continue;
                }
                for slot in reachable(&table.chocobo, &CHOCOBO_ROLL) {
                    enemies.add(
                        &mut resolver,
                        region,
                        None,
                        slot,
                        Some(&input.wild_chocobo),
                        Slot::Chocobo,
                    )?;
                }
            }
        }
    }

    let text = fs::read_to_string(regions)
        .with_context(|| format!("cannot read {}", regions.display()))?;
    let file: RegionsFile =
        toml_edit::de::from_str(&text).with_context(|| format!("{}", regions.display()))?;
    let fields = field_encounters(vfs)?;
    let excluded: BTreeSet<&str> = input
        .excluded_fields
        .iter()
        .flat_map(|list| list.fields.iter().map(String::as_str))
        .collect();
    let mut listed = BTreeSet::new();
    for region in &file.region {
        for name in &region.fields {
            let field = fields
                .get(name)
                .with_context(|| format!("region {} lists unknown field {name}", region.key))?;
            ensure!(
                !excluded.contains(name.as_str()),
                "field {name} is in region {} and in an excluded list",
                region.key
            );
            listed.insert(name.as_str());
            let table = match input.field_tables.iter().find(|entry| entry.field == *name) {
                Some(entry) => entry.table,
                None if field.switches => bail!(
                    "field {name} of region {} selects tables with BTLTB; add a \
                     [[field_table]] entry to world.toml",
                    region.key
                ),
                None => 0,
            };
            let Some(table) = field.tables.get(usize::from(table)) else {
                bail!("field {name} has no table {table}");
            };
            // The Shinra Building has a single region. Each keycard opens
            // the next set of floors for encounters as well as treasure.
            let access = match name.as_str() {
                "blin60_1" => Some(1),
                "blin61" | "blin62_1" => Some(2),
                "blin63_1" | "blin64" | "blin65_1" | "blin65_2" => Some(3),
                "blin66_1" | "blin671b" | "blin67_2" | "blin673b" => Some(4),
                "blin68_1" | "blin68_2" | "blin69_1" | "blin70_1" | "blin70_3" => Some(5),
                _ => None,
            };
            let rule = access.map(|count| format!("shinra_keycard >= {count}"));
            for (formation, slot) in field_formations(table) {
                enemies.add(
                    &mut resolver,
                    &region.key,
                    Some(name),
                    formation,
                    rule.as_ref(),
                    slot,
                )?;
            }
        }
    }
    for entry in &input.field_tables {
        let switches = fields.get(&entry.field).is_some_and(|field| field.switches);
        ensure!(
            switches && listed.contains(entry.field.as_str()),
            "field_table {} names a field that no region lists or that does not select tables",
            entry.field
        );
    }
    for name in &excluded {
        ensure!(
            fields
                .get(*name)
                .is_some_and(|field| has_encounters(&field.tables)),
            "excluded field {name} does not exist or has no encounter table"
        );
    }
    let missing: Vec<&str> = fields
        .iter()
        .filter(|(name, field)| {
            has_encounters(&field.tables)
                && !listed.contains(name.as_str())
                && !excluded.contains(name.as_str())
        })
        .map(|(name, _)| name.as_str())
        .collect();
    if !missing.is_empty() {
        bail!(
            "fields with encounter tables in no region and no excluded list of world.toml: {}",
            missing.join(", ")
        );
    }
    for entry in &input.hidden_enemies {
        ensure!(
            resolver.reveal.used.contains(&entry.enemy),
            "hidden_enemy {} decides no hidden slot of a source formation",
            entry.enemy
        );
    }
    Ok(enemies)
}

impl Enemies {
    /// Adds a slot of the formation as a source in the region.
    fn add(
        &mut self,
        resolver: &mut Resolver,
        region: &str,
        field: Option<&str>,
        formation: u16,
        rule: Option<&String>,
        slot: Slot,
    ) -> Result<()> {
        if !self.formations.contains_key(&formation) {
            let enemies = formation_enemies(resolver, formation)?;
            self.formations.insert(
                formation,
                Formation {
                    enemies,
                    ..Formation::default()
                },
            );
        }
        let Some(entry) = self.formations.get_mut(&formation) else {
            return Ok(());
        };
        entry.regular |= slot == Slot::Normal && (field.is_some() || rule.is_none());
        entry.chocobo |= slot == Slot::Chocobo;
        let source = entry
            .sources
            .entry((region.to_string(), field.map(str::to_owned)))
            .or_insert_with(|| Some(BTreeSet::new()));
        match (rule, source.as_mut()) {
            (None, _) => *source = None,
            (Some(rule), Some(rules)) => {
                rules.insert(rule.clone());
            }
            (Some(_), None) => {}
        }
        Ok(())
    }

    /// Prints the enemies of the scene data that no source reaches.
    pub fn explain(&self) {
        let reached: BTreeSet<u16> = self
            .formations
            .values()
            .flat_map(|formation| formation.enemies.iter().copied())
            .collect();
        let missing: Vec<_> = self
            .scene
            .iter()
            .filter(|(id, _)| !reached.contains(id))
            .collect();
        let yuffie: Vec<&str> = self.yuffie.iter().map(String::as_str).collect();
        println!("Yuffie fight regions: {}", yuffie.join(", "));
        println!(
            "{} enemies with a source, {} without:",
            reached.len(),
            missing.len()
        );
        for (id, (name, formations)) in missing {
            let list: Vec<String> = formations.iter().map(u16::to_string).collect();
            println!("  enemy {id} {name}: formations {}", list.join(", "));
        }
    }

    /// Returns the TOML text of the formations.
    ///
    /// The header lists the excluded fields and the field tables of the
    /// input with their reasons. `pools` holds the pool rule by formation id.
    pub fn to_toml(&self, input: &WorldInput, pools: &BTreeMap<u16, String>) -> String {
        let mut text = String::from(
            "# Generated by `tools randomizer world` from randomizer/data/world.toml,\n\
             # randomizer/data/regions.toml and the encounter tables of the world map\n\
             # and the fields. Do not edit: change the inputs and run the command again.\n\
             #\n\
             # The definition adds an event `enemy_<id>` per enemy, reached when a\n\
             # source of a formation with the enemy is. `special` marks a formation\n\
             # that no normal slot without a rule holds; `chocobo` marks a formation\n\
             # of the chocobo slots. `pool` names the characters that all sources of\n\
             # a formation need; without them the formation stays out of the enemy\n\
             # shuffle.\n\
             # Comments name the enemies of a formation.\n\
             #\n\
             # Field tables:\n",
        );
        for entry in &input.field_tables {
            text.push_str(&format!(
                "# - {} table {}: {}\n",
                entry.field, entry.table, entry.reason
            ));
        }
        text.push_str("#\n# Hidden enemies:\n");
        for entry in &input.hidden_enemies {
            let decision = if entry.counts { "counts" } else { "no source" };
            text.push_str(&format!(
                "# - enemy {} {decision}: {}\n",
                entry.enemy, entry.reason
            ));
        }
        text.push_str("#\n# Excluded fields:\n");
        for list in &input.excluded_fields {
            text.push_str(&format!("# - {}:\n", list.reason));
            wrap(&mut text, "#   ", &list.fields.join(", "));
        }
        if !self.yuffie.is_empty() {
            text.push_str(&format!(
                "\n# Forest and jungle triangles of the areas with a Yuffie chance.\n\
                 [[fight]]\nkey = {}\nname = {}\n",
                quote(YUFFIE_FIGHT),
                quote(YUFFIE_FIGHT_NAME)
            ));
            for region in &self.yuffie {
                text.push_str(&format!("\n[[fight.source]]\nregion = {}\n", quote(region)));
            }
        }
        for (id, formation) in &self.formations {
            let ids: Vec<String> = formation.enemies.iter().map(u16::to_string).collect();
            let names: Vec<&str> = formation
                .enemies
                .iter()
                .filter_map(|enemy| self.scene.get(enemy).map(|(name, _)| name.as_str()))
                .collect();
            text.push_str(&format!(
                "\n[[formation]]\nid = {id}\n# {}\nenemies = [{}]\n",
                names.join(", "),
                ids.join(", ")
            ));
            if !formation.regular {
                text.push_str("special = true\n");
            }
            if formation.chocobo {
                text.push_str("chocobo = true\n");
            }
            if let Some(pool) = pools.get(id) {
                text.push_str(&format!("pool = {}\n", quote(pool)));
            }
            for ((region, field), source) in &formation.sources {
                text.push_str(&format!(
                    "\n[[formation.source]]\nregion = {}\n",
                    quote(region)
                ));
                if let Some(name) = field {
                    text.push_str(&format!("field = {}\n", quote(name)));
                }
                if let Some(rules) = source {
                    let rule = match rules.len() {
                        1 => rules.iter().cloned().collect::<String>(),
                        _ => {
                            let parts: Vec<String> =
                                rules.iter().map(|rule| format!("({rule})")).collect();
                            parts.join(" | ")
                        }
                    };
                    text.push_str(&format!("requires = {}\n", quote(&rule)));
                }
            }
        }
        text
    }
}

impl Enemies {
    /// Returns the TOML text of the enemy locations.
    ///
    /// The enemies of the formations with the same name share a location in
    /// region [`ENEMY_REGION`] for each of drops, steals and Morph rewards.
    /// IDs add the lowest enemy ID to the base of each location kind.
    /// `pools` holds the pool rule by location key; every location also needs
    /// [`RANDOM_BATTLES`]. Unbeatable enemies only have a steal.
    /// Fails when an unbeatable enemy names no
    /// enemy of the formations or when two names give the same key.
    pub fn locations_toml(
        &self,
        input: &WorldInput,
        pools: &BTreeMap<String, String>,
    ) -> Result<String> {
        let mut by_name: BTreeMap<&str, BTreeSet<u16>> = BTreeMap::new();
        for enemy in self
            .formations
            .values()
            .flat_map(|formation| &formation.enemies)
        {
            let (name, _) = self
                .scene
                .get(enemy)
                .with_context(|| format!("enemy {enemy} is not in the scene data"))?;
            by_name.entry(name.as_str()).or_default().insert(*enemy);
        }
        for entry in &input.unbeatable_enemies {
            ensure!(
                by_name.contains_key(entry.name.as_str()),
                "unbeatable_enemy {} names no enemy of the formations",
                entry.name
            );
        }
        let mut checks: Vec<(u16, &str, &BTreeSet<u16>)> = Vec::new();
        for (name, enemies) in &by_name {
            if let Some(&lowest) = enemies.first() {
                checks.push((lowest, name, enemies));
            }
        }
        checks.sort_unstable_by_key(|(lowest, ..)| *lowest);
        let mut text = String::from(
            "# Generated by `tools randomizer world` from the formations of\n\
             # randomizer/data/enemies.generated.toml. Do not edit: change the inputs\n\
             # and run the command again.\n\
             #\n\
             # Enemy checks: the first defeat of an enemy. Enemies with the same name\n\
             # share a check. The id is 7000 plus the lowest enemy id. The enemy\n\
             # shuffle moves enemies, so the events of the enemies decide the check.\n\
             # A check that a character is needed for leaves the game with it; all\n\
             # checks leave the game at an encounter rate of 0 %.\n\
             #\n\
             # Unbeatable enemies without a drop check:\n",
        );
        for entry in &input.unbeatable_enemies {
            text.push_str(&format!("# - {}:\n", entry.name));
            wrap(&mut text, "#   ", &entry.reason);
        }
        let mut keys = BTreeSet::new();
        let mut steals = String::from(
            "\n# Steal checks use 9000 plus the lowest enemy ID and require a theft command.\n",
        );
        let mut morphs =
            String::from("\n# Morph checks require a finishing blow on a defeatable enemy.\n");
        for (lowest, name, enemies) in checks {
            let slug: String = name
                .to_lowercase()
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("_");
            let key = format!("enemy_{slug}");
            ensure!(
                keys.insert(key.clone()),
                "enemy names give the key {key} twice"
            );
            ensure!(
                lowest < 1000,
                "enemy {lowest} is outside the id block of the enemy locations"
            );
            let id = ENEMY_LOCATION_BASE + u32::from(lowest);
            let rule: Vec<String> = enemies
                .iter()
                .map(|enemy| format!("event.{}", enemy_event_key(*enemy)))
                .collect();
            let ids: Vec<String> = enemies.iter().map(u16::to_string).collect();
            let pool = match pools.get(&key) {
                Some(pool) => format!("{RANDOM_BATTLES} & ({pool})"),
                None => RANDOM_BATTLES.to_string(),
            };
            let rule = rule.join(" | ");
            let ids = ids.join(", ");
            if !input
                .unbeatable_enemies
                .iter()
                .any(|entry| entry.name == name)
            {
                text.push_str(&format!(
                    "\n[[location]]\nkey = {}\nid = {id}\nname = {}\nregion = {}\nkind = \"enemy\"\n\
                     requires = {}\nbinding = {{ enemy = {{ enemies = [{ids}] }} }}\npool = {}\n",
                    quote(&key),
                    quote(&format!("Enemy: {name}")),
                    quote(ENEMY_REGION),
                    quote(&rule),
                    quote(&pool),
                ));
                let morph_id = MORPH_LOCATION_BASE + u32::from(lowest);
                morphs.push_str(&format!(
                    "\n[[location]]\nkey = {}\nid = {morph_id}\nname = {}\nregion = {}\nkind = \"enemy_morph\"\n\
                     requires = {}\nbinding = {{ enemy_morph = {{ enemies = [{ids}] }} }}\npool = {}\n",
                    quote(&format!("morph_{slug}")),
                    quote(&format!("Morph: {name}")),
                    quote(ENEMY_REGION),
                    quote(&format!("({rule}) & (morph | master_command)")),
                    quote(&pool),
                ));
            }
            let steal_id = STEAL_LOCATION_BASE + u32::from(lowest);
            steals.push_str(&format!(
                "\n[[location]]\nkey = {}\nid = {steal_id}\nname = {}\nregion = {}\nkind = \"enemy_steal\"\n\
                 requires = {}\nbinding = {{ enemy_steal = {{ enemies = [{ids}] }} }}\npool = {}\n",
                quote(&format!("steal_{slug}")),
                quote(&format!("Steal: {name}")),
                quote(ENEMY_REGION),
                quote(&format!("({rule}) & (steal | master_command)")),
                quote(&pool),
            ));
        }
        text.push_str(&steals);
        text.push_str(&morphs);
        Ok(text)
    }
}

/// Appends a comment text in lines of at most 78 characters.
fn wrap(text: &mut String, prefix: &str, words: &str) {
    let mut line = String::from(prefix);
    for word in words.split(' ') {
        if line.len() > prefix.len() && line.len() + word.len() + 1 > 78 {
            text.push_str(line.trim_end());
            text.push('\n');
            line = String::from(prefix);
        }
        line.push_str(word);
        line.push(' ');
    }
    text.push_str(line.trim_end());
    text.push('\n');
}

/// Returns the name and formations of every enemy of the scene data.
fn scene_enemies(scene: &Scene) -> BTreeMap<u16, (String, BTreeSet<u16>)> {
    let mut enemies: BTreeMap<u16, (String, BTreeSet<u16>)> = BTreeMap::new();
    for (index, collection) in scene.battle_collections.iter().enumerate() {
        for (id, data) in collection.enemy_ids.iter().zip(&collection.enemy_data) {
            if *id != u16::MAX {
                enemies.entry(*id).or_insert_with(|| {
                    (
                        data.name.to_string().trim_end().to_string(),
                        BTreeSet::new(),
                    )
                });
            }
        }
        for (slot, (config, formation)) in collection
            .battle_configs
            .iter()
            .zip(&collection.formations)
            .enumerate()
        {
            if config.location_id.is_none() {
                continue;
            }
            // Formation ids count four per collection.
            let Ok(id) = u16::try_from(index * 4 + slot) else {
                continue;
            };
            for enemy in formation.iter().filter_map(|data| data.enemy_id) {
                if let Some((_, formations)) = enemies.get_mut(&enemy) {
                    formations.insert(id);
                }
            }
        }
    }
    enemies
}

/// Returns the enemies that can die in a formation and in the formations that
/// it chains to.
///
/// Fails for a formation that the scene data does not hold.
fn formation_enemies(resolver: &mut Resolver, formation: u16) -> Result<BTreeSet<u16>> {
    let scene = resolver.scene;
    let mut enemies = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut next = Some(formation);
    while let Some(current) = next.filter(|current| visited.insert(*current)) {
        // Formation ids count four per collection.
        let collection_index = usize::from(current / 4);
        let collection = scene
            .battle_collections
            .get(collection_index)
            .context("formation beyond the scene data")?;
        let index = usize::from(current % 4);
        let (Some(config), Some(slots)) = (
            collection.battle_configs.get(index),
            collection.formations.get(index),
        ) else {
            bail!("formation {current} has no configuration");
        };
        ensure!(
            config.location_id.is_some(),
            "formation {current} is a placeholder"
        );
        for slot in slots {
            if resolver.reveal.counts(collection, collection_index, slot)? {
                enemies.extend(slot.enemy_id);
            }
        }
        next = config.next_battle_id;
    }
    Ok(enemies)
}

/// Returns the formations of a world table with the rule and the kind of their slot.
///
/// Chocobo slots are not part of the list.
fn world_formations<'a>(
    table: &WorldEncounterTable,
    input: &'a WorldInput,
) -> Vec<(u16, Option<&'a String>, Slot)> {
    if !table.enabled() {
        return Vec::new();
    }
    let mut formations: Vec<(u16, Option<&String>, Slot)> = reachable(&table.normal, &SLOT_ROLL)
        .into_iter()
        .map(|formation| (formation, None, Slot::Normal))
        .collect();
    formations.extend(
        reachable(&table.alternate_pair, &SLOT_ROLL)
            .into_iter()
            .chain(reachable(&[table.alternate_single], &SLOT_ROLL))
            .map(|formation| (formation, None, Slot::Special)),
    );
    formations.extend(
        reachable(&[table.multiple_party], &SLOT_ROLL)
            .into_iter()
            .map(|formation| (formation, Some(&input.multiple_party), Slot::Special)),
    );
    formations
}

/// Returns the formations of the weighted world slots that a roll selects.
///
/// A slot wins the rolls from the running sum of the whole slot words before
/// it up to the sum that includes it.
fn reachable(slots: &[PackedWorldFormation], roll: &Roll) -> Vec<u16> {
    let mut before = 0_u32;
    let mut formations = Vec::new();
    for slot in slots {
        let end = before + u32::from(slot.0);
        let first = before.div_ceil(roll.step) * roll.step;
        if first < end && first <= roll.highest {
            formations.push(slot.formation());
        }
        before = end;
    }
    formations
}

/// Returns the formations of a field table that a roll can select, with the
/// kind of their slot.
///
/// Special slots roll first with their chance out of 64; the normal slots
/// roll only while the special chances leave room. The first five normal
/// slots need a chance; the sixth takes the rest of the 64.
fn field_formations(table: &EncounterTable) -> Vec<(u16, Slot)> {
    if !table.enabled || table.rate == 0 {
        return Vec::new();
    }
    let mut formations = Vec::new();
    let mut special = 0_u32;
    for slot in table
        .back_attacks
        .iter()
        .chain([&table.side_attack, &table.pincer_attack])
    {
        if slot.probability > 0 && special < FIELD_CHANCE {
            formations.push((slot.formation, Slot::Special));
        }
        special += u32::from(slot.probability);
    }
    if special >= FIELD_CHANCE {
        return formations;
    }
    let mut normal = 0_u32;
    for (index, slot) in table.normal.iter().enumerate() {
        let sixth = index == table.normal.len() - 1;
        if normal < FIELD_CHANCE && (sixth || slot.probability > 0) {
            formations.push((slot.formation, Slot::Normal));
        }
        normal += u32::from(slot.probability);
    }
    formations
}

/// Returns whether a field has an enabled table or a table with formations.
fn has_encounters(tables: &[EncounterTable; 2]) -> bool {
    tables.iter().any(|table| {
        table.enabled
            || table
                .normal
                .iter()
                .chain(&table.back_attacks)
                .chain([&table.side_attack, &table.pincer_attack])
                .any(|slot| slot.formation != 0)
    })
}

/// Returns the encounter tables of every field of the maplist by name.
fn field_encounters(vfs: &VFS) -> Result<BTreeMap<String, FieldEncounters>> {
    let maplist = vfs.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;
    let mut fields = BTreeMap::new();
    for name in &maplist.fields {
        let path = VFSPath::from(format!("ff7/data/field/{name}"));
        if !vfs.file_exists(&path) {
            continue;
        }
        let field = vfs.get_parsed::<FLD>(&path)?;
        let switches = match field.entities.is_empty() {
            true => false,
            false => {
                let arena =
                    ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena)
                        .with_context(|| format!("field {name} scripts"))?;
                (0..arena.len())
                    .any(|pc| matches!(arena.get(pc), Some((_, FieldOpcode::BtlTb { .. }))))
            }
        };
        fields.insert(
            name.clone(),
            FieldEncounters {
                tables: field.encounters,
                switches,
            },
        );
    }
    Ok(fields)
}
