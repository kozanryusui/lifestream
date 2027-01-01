//! Applies a field patch to the script section of a field.
//!
//! For each entity that the patch names, the applier:
//!
//! 1. decodes the entity's code into operations with labels,
//! 2. compares the [`fingerprint`] of that code with the accepted ones,
//! 3. applies the edits of the patch in file order, then finds the messages
//!    of the reports in the edited code,
//! 4. encodes the code again, appends it to the script arena and points the
//!    entity's entry slots at it.
//!
//! The old code stays in the arena unused, so no other entity moves.

use super::code::{self, EntityOps, SLOT_COUNT};
use super::{Anchor, Condition, EntityPatch, Operation, Patch, Statement};
use crate::field::commands::{Nibble, SPECS};
use crate::field::convert::LowerNames;
use crate::field::lower::{Lowering, Op};
use crate::field::opcodes::Instruction;
use crate::memory::SavedNames;
use crate::structure::Node;

use anyhow::{bail, Context, Result};
use lifestream_formats::common::text::{Character, Field as FieldText, Text};
use lifestream_formats::fld::{Akao, AkaoEntry, Entity};
use lifestream_formats::FLD;
use std::collections::HashMap;

/// Lists the window and text speed instructions whose operands differ between languages.
const LAYOUT_MNEMONICS: &[&str] = &[
    "WINDOW", "WSIZW", "WSPCL", "WMOVE", "WMODE", "WROW", "MSPED",
];

/// Names the dialog operand of the text instructions; dialog ids differ between languages.
const TEXT_FIELD: &str = "text";

/// Reports a message whose dialog the caller fills with a reward or hint text.
#[derive(Clone, Debug)]
pub struct RewardSite {
    /// Entity name.
    pub entity: String,
    /// Dialog id of the message.
    pub dialog: u16,
    /// Text about the reward with `{item}` for the placed item; `None` for
    /// the received text of the caller. A reward with a text names the same
    /// check as the next reward of its entity without a text.
    pub template: Option<String>,
}

/// Reports a message or choice whose dialog the caller fills with a menu text.
#[derive(Clone, Debug)]
pub struct MenuSite {
    /// Dialog id of the message or choice.
    pub dialog: u16,
    /// Text with `{check:ID}` for the item of location `ID`.
    pub template: String,
}

/// Reports the results of an applied patch.
#[derive(Clone, Debug, Default)]
pub struct Applied {
    /// Messages that the `reward` operations named, in patch order.
    pub rewards: Vec<RewardSite>,
    /// Messages that the `hint` operations named, in patch order.
    pub hints: Vec<RewardSite>,
    /// Messages and choices that the `menu` operations named, in patch order.
    pub menus: Vec<MenuSite>,
}

/// Adds bytes to an FNV-1a hash; the value must not change between builds.
fn hash(state: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *state ^= u64::from(*byte);
        *state = state.wrapping_mul(0x0000_0100_0000_01B3);
    }
}

/// Adds an instruction to a fingerprint, without its language-dependent operands.
fn hash_instruction(state: &mut u64, instruction: &Instruction, skip_last: bool) {
    hash(state, instruction.mnemonic.as_bytes());
    if LAYOUT_MNEMONICS.contains(&instruction.mnemonic) {
        return;
    }
    let fields = instruction.fields();
    let count = instruction.values.len() - usize::from(skip_last && !instruction.values.is_empty());
    for (index, value) in instruction.values.iter().take(count).enumerate() {
        if fields
            .get(index)
            .is_some_and(|(name, _)| *name == TEXT_FIELD)
        {
            continue;
        }
        hash(state, &value.to_le_bytes());
    }
    hash(state, &instruction.payload);
}

/// Returns the fingerprint of decoded entity code.
///
/// It covers the command sequence, the operands and the jump targets, but
/// not the window layout, the text speed and the dialog ids, which differ
/// between languages.
pub fn fingerprint(entity: &EntityOps) -> u64 {
    let mut state = 0xCBF2_9CE4_8422_2325;
    for op in &entity.ops {
        match op {
            Op::Mark(label) => {
                hash(&mut state, b"@");
                hash(&mut state, &label.to_le_bytes());
            }
            Op::Instruction(instruction) => hash_instruction(&mut state, instruction, false),
            Op::Jump { short, label, .. } => {
                hash_instruction(&mut state, short, true);
                hash(&mut state, &label.to_le_bytes());
            }
        }
    }
    for label in &entity.slots {
        hash(
            &mut state,
            &label.map_or(u64::MAX, |label| label as u64).to_le_bytes(),
        );
    }
    state
}

/// Returns whether an instruction is an instance of the anchor.
///
/// An anchor `opcode.MNEMONIC(...)` names the native mnemonic and raw operand
/// fields of the opcode table, for instructions without a command, such as
/// conditional jumps and assignments.
fn matches(instruction: &Instruction, anchor: &Anchor) -> bool {
    if let Some(mnemonic) = anchor.command.strip_prefix(RAW_ANCHOR) {
        return mnemonic == instruction.mnemonic
            && anchor
                .arguments
                .iter()
                .all(|(name, value)| instruction.value(name) == Some(*value));
    }
    SPECS
        .iter()
        .filter(|spec| spec.name == anchor.command && spec.mnemonic == instruction.mnemonic)
        .filter(|spec| {
            spec.select
                .iter()
                .all(|(field, value)| instruction.value(field) == Some(*value))
        })
        .any(|spec| {
            anchor.arguments.iter().all(|(name, value)| {
                let Some(arg) = spec.args.iter().find(|arg| arg.name == name) else {
                    return false;
                };
                // A variable operand holds an address, not the anchored value.
                let literal = arg.bank.is_none_or(|(field, nibble)| {
                    let selector = instruction.value(field).unwrap_or(0);
                    match nibble {
                        Nibble::High => selector >> 4 == 0,
                        Nibble::Low => selector & 0x0F == 0,
                    }
                });
                literal && instruction.value(arg.field) == Some(*value)
            })
        })
}

/// Prefix of anchors that name a native mnemonic.
const RAW_ANCHOR: &str = "opcode.";

/// Returns the operation index range of an entry slot.
///
/// The range runs from the slot start to the next start of another slot of
/// the entity, or to the end of the code.
fn entry_range(entity: &EntityOps, slot: usize) -> Result<(usize, usize)> {
    let label = entity
        .slots
        .get(slot)
        .copied()
        .flatten()
        .with_context(|| format!("entry slot {slot} has no code"))?;
    let position = |label: usize| {
        entity
            .ops
            .iter()
            .position(|op| matches!(op, Op::Mark(mark) if *mark == label))
    };
    let start = position(label).with_context(|| format!("entry slot {slot} has no start"))?;
    let end = entity
        .slots
        .iter()
        .flatten()
        .filter_map(|label| position(*label))
        .filter(|index| *index > start)
        .min()
        .unwrap_or(entity.ops.len());
    Ok((start, end))
}

/// Returns the operation index of the instruction in the slot range that the anchor selects.
///
/// Without `nth` the anchor must match exactly one instruction; with `nth=N`
/// it selects the Nth match in code order, counted from 1.
fn find(entity: &EntityOps, slot: usize, anchor: &Anchor) -> Result<usize> {
    let (start, end) = entry_range(entity, slot)?;
    let found: Vec<usize> = (start..end)
        .filter(|index| match entity.ops.get(*index) {
            Some(Op::Instruction(instruction)) => matches(instruction, anchor),
            Some(Op::Jump { short, long, .. }) => {
                anchor.command.starts_with(RAW_ANCHOR)
                    && (matches(short, anchor)
                        || long.as_ref().is_some_and(|long| matches(long, anchor)))
            }
            _ => false,
        })
        .collect();
    if let Some(nth) = anchor.nth {
        return usize::from(nth)
            .checked_sub(1)
            .and_then(|position| found.get(position).copied())
            .with_context(|| {
                format!(
                    "anchor `{}` selects match {nth} of {}",
                    anchor.command,
                    found.len()
                )
            });
    }
    match found.as_slice() {
        [index] => Ok(*index),
        [] => bail!("anchor `{}` matches no instruction", anchor.command),
        _ => bail!(
            "anchor `{}` matches {} instructions; name more arguments",
            anchor.command,
            found.len()
        ),
    }
}

/// Lowers new code and renumbers its labels after the labels of the entity.
fn lower(
    patch: &Patch,
    names: &LowerNames,
    entity: &mut EntityOps,
    body: &[Node<Statement, Condition>],
) -> Result<Vec<Op>> {
    let mut lowering = Lowering::new(names, &[]);
    let mut ops = lowering.splice(body);
    if !lowering.diagnostics.is_empty() {
        let rendered: Vec<String> = lowering
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(&patch.source))
            .collect();
        bail!("{}", rendered.join("\n"));
    }
    let base = entity.next_label;
    let mut highest = 0;
    for op in &mut ops {
        if let Op::Mark(label) | Op::Jump { label, .. } = op {
            highest = highest.max(*label);
            *label += base;
        }
    }
    entity.next_label = base + highest + 1;
    Ok(ops)
}

/// Returns the code range of an entity in the script arena.
///
/// The code runs from the lowest entry offset of the entity to the next
/// higher entry offset of any entity, or to the arena end.
fn entity_block(field: &FLD, index: usize) -> Result<(usize, usize)> {
    let start_of = |entity: &Entity| {
        entity
            .script_entry_offsets
            .iter()
            .flatten()
            .map(|offset| usize::from(*offset))
            .min()
    };
    let entity = field.entities.get(index).context("entity index")?;
    let start = start_of(entity).context("the entity has no code")?;
    let end = field
        .entities
        .iter()
        .filter_map(start_of)
        .filter(|other| *other > start)
        .min()
        .unwrap_or(field.script_arena.len());
    Ok((start, end))
}

/// Decodes the code of the entity at `index` into operations with labels.
pub fn decode_entity(field: &FLD, index: usize) -> Result<EntityOps> {
    let (start, end) = entity_block(field, index)?;
    let bytes = field.script_arena.get(start..end).context("entity code")?;
    let entity = field.entities.get(index).context("entity index")?;
    let mut slots = [None; SLOT_COUNT];
    for (cell, offset) in slots.iter_mut().zip(&entity.script_entry_offsets) {
        *cell = offset.map(|offset| usize::from(offset) - start);
    }
    code::decode(bytes, &slots)
}

/// Marks the start of a character name in a new dialog, such as `{Character_4}`.
const CHARACTER_NAME: &str = "{Character_";

/// Marks the start of the name of a party member in a new dialog, such as
/// `{PartyCharacter_0}` for the party leader.
const PARTY_CHARACTER_NAME: &str = "{PartyCharacter_";

/// Returns the field text of a new dialog; a line break becomes the end of a
/// line, a tab the wide tab of choice rows, `{Character_N}` the current
/// name of character `N`, 0 to 255, and `{PartyCharacter_N}` the name of the
/// character in party slot `N`, 0 to 2.
pub fn dialog_text(text: &str) -> Text<FieldText> {
    let mut dialog = Text::<FieldText>::from_str_lossy("");
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            dialog.text.push(Character::EndOfLine);
        }
        for (part_index, part) in line.split('\t').enumerate() {
            if part_index > 0 {
                dialog.text.push(Character::TabWide);
            }
            let mut rest = part;
            // The earliest name code of either kind comes next.
            while let Some((start, marker)) = [CHARACTER_NAME, PARTY_CHARACTER_NAME]
                .into_iter()
                .filter_map(|marker| Some((rest.find(marker)?, marker)))
                .min_by_key(|(start, _)| *start)
            {
                let (before, code) = rest.split_at(start);
                dialog
                    .text
                    .extend(Text::<FieldText>::from_str_lossy(before).text);
                let name = code.get(marker.len()..).and_then(|digits| {
                    let end = digits.find('}')?;
                    let number = digits.get(..end)?.parse::<u8>().ok()?;
                    let character = match marker {
                        CHARACTER_NAME => Character::NameCharacter(number),
                        _ if number < 3 => Character::PartyCharacterName(number),
                        _ => return None,
                    };
                    Some((character, digits.get(end + 1..)?))
                });
                match name {
                    Some((character, after)) => {
                        dialog.text.push(character);
                        rest = after;
                    }
                    // Text that only looks like a name code stays as it is.
                    None => {
                        let (marker, after) = code.split_at(marker.len());
                        dialog
                            .text
                            .extend(Text::<FieldText>::from_str_lossy(marker).text);
                        rest = after;
                    }
                }
            }
            dialog
                .text
                .extend(Text::<FieldText>::from_str_lossy(rest).text);
        }
    }
    dialog
}

/// Returns the patch name of an entity: its field name, or `entityN` with its
/// index `N` for an entity without a name.
fn entity_name(index: usize, name: &str) -> String {
    match name.is_empty() {
        true => format!("entity{index}"),
        false => name.to_string(),
    }
}

/// Returns the index of the entity that a patch names.
///
/// The name is the field name of the entity, or `entityN` with its index
/// `N`; `entityN` also selects a named entity, such as one of several
/// entities with the same name. Fails when no entity or several entities have
/// the name.
pub fn entity_index(field: &FLD, name: &str) -> Result<usize> {
    let indices: Vec<usize> = field
        .entities
        .iter()
        .enumerate()
        .filter(|(index, entity)| {
            entity_name(*index, &entity.name) == name || name == format!("entity{index}")
        })
        .map(|(index, _)| index)
        .collect();
    match indices.as_slice() {
        [index] => Ok(*index),
        _ => bail!("the field has {} entities of this name", indices.len()),
    }
}

/// Returns the code of a new entity: a return for the init and one for the
/// empty main in slot 0, a return for each other entry that the patch
/// names, and a shared return for the other slots, so that every slot holds
/// code as in the entities of the original fields.
fn new_entity(entity_patch: &EntityPatch) -> Result<EntityOps> {
    let mut slots = [None; SLOT_COUNT];
    slots[0] = Some(0);
    let mut code = vec![RET, RET];
    for entry in &entity_patch.entries {
        let Some(cell) = slots.get_mut(entry.slot) else {
            bail!("entry slot {} is out of range", entry.slot);
        };
        if cell.is_none() {
            *cell = Some(code.len());
            code.push(RET);
        }
    }
    let shared = code.len();
    code.push(RET);
    for cell in slots.iter_mut().filter(|cell| cell.is_none()) {
        *cell = Some(shared);
    }
    code::decode(&code, &slots)
}

/// Opcode of the return instruction.
const RET: u8 = 0x00;

/// Applies a patch to the script section of a field.
///
/// `source` loads the fields that `.model` names. New models, songs,
/// dialogs and entities are appended after those of the field, in file
/// order; `.exit` changes the targets of field exits. Fails without a change to `field` when an entity is missing or
/// ambiguous, when its code matches no accepted fingerprint, when an anchor
/// does not match exactly one instruction, when the new code does not
/// compile, or when a copied model is missing.
pub fn apply(
    patch: &Patch,
    field: &mut FLD,
    source: &dyn Fn(&str) -> Result<FLD>,
) -> Result<Applied> {
    let mut models = Vec::with_capacity(patch.models.len());
    let mut model_names = HashMap::new();
    for import in &patch.models {
        let other = source(&import.field)
            .with_context(|| format!("field {}: model {}", patch.field, import.name))?;
        let model = other.models.get(import.model).with_context(|| {
            format!(
                "field {}: field {} has no model {}",
                patch.field, import.field, import.model
            )
        })?;
        model_names.insert(import.name.clone(), field.models.len() + models.len());
        let mut model = model.clone();
        if let Some(scale) = import.scale {
            model.scale = scale;
        }
        if let Some(index) = import.lighting {
            let donor = field.models.get(index).with_context(|| {
                format!(
                    "field {}: model {} references missing lighting model {index}",
                    patch.field, import.name
                )
            })?;
            model.ambient_color = donor.ambient_color;
            model.lights.clone_from(&donor.lights);
        }
        models.push(model);
    }
    let music_names: HashMap<String, usize> = patch
        .songs
        .iter()
        .enumerate()
        .map(|(index, (name, _))| (name.clone(), field.akao_entries.len() + index))
        .collect();
    let new_names: Vec<&str> = patch
        .entities
        .iter()
        .filter(|entity_patch| entity_patch.new)
        .map(|entity_patch| entity_patch.name.as_str())
        .collect();
    let mut entity_names: HashMap<String, usize> = field
        .entities
        .iter()
        .enumerate()
        .map(|(index, entity)| (entity_name(index, &entity.name), index))
        .collect();
    for (offset, name) in new_names.iter().enumerate() {
        if entity_names
            .insert(name.to_string(), field.entities.len() + offset)
            .is_some()
        {
            bail!("field {}: an entity is named {name} already", patch.field);
        }
    }
    for target in &patch.exits {
        if target.exit >= field.exits.len() {
            bail!("field {} has no exit {}", patch.field, target.exit);
        }
    }
    let entity_count = field.entities.len() + new_names.len();
    let entries = vec![HashMap::new(); entity_count];
    let catalog = SavedNames::default();
    let mut arena = field.script_arena.clone();
    let mut offsets: Vec<[Option<u16>; SLOT_COUNT]> = field
        .entities
        .iter()
        .map(|entity| entity.script_entry_offsets)
        .chain(new_names.iter().map(|_| [None; SLOT_COUNT]))
        .collect();
    let mut applied = Applied::default();
    // New dialogs take the next ids; the texts of the field stay in place.
    let mut texts = HashMap::new();
    for (index, (name, _)) in patch.dialogs.iter().enumerate() {
        let id = field.dialogs.len() + index;
        if id > usize::from(u8::MAX) {
            bail!("field {}: no dialog id is left for {name}", patch.field);
        }
        texts.insert(name.clone(), id);
    }

    for entity_patch in &patch.entities {
        let name = &entity_patch.name;
        let context = || format!("field {} entity {name}", patch.field);
        let (index, mut entity) = if entity_patch.new {
            let index = entity_names.get(name).copied().with_context(context)?;
            (index, new_entity(entity_patch).with_context(context)?)
        } else {
            let index = entity_index(field, name).with_context(context)?;
            let entity = decode_entity(field, index).with_context(context)?;
            let found = fingerprint(&entity);
            let accepted = patch
                .accept
                .iter()
                .any(|(entity_name, value)| entity_name == name && *value == found);
            if !accepted {
                bail!(
                    "{}: the code is an unknown version (fingerprint {found:016x})",
                    context()
                );
            }
            (index, entity)
        };

        let names = LowerNames {
            entities: &entity_names,
            models: &model_names,
            texts: &texts,
            music: &music_names,
            entries: &entries,
            memory: &patch.memory,
            catalog: &catalog,
            entity: index,
        };
        // Reports resolve after every edit of the entity, so their anchors
        // count the patched code.
        let mut reports = Vec::new();
        let menus_before = applied.menus.len();
        for entry in &entity_patch.entries {
            let context = || format!("{} entry slot {}", context(), entry.slot);
            for operation in &entry.operations {
                match operation {
                    Operation::Replace { anchor, body } => {
                        let at = find(&entity, entry.slot, anchor).with_context(context)?;
                        let ops = lower(patch, &names, &mut entity, body).with_context(context)?;
                        entity.ops.splice(at..=at, ops);
                    }
                    Operation::Before { anchor, body } => {
                        let at = find(&entity, entry.slot, anchor).with_context(context)?;
                        let ops = lower(patch, &names, &mut entity, body).with_context(context)?;
                        entity.ops.splice(at..at, ops);
                    }
                    Operation::After { anchor, body } => {
                        let at = find(&entity, entry.slot, anchor).with_context(context)?;
                        let ops = lower(patch, &names, &mut entity, body).with_context(context)?;
                        entity.ops.splice(at + 1..at + 1, ops);
                    }
                    Operation::Start { body } => {
                        let (mark, end) = entry_range(&entity, entry.slot).with_context(context)?;
                        // The init code of slot 0 runs to its first return; the
                        // main code starts after it. Code before that return
                        // would end the init code early and skip its model
                        // binding, which shifts the models of later entities.
                        let start = if entry.main {
                            entity.ops[mark..end]
                                .iter()
                                .position(|op| {
                                    matches!(op, Op::Instruction(instruction) if instruction.mnemonic == "RET")
                                })
                                .map(|index| mark + index)
                                .with_context(|| format!("{}: the init code has no return", context()))?
                        } else {
                            mark
                        };
                        let ops = lower(patch, &names, &mut entity, body).with_context(context)?;
                        let count = ops.len();
                        // After the slot mark or the init return, so a jump to
                        // the entry start runs the new code too.
                        entity.ops.splice(start + 1..start + 1, ops);
                        if entry.own {
                            // The other slots of the shared mark start after the new code.
                            let shared = entity.slots.get(entry.slot).copied().flatten();
                            let label = entity.next_label;
                            entity.next_label += 1;
                            entity.ops.insert(start + 1 + count, Op::Mark(label));
                            for (slot, cell) in entity.slots.iter_mut().enumerate() {
                                if slot != entry.slot && *cell == shared {
                                    *cell = Some(label);
                                }
                            }
                        }
                    }
                    Operation::Menu { .. } | Operation::Reward { .. } | Operation::Hint { .. } => {
                        reports.push((entry.slot, operation));
                    }
                }
            }
        }
        for (slot, operation) in reports {
            let context = || format!("{} entry slot {slot}", context());
            match operation {
                Operation::Replace { .. }
                | Operation::Before { .. }
                | Operation::After { .. }
                | Operation::Start { .. } => {}
                Operation::Menu { anchor, template } => {
                    let at = find(&entity, slot, anchor).with_context(context)?;
                    let dialog = match entity.ops.get(at) {
                        Some(Op::Instruction(instruction))
                            if instruction.mnemonic == "MESSAGE"
                                || instruction.mnemonic == "ASK" =>
                        {
                            instruction.value(TEXT_FIELD)
                        }
                        _ => None,
                    }
                    .with_context(|| format!("{}: a menu names a message or choice", context()))?;
                    applied.menus.push(MenuSite {
                        dialog,
                        template: template.clone(),
                    });
                }
                Operation::Reward { anchor, .. } | Operation::Hint { anchor } => {
                    let at = find(&entity, slot, anchor).with_context(context)?;
                    let dialog = match entity.ops.get(at) {
                        Some(Op::Instruction(instruction)) if instruction.mnemonic == "MESSAGE" => {
                            instruction.value(TEXT_FIELD)
                        }
                        _ => None,
                    }
                    .with_context(|| format!("{}: a reward or hint names a message", context()))?;
                    let template = match operation {
                        Operation::Reward { template, .. } => template.clone(),
                        _ => None,
                    };
                    let site = RewardSite {
                        entity: name.clone(),
                        dialog,
                        template,
                    };
                    if matches!(operation, Operation::Hint { .. }) {
                        applied.hints.push(site);
                    } else {
                        applied.rewards.push(site);
                    }
                }
            }
        }
        // The caller writes a text per report into its dialog, so two
        // reports of the entity must not name the same dialog.
        let mut named: Vec<u16> = applied
            .rewards
            .iter()
            .chain(&applied.hints)
            .filter(|site| site.entity == *name)
            .map(|site| site.dialog)
            .chain(applied.menus[menus_before..].iter().map(|menu| menu.dialog))
            .collect();
        named.sort_unstable();
        if let Some(pair) = named.windows(2).find(|pair| pair[0] == pair[1]) {
            bail!("{}: two reports name dialog {}", context(), pair[0]);
        }

        let (bytes, relative) = code::encode(&entity).with_context(context)?;
        let base = arena.len();
        let cells = offsets.get_mut(index).with_context(context)?;
        for (cell, offset) in cells.iter_mut().zip(relative) {
            *cell = match offset {
                Some(offset) => Some(
                    u16::try_from(base + offset)
                        .ok()
                        .with_context(|| format!("{}: the script arena is full", context()))?,
                ),
                None => None,
            };
        }
        arena.extend_from_slice(&bytes);
    }

    field.script_arena = arena;
    field
        .dialogs
        .extend(patch.dialogs.iter().map(|(_, text)| dialog_text(text)));
    field.models.extend(models);
    for target in &patch.exits {
        if let Some(exit) = field.exits.get_mut(target.exit) {
            exit.destination_field_id = target.field;
            exit.destination_x = target.x;
            exit.destination_y = target.y;
            exit.destination_walkmesh = target.triangle;
            exit.destination_orientation = target.facing;
        }
    }
    // The header stores the song one-based in its low byte; the field
    // scripts and the music player read only the song.
    field
        .akao_entries
        .extend(patch.songs.iter().map(|(_, song)| {
            AkaoEntry::Akao(Akao {
                id: u16::from(*song) + 1,
                length: 0,
                reverb_type: 0,
                created_year: 0,
                created_month: 0,
                created_day: 0,
                created_hour: 0,
                created_minute: 0,
                created_second: 0,
            })
        }));
    field.entities.extend(new_names.iter().map(|name| Entity {
        name: name.to_string(),
        script_entry_offsets: [None; SLOT_COUNT],
    }));
    for (entity, cells) in field.entities.iter_mut().zip(offsets) {
        entity.script_entry_offsets = cells;
    }
    Ok(applied)
}
