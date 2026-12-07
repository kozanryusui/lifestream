//! Decompiles and compiles the gameplay sections of `KERNEL.BIN`.
//!
//! | Path | Section | Records |
//! | --- | --- | --- |
//! | `kernel/commands.toml` | 0 | `[[command]]` |
//! | `battle/attacks.toml` | 1 | Attacks 0 to 127, see [`crate::asset::battle::attack`] |
//! | `kernel/characters.toml` | 2 | `[[character]]` growth and Limit records and the battle tables |
//! | `kernel/initial_state.toml` | 3 | `[[character]]` records, party, inventory, materia, gil, timers |
//! | `kernel/items.toml`, `weapons.toml`, `armor.toml`, `accessories.toml`, `materia.toml` | 4 to 8 | `[[item]]`, `[[weapon]]`, `[[armor]]`, `[[accessory]]`, `[[materia]]` |
//! | `kernel/texts/<table>.fftext` | 9 to 26 and `kernel2.bin` | Text tables, see [`texts`] |
//!
//! [`inventory`] holds the records with named values and [`records`] the others.
//!
//! Each record has its native `id`, in order from 0, and a `name`: the
//! identifier of its name in `kernel2.bin`, unique within its file. The other
//! keys are the record fields of `lifestream_formats::kernel::kernel1::raw` in native
//! units; [`inventory`] writes the engine-fixed values of commands, items,
//! equipment, and materia as names. Fields that every stock record fills with
//! the same value have no key; the compiler writes that value. The party AI
//! belongs to the battle AI language, and the `scene.bin` block lookup is
//! derived from the packed scene.

pub mod inventory;
pub mod records;
pub mod texts;

use crate::asset::battle;
use crate::asset::field::models::quoted;
use crate::asset::named::{Bits, CHARACTER};
use crate::asset::names::{camera_program, comment, Names};
use crate::asset::reader::{load, parse, Reader};
use crate::lang::identifier;
use crate::lang::text::{decode_field, FieldDomain};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use anyhow::{ensure, Result};
use lifestream_formats::kernel::kernel1::raw::{
    AccessoryRecord, ArmorRecord, CharacterSection, CommandRecord, GrowthRecord, InitCharacter,
    InitSection, ItemRecord, KernelFile, MateriaRecord, WeaponRecord,
};
use lifestream_formats::kernel::kernel1::AttackRecord;
use lifestream_formats::kernel::TextArchive;
use std::array::from_fn;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::Path;
use toml_edit::{Item, Table, Value};

/// Value of a record field in a source file.
pub trait Field: Sized {
    /// Returns the TOML text of the value.
    fn text(&self) -> String;
    /// Returns the value of an integer field, or `None` for other fields.
    fn number(&self) -> Option<u32> {
        None
    }
    /// Returns the value of key `key` of `table`.
    fn read(reader: &mut Reader, table: &Table, key: &str) -> Self;
}

/// Implements [`Field`] for an integer type with its range.
macro_rules! integer_field {
    ($($type:ty),*) => {$(
        impl Field for $type {
            fn text(&self) -> String {
                self.to_string()
            }
            fn number(&self) -> Option<u32> {
                u32::try_from(*self).ok()
            }
            fn read(reader: &mut Reader, table: &Table, key: &str) -> Self {
                reader.integer(table, key, i64::from(<$type>::MIN), i64::from(<$type>::MAX)) as $type
            }
        }
    )*};
}

integer_field!(u8, i8, u16, u32);

impl<T: Field + Copy + Default, const N: usize> Field for [T; N] {
    fn text(&self) -> String {
        let items: Vec<String> = self.iter().map(Field::text).collect();
        format!("[{}]", items.join(", "))
    }
    fn read(reader: &mut Reader, table: &Table, key: &str) -> Self {
        let mut values = [T::default(); N];
        let item = table.get(key);
        let array = item.and_then(|item| item.as_array());
        match array {
            Some(array) if array.len() == N => {
                for (index, value) in values.iter_mut().enumerate() {
                    // Each element reads through a one-key table, so that it keeps the range check.
                    let mut element = Table::new();
                    if let Some(found) = array.get(index) {
                        element.insert(key, Item::Value(found.clone()));
                    }
                    *value = T::read(reader, &element, key);
                }
            }
            _ => reader.error(item, table, format!("`{key}` needs {N} values")),
        }
        values
    }
}

/// Record type with source fields and fixed fields.
pub trait Record: Sized {
    /// Keys of the source fields.
    const KEYS: &'static [&'static str];
    /// Bit fields written as a boolean key per bit, with their key prefixes.
    const BITS: &'static [(&'static Bits, &'static str)] = &[];
    /// Appends the `key = value` lines of the source fields, with `names` in ID comments.
    ///
    /// Fails when a fixed field differs from its stock fill.
    fn render(&self, out: &mut String, names: &Names) -> Result<()>;
    /// Returns the record of a table, with the fixed fields at their fill.
    fn read(reader: &mut Reader, table: &Table) -> Self;
}

/// Implements [`Record`] for a struct from its source fields and fixed fields.
#[macro_export]
macro_rules! record {
    ($type:ty { $($field:ident),* $(,)? } fixed { $($fixed:ident = $value:expr),* $(,)? }) => {
        impl $crate::asset::kernel::Record for $type {
            const KEYS: &'static [&'static str] = &[$(stringify!($field)),*];
            fn render(
                &self,
                out: &mut String,
                _names: &$crate::asset::names::Names,
            ) -> anyhow::Result<()> {
                use std::fmt::Write;
                $(anyhow::ensure!(
                    self.$fixed == $value,
                    concat!("`", stringify!($fixed), "` differs from its stock fill")
                );)*
                $(let _ = writeln!(
                    out,
                    "{} = {}{}",
                    stringify!($field),
                    $crate::asset::kernel::Field::text(&self.$field),
                    $crate::asset::kernel::note(
                        stringify!($field),
                        $crate::asset::kernel::Field::number(&self.$field),
                    ),
                );)*
                Ok(())
            }
            fn read(reader: &mut $crate::asset::reader::Reader, table: &toml_edit::Table) -> Self {
                Self {
                    $($field: $crate::asset::kernel::Field::read(reader, table, stringify!($field)),)*
                    $($fixed: $value,)*
                }
            }
        }
    };
}

/// Returns the ID comment of a record field: the camera of the camera fields, else an empty text.
pub fn note(key: &str, value: Option<u32>) -> String {
    match key {
        "camera" | "camera_single" | "camera_multiple" => {
            comment(value.and_then(camera_program).as_deref())
        }
        _ => String::new(),
    }
}

/// Returns unique identifiers for names: a name that an earlier record has gets `_<id>`; an empty name becomes `<family><id>`.
pub fn identifiers(names: &[String], family: &str) -> Vec<String> {
    let mut used = BTreeSet::new();
    names
        .iter()
        .enumerate()
        .map(|(id, name)| {
            let mut base = identifier(name);
            if base.is_empty() {
                base = format!("{family}{id}");
            }
            let name = match used.contains(&base) {
                true => format!("{base}_{id}"),
                false => base,
            };
            used.insert(name.clone());
            name
        })
        .collect()
}

/// Returns the text of a record file: `[[key]]` records with `id`, `name`, and their fields.
///
/// `names` holds the record names, and `id_names` the names of the ID comments.
pub fn render_records<T: Record>(
    key: &str,
    records: &[T],
    names: &[String],
    id_names: &Names,
) -> Result<String> {
    let mut out = String::from("schema_version = 1\n");
    for (id, record) in records.iter().enumerate() {
        let name = names.get(id).map_or("", String::as_str);
        let _ = write!(out, "\n[[{key}]]\nid = {id}\nname = {}\n", quoted(name));
        record.render(&mut out, id_names)?;
    }
    Ok(out)
}

/// Returns the records and names of a record file with `count` records.
pub fn read_records<T: Record>(
    source: &SourceFile,
    key: &str,
    count: usize,
) -> Result<(Vec<T>, Vec<String>), CheckedFile> {
    read_records_with(source, key, count, &[])
}

/// Returns the party of key `party`: three character names, `"empty"` for an empty slot.
fn read_party(reader: &mut Reader, state: &Table) -> [u8; 3] {
    let value = state.get("party").and_then(Item::as_value);
    let mut party = [0xFF; 3];
    match value.and_then(Value::as_array) {
        Some(array) if array.len() == 3 => {
            for (slot, entry) in party.iter_mut().zip(array.iter()) {
                *slot = CHARACTER.value(reader, Some(entry), state, "party") as u8;
            }
        }
        _ => reader.value_error(value, state, "`party` needs three character names"),
    }
    party
}

/// Party AI names by character group, which also name the growth and initial records.
pub const CHARACTERS: [&str; 12] = [
    "cloud",
    "barret",
    "tifa",
    "aerith",
    "red_xiii",
    "yuffie",
    "cait_sith",
    "vincent",
    "cid",
    "young_cloud",
    "sephiroth",
    "chocobo",
];

/// Record files of the list sections: file, record key, `kernel2.bin` name table, and family name.
const LISTS: [(&str, &str, usize, &str); 6] = [
    ("commands.toml", "command", 8, "command"),
    ("items.toml", "item", 10, "item"),
    ("weapons.toml", "weapon", 11, "weapon"),
    ("armor.toml", "armor", 12, "armor"),
    ("accessories.toml", "accessory", 13, "accessory"),
    ("materia.toml", "materia", 14, "materia"),
];

/// Returns the decoded names of a `kernel2.bin` name table with `count` entries.
fn table_names(texts: &TextArchive, table: usize, count: usize) -> Vec<String> {
    let Some(bytes) = texts.tables.get(table) else {
        return vec![String::new(); count];
    };
    (0..count)
        .map(|index| {
            battle::table_entry(bytes, index)
                .and_then(|entry| decode_field(entry, &FieldDomain::Field))
                .unwrap_or_default()
        })
        .collect()
}

/// Returns the TOML text of a list of packed slots `{ slot, <key>, <amount> }` for the occupied slots.
///
/// `names` holds the names of the `<key>` values for the comments.
#[allow(clippy::too_many_arguments)]
fn render_slots(
    out: &mut String,
    name: &str,
    slots: &[u32],
    key: &str,
    amount: &str,
    bits: u32,
    empty: u32,
    names: &[String],
) {
    for (slot, word) in slots.iter().enumerate() {
        if *word == empty {
            continue;
        }
        let mask = (1u32 << bits) - 1;
        let value = word & mask;
        let label = usize::try_from(value)
            .ok()
            .and_then(|index| names.get(index))
            .map(String::as_str);
        let _ = write!(
            out,
            "\n[[{name}]]\nslot = {slot}\n{key} = {value}{}\n{amount} = {}\n",
            comment(label),
            word >> bits
        );
    }
}

/// Returns the packed slots of `[[name]]` records.
fn read_slots<const N: usize>(
    reader: &mut Reader,
    root: &Table,
    name: &str,
    key: &str,
    amount: &str,
    bits: u32,
    empty: u32,
    width: u32,
) -> [u32; N] {
    let mut slots = [empty; N];
    for table in reader.tables(root, name) {
        reader.known_keys(table, &["slot", key, amount]);
        let slot = reader.integer(table, "slot", 0, N as i64 - 1) as usize;
        let value = reader.integer(table, key, 0, (1i64 << bits) - 1) as u32;
        let count = reader.integer(table, amount, 0, (1i64 << (width - bits)) - 1) as u32;
        if let Some(target) = slots.get_mut(slot) {
            *target = value | (count << bits);
        }
    }
    slots
}

/// Writes the kernel record files into `catalog/kernel/`.
///
/// `id_names` holds the names of the ID comments.
pub fn decompile(
    kernel: &KernelFile,
    texts: &TextArchive,
    id_names: &Names,
    catalog: &Path,
) -> Result<()> {
    let folder = catalog.join("kernel");
    fs::create_dir_all(&folder)?;
    let names = |index: usize, count: usize| {
        let (_, _, table, family) = LISTS[index];
        identifiers(&table_names(texts, table, count), family)
    };
    let files = [
        render_records(
            "command",
            &kernel.commands,
            &names(0, kernel.commands.len()),
            id_names,
        )?,
        render_records(
            "item",
            &kernel.items,
            &names(1, kernel.items.len()),
            id_names,
        )?,
        render_records(
            "weapon",
            &kernel.weapons,
            &names(2, kernel.weapons.len()),
            id_names,
        )?,
        render_records(
            "armor",
            &kernel.armor,
            &names(3, kernel.armor.len()),
            id_names,
        )?,
        render_records(
            "accessory",
            &kernel.accessories,
            &names(4, kernel.accessories.len()),
            id_names,
        )?,
        render_records(
            "materia",
            &kernel.materia,
            &names(5, kernel.materia.len()),
            id_names,
        )?,
    ];
    for ((file, _, _, _), text) in LISTS.iter().zip(files) {
        fs::write(folder.join(file), text)?;
    }

    let section = &kernel.characters;
    ensure!(
        section.unused_tail == [0xFF; 2],
        "the bytes after the magic order are not 0xFF"
    );
    let growth_names: Vec<String> = CHARACTERS
        .iter()
        .take(9)
        .map(|name| name.to_string())
        .collect();
    let mut out = render_records("character", &section.growth, &growth_names, id_names)?;
    let _ = writeln!(out, "\n[tables]");
    let _ = writeln!(out, "stat_bonuses = {}", section.stat_bonuses.text());
    let _ = writeln!(out, "hp_bonuses = {}", section.hp_bonuses.text());
    let _ = writeln!(out, "mp_bonuses = {}", section.mp_bonuses.text());
    let curves: Vec<String> = section
        .curves
        .iter()
        .map(|curve| format!("    {},", curve.text()))
        .collect();
    let _ = writeln!(out, "curves = [\n{}\n]", curves.join("\n"));
    let _ = writeln!(out, "random_table = {}", section.random_table.text());
    let _ = writeln!(out, "magic_order = {}", section.magic_order.text());
    fs::write(folder.join("characters.toml"), out)?;

    let init = &kernel.init;
    ensure!(
        init.unused_party == 0xFF && init.reserved == [0xFF; 32],
        "an unused initialization byte is not 0xFF"
    );
    let character_names: Vec<String> = init
        .characters
        .iter()
        .map(|character| {
            CHARACTERS.get(usize::from(character.id)).map_or_else(
                || format!("character{}", character.id),
                |name| name.to_string(),
            )
        })
        .collect();
    let mut out = render_records("character", &init.characters, &character_names, id_names)?;
    let _ = writeln!(out, "\n[state]");
    let party: Vec<String> = init
        .party
        .iter()
        .map(|id| CHARACTER.text(u32::from(*id)))
        .collect();
    let _ = writeln!(out, "party = [{}]", party.join(", "));
    let _ = writeln!(out, "gil = {}", init.gil);
    let _ = writeln!(out, "play_time = {:#010x}", init.play_time);
    let _ = writeln!(out, "countdown = {:#010x}", init.countdown);
    let _ = writeln!(out, "play_fraction = {:#010x}", init.play_fraction);
    let _ = writeln!(
        out,
        "countdown_fraction = {:#010x}",
        init.countdown_fraction
    );
    let inventory: Vec<u32> = init.inventory.iter().map(|word| u32::from(*word)).collect();
    render_slots(
        &mut out,
        "inventory",
        &inventory,
        "item",
        "quantity",
        9,
        0xFFFF,
        &id_names.inventory,
    );
    render_slots(
        &mut out,
        "materia",
        &init.materia,
        "materia",
        "ap",
        8,
        u32::MAX,
        &id_names.materia,
    );
    render_slots(
        &mut out,
        "stolen_materia",
        &init.stolen_materia,
        "materia",
        "ap",
        8,
        u32::MAX,
        &id_names.materia,
    );
    fs::write(folder.join("initial_state.toml"), out)?;
    Ok(())
}

/// Returns a record file of `catalog/kernel/`, or the checked file of its problems.
fn read_file<T: Record>(
    folder: &Path,
    file: &str,
    key: &str,
    count: usize,
) -> Result<Vec<T>, CheckedFile> {
    let source = load(folder, file)?;
    read_records::<T>(&source, key, count).map(|(records, _)| records)
}

/// Gameplay sections that the compiler fills from other languages.
pub struct KernelInputs {
    /// Attacks 0 to 127.
    pub attacks: Vec<AttackRecord>,
    /// Compiled party AI arena.
    pub party_ai: [u8; 2048],
    /// `scene.bin` block lookup.
    pub scene_lookup: [u8; 64],
    /// Encoded text sections 9 to 26.
    pub texts: Vec<Vec<u8>>,
}

/// Returns the value of `result`, or records its checked file in `failed`.
fn take<T>(failed: &mut Vec<CheckedFile>, result: Result<T, CheckedFile>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(file) => {
            failed.push(file);
            None
        }
    }
}

/// Returns the `KERNEL.BIN` sections of `catalog/kernel/` and the inputs, or the files with problems.
pub fn compile(catalog: &Path, inputs: KernelInputs) -> Result<KernelFile, Vec<CheckedFile>> {
    let folder = catalog.join("kernel");
    let mut failed = Vec::new();
    let commands = take(
        &mut failed,
        read_file::<CommandRecord>(&folder, "commands.toml", "command", 32),
    );
    let items = take(
        &mut failed,
        read_file::<ItemRecord>(&folder, "items.toml", "item", 128),
    );
    let weapons = take(
        &mut failed,
        read_file::<WeaponRecord>(&folder, "weapons.toml", "weapon", 128),
    );
    let armor = take(
        &mut failed,
        read_file::<ArmorRecord>(&folder, "armor.toml", "armor", 32),
    );
    let accessories = take(
        &mut failed,
        read_file::<AccessoryRecord>(&folder, "accessories.toml", "accessory", 32),
    );
    let materia = take(
        &mut failed,
        read_file::<MateriaRecord>(&folder, "materia.toml", "materia", 96),
    );
    let characters = take(
        &mut failed,
        load(&folder, "characters.toml").and_then(|source| read_characters(&source, &inputs)),
    );
    let init = take(
        &mut failed,
        load(&folder, "initial_state.toml").and_then(|source| read_init(&source)),
    );
    match (
        commands,
        items,
        weapons,
        armor,
        accessories,
        materia,
        characters,
        init,
    ) {
        (
            Some(commands),
            Some(items),
            Some(weapons),
            Some(armor),
            Some(accessories),
            Some(materia),
            Some(characters),
            Some(init),
        ) if failed.is_empty() => Ok(KernelFile {
            commands,
            attacks: inputs.attacks,
            characters,
            init,
            items,
            weapons,
            armor,
            accessories,
            materia,
            texts: inputs.texts,
        }),
        _ => Err(failed),
    }
}

/// Returns section 2 of `characters.toml` with the party AI and scene lookup of the inputs.
fn read_characters(
    source: &SourceFile,
    inputs: &KernelInputs,
) -> Result<CharacterSection, CheckedFile> {
    let (growth, _) = read_records_with::<GrowthRecord>(source, "character", 9, &["tables"])?;
    let document = parse(source)?;
    let mut reader = Reader::new();
    let tables = reader.optional_table(document.as_table(), "tables");
    let empty = Table::new();
    let tables = tables.unwrap_or(&empty);
    reader.known_keys(
        tables,
        &[
            "stat_bonuses",
            "hp_bonuses",
            "mp_bonuses",
            "curves",
            "random_table",
            "magic_order",
        ],
    );
    let curves: [[u8; 16]; 64] = Field::read(&mut reader, tables, "curves");
    let section = CharacterSection {
        growth: growth
            .try_into()
            .unwrap_or_else(|_| from_fn(|_| empty_growth())),
        stat_bonuses: Field::read(&mut reader, tables, "stat_bonuses"),
        hp_bonuses: Field::read(&mut reader, tables, "hp_bonuses"),
        mp_bonuses: Field::read(&mut reader, tables, "mp_bonuses"),
        curves,
        party_ai: inputs.party_ai,
        random_table: Field::read(&mut reader, tables, "random_table"),
        scene_lookup: inputs.scene_lookup,
        magic_order: Field::read(&mut reader, tables, "magic_order"),
        unused_tail: [0xFF; 2],
    };
    match reader.finish(source) {
        None => Ok(section),
        Some(file) => Err(file),
    }
}

/// Returns an empty growth record, a placeholder after a reported problem.
fn empty_growth() -> GrowthRecord {
    GrowthRecord {
        curves: [0; 9],
        unused_9: 0xFF,
        join_level: 0,
        unused_b: 0xFF,
        limits: [0; 12],
        kill_thresholds: [0; 2],
        use_thresholds: [0; 6],
        gauge_divisors: [0; 4],
    }
}

/// Returns section 3 of `initial_state.toml`.
fn read_init(source: &SourceFile) -> Result<InitSection, CheckedFile> {
    let (characters, _) = read_records_with::<InitCharacter>(
        source,
        "character",
        9,
        &["state", "inventory", "materia", "stolen_materia"],
    )?;
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    let empty = Table::new();
    let state = reader.optional_table(root, "state").unwrap_or(&empty);
    reader.known_keys(
        state,
        &[
            "party",
            "gil",
            "play_time",
            "countdown",
            "play_fraction",
            "countdown_fraction",
        ],
    );
    let inventory: [u32; 320] = read_slots(
        &mut reader,
        root,
        "inventory",
        "item",
        "quantity",
        9,
        0xFFFF,
        16,
    );
    let materia: [u32; 200] = read_slots(
        &mut reader,
        root,
        "materia",
        "materia",
        "ap",
        8,
        u32::MAX,
        32,
    );
    let stolen: [u32; 48] = read_slots(
        &mut reader,
        root,
        "stolen_materia",
        "materia",
        "ap",
        8,
        u32::MAX,
        32,
    );
    let Ok(characters) = <[InitCharacter; 9]>::try_from(characters) else {
        reader.error(None, root, "the file needs nine `[[character]]` records");
        return Err(reader.finish(source).unwrap_or_else(|| CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics: Vec::new(),
        }));
    };
    let section = InitSection {
        characters,
        party: read_party(&mut reader, state),
        unused_party: 0xFF,
        inventory: inventory.map(|word| word as u16),
        materia,
        stolen_materia: stolen,
        reserved: [0xFF; 32],
        gil: Field::read(&mut reader, state, "gil"),
        play_time: Field::read(&mut reader, state, "play_time"),
        countdown: Field::read(&mut reader, state, "countdown"),
        play_fraction: Field::read(&mut reader, state, "play_fraction"),
        countdown_fraction: Field::read(&mut reader, state, "countdown_fraction"),
    };
    match reader.finish(source) {
        None => Ok(section),
        Some(file) => Err(file),
    }
}

/// Returns the records of a record file that also has the top-level keys `extra`.
fn read_records_with<T: Record>(
    source: &SourceFile,
    key: &str,
    count: usize,
    extra: &[&str],
) -> Result<(Vec<T>, Vec<String>), CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    let mut known = vec!["schema_version", key];
    known.extend(extra);
    reader.known_keys(root, &known);
    let tables = reader.tables(root, key);
    if tables.len() != count {
        reader.error(
            root.get(key),
            root,
            format!("the file needs {count} `[[{key}]]` records"),
        );
    }
    let mut records = Vec::with_capacity(count);
    let mut names = Vec::with_capacity(count);
    let bit_keys: Vec<String> = T::BITS
        .iter()
        .flat_map(|(bits, prefix)| bits.keys(prefix))
        .collect();
    let mut fields = vec!["id", "name"];
    fields.extend(T::KEYS);
    fields.extend(bit_keys.iter().map(String::as_str));
    for (index, table) in tables.iter().enumerate() {
        reader.known_keys(table, &fields);
        if reader.integer(table, "id", 0, i64::from(u16::MAX)) as usize != index {
            reader.error(
                table.get("id"),
                table,
                format!("this record needs `id = {index}`"),
            );
        }
        names.push(reader.string(table, "name"));
        records.push(T::read(&mut reader, table));
    }
    match reader.finish(source) {
        None => Ok((records, names)),
        Some(file) => Err(file),
    }
}
