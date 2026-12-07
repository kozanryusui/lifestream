//! Raises the code of field entities to entry blocks.
//!
//! For each entity the decompiler splits the code into blocks at the slot
//! addresses, splits slot 0 into init and main after its first `return`, and
//! chooses the entries: it starts with every block and every slot named, then
//! leaves out empty entries and extra names as long as
//! [`super::layout::layout`] still recreates the stock slot table. The body
//! of each entry nests its lines with the layouts of [`super::lower`].

use super::convert::{self, Line, RaiseNames};
use super::layout::{self, Placed, SlotZero};
use super::memory::Usage;
use super::opcodes::{self, Instruction};
use super::statement::{self, Condition, Statement};
use crate::print::{noted, Writer};
use crate::structure::{self, Dialect, Node, Printer};

use anyhow::{anyhow, bail, Context, Result};
use std::collections::{BTreeSet, HashMap};

/// Holds the keywords of field scripts that the shared control flow uses.
pub const DIALECT: Dialect = Dialect { end: "return" };

/// Lists the names of slots 0 to 6.
const TRIGGER_NAMES: [&str; 7] = ["main", "talk", "contact", "cross", "near", "enter", "leave"];

/// Returns the default name of a slot.
pub fn slot_name(slot: usize) -> String {
    match slot {
        1 | 2 => TRIGGER_NAMES
            .get(slot)
            .map_or(String::new(), |name| name.to_string()),
        _ => format!("slot{slot}"),
    }
}

/// Describes an instruction of the code with its offset.
pub struct Decoded {
    /// Offset from the start of the code.
    pub pc: usize,
    /// Instruction decoded at [`Self::pc`].
    pub instruction: Instruction,
}

/// Returns the instructions of the whole code.
pub fn decode_all(code: &[u8]) -> Result<Vec<Decoded>> {
    let mut out = Vec::new();
    let mut pc = 0;
    while pc < code.len() {
        let instruction = opcodes::decode(code, pc)?;
        let length = instruction.length;
        out.push(Decoded { pc, instruction });
        pc += length;
    }
    Ok(out)
}

/// Returns the code offsets that the jumps of instructions target.
fn jump_targets(code: &[Decoded]) -> BTreeSet<usize> {
    let mut targets = BTreeSet::new();
    for decoded in code {
        let instruction = &decoded.instruction;
        let Some((field, width)) = instruction.fields().last().copied() else {
            continue;
        };
        let value = usize::from(instruction.values.last().copied().unwrap_or(0));
        match instruction.mnemonic {
            "JMPB" | "JMPBL" => {
                if let Some(target) = decoded.pc.checked_sub(value) {
                    targets.insert(target);
                }
            }
            "JMPF" | "JMPFL" | "IFUB" | "IFUBL" | "IFSW" | "IFSWL" | "IFUW" | "IFUWL" | "IFKEY"
            | "IFKEYON" | "IFKEYOFF" | "IFPRTYQ" | "IFMEMBQ" => {
                let _ = field;
                targets.insert(decoded.pc + instruction.length - usize::from(width) + value);
            }
            _ => {}
        }
    }
    targets
}

/// Returns the slots that a trigger or a request can start, per entity.
///
/// `ranges` holds the instruction index range of each entity.
pub fn startable(code: &[Decoded], ranges: &[std::ops::Range<usize>]) -> Vec<BTreeSet<usize>> {
    let mut slots = vec![BTreeSet::new(); ranges.len()];
    let mut party = BTreeSet::new();
    let mut characters = BTreeSet::new();
    for (entity, range) in ranges.iter().enumerate() {
        let mut model = false;
        let mut line = false;
        for decoded in code.get(range.clone()).unwrap_or(&[]) {
            let instruction = &decoded.instruction;
            let priority = instruction.value("priority").unwrap_or(0);
            match instruction.mnemonic {
                "REQ" | "REQSW" | "REQEW" => {
                    let target = usize::from(instruction.value("entity").unwrap_or(0));
                    if let Some(target) = slots.get_mut(target) {
                        target.insert(usize::from(priority & 0x1f));
                    }
                }
                "PREQ" | "PRQSW" | "PRQEW" => {
                    party.insert(usize::from(priority & 0x1f));
                }
                "RETTO" => {
                    if let Some(own) = slots.get_mut(entity) {
                        own.insert(usize::from(priority & 0x1f));
                    }
                }
                "CHAR" => model = true,
                "LINE" | "SLINE" => line = true,
                "PC" => {
                    characters.insert(entity);
                }
                _ => {}
            }
        }
        if let Some(own) = slots.get_mut(entity) {
            if model || line {
                own.extend([1, 2]);
            }
            if line {
                own.extend([3, 4, 5, 6]);
            }
        }
    }
    for entity in characters {
        if let Some(own) = slots.get_mut(entity) {
            own.extend(party.iter().copied());
        }
    }
    slots
}

/// Describes an entry of an entity: its names and its line range.
pub struct Entry {
    /// Entry names; the first names the block.
    pub names: Vec<String>,
    /// Instruction index range of the entry.
    pub range: std::ops::Range<usize>,
}

/// Describes the entries of an entity.
pub struct Entities {
    /// Entries of each entity, in emission order; `None` for an entity without code of its own.
    pub entries: Vec<Option<Vec<Entry>>>,
    /// Entry name of each slot, per entity, for requests.
    pub slot_names: Vec<Vec<String>>,
    /// Entities whose slots point outside their code; the compiler points those slots to the last code.
    pub notes: Vec<String>,
}

/// Returns the entries of every entity of a field.
pub fn entries(code: &[Decoded], code_length: usize, tables: &[[u16; 32]]) -> Result<Entities> {
    let index_of: HashMap<usize, usize> = code
        .iter()
        .enumerate()
        .map(|(index, decoded)| (decoded.pc, index))
        .chain(std::iter::once((code_length, code.len())))
        .collect();
    let starts: Vec<usize> = tables.iter().map(|table| usize::from(table[0])).collect();
    let mut sorted = starts.clone();
    sorted.sort_unstable();
    sorted.dedup();
    let ranges: Vec<std::ops::Range<usize>> = starts
        .iter()
        .enumerate()
        .map(|(entity, start)| {
            // An entity that starts where the next entity starts has no code.
            if starts.get(entity + 1) == Some(start) {
                return 0..0;
            }
            let end = sorted
                .iter()
                .find(|other| *other > start)
                .copied()
                .unwrap_or(code_length);
            let lo = index_of.get(start).copied().unwrap_or(code.len());
            let hi = index_of.get(&end).copied().unwrap_or(code.len());
            lo..hi
        })
        .collect();
    let startable = startable(code, &ranges);
    let mut all = Vec::with_capacity(tables.len());
    let mut slot_names = Vec::with_capacity(tables.len());
    let mut notes = Vec::new();
    for (entity, table) in tables.iter().enumerate() {
        let range = ranges.get(entity).cloned().unwrap_or(0..0);
        if range.is_empty() {
            all.push(None);
            slot_names.push((0..32).map(slot_name).collect());
            continue;
        }
        let empty = BTreeSet::new();
        let can_start = startable.get(entity).unwrap_or(&empty);
        let targets = jump_targets(code.get(range.clone()).unwrap_or(&[]));
        let (entries, names, note) = entity_entries(
            code,
            &index_of,
            &range,
            table,
            code_length,
            can_start,
            &targets,
        )
        .with_context(|| format!("entity {entity}"))?;
        if let Some(note) = note {
            notes.push(format!("entity {entity}: {note}"));
        }
        all.push(Some(entries));
        slot_names.push(names);
    }
    Ok(Entities {
        entries: all,
        slot_names,
        notes,
    })
}

/// Returns the entries of an entity, the entry name of each slot, and a note on a normalized table.
fn entity_entries(
    code: &[Decoded],
    index_of: &HashMap<usize, usize>,
    range: &std::ops::Range<usize>,
    table: &[u16; 32],
    code_length: usize,
    startable: &BTreeSet<usize>,
    targets: &BTreeSet<usize>,
) -> Result<(Vec<Entry>, Vec<String>, Option<String>)> {
    let base = code
        .get(range.start)
        .map_or(code_length, |decoded| decoded.pc);
    let end_pc = code
        .get(range.end)
        .map_or(code_length, |decoded| decoded.pc);
    // Slots that point to the end of the code have no code; the compiler
    // points them to the last code of the entity.
    let mut note = None;
    let mut offsets = [0usize; 32];
    let mut outside = BTreeSet::new();
    for (slot, address) in table.iter().enumerate() {
        let address = usize::from(*address);
        if address == code_length && end_pc != code_length {
            bail!("slot {slot} points to the end of the code, not to the entity");
        }
        if address < base || address > end_pc {
            bail!("slot {slot} points outside the entity");
        }
        if address == end_pc {
            outside.insert(slot);
        }
        if let Some(cell) = offsets.get_mut(slot) {
            *cell = address - base;
        }
    }
    // Blocks: the distinct slot offsets, and the start of main.
    let local = |pc: usize| -> Option<usize> { index_of.get(&(base + pc)).copied() };
    let slot0_end = (1..32)
        .filter(|slot| !outside.contains(slot))
        .filter_map(|slot| offsets.get(slot).copied())
        .filter(|offset| *offset > 0)
        .min()
        .unwrap_or(end_pc - base);
    let first_return = (range.start..range.end)
        .take_while(|index| {
            code.get(*index)
                .is_some_and(|decoded| decoded.pc < base + slot0_end)
        })
        .find(|index| {
            code.get(*index)
                .is_some_and(|decoded| decoded.instruction.mnemonic == "RET")
        });
    let init_end = first_return.map(|index| index + 1);
    let main_start =
        init_end.map(|index| code.get(index).map_or(end_pc, |decoded| decoded.pc) - base);
    let mut block_starts: BTreeSet<usize> = (0..32)
        .filter(|slot| !outside.contains(slot))
        .filter_map(|slot| offsets.get(slot).copied())
        .collect();
    if let Some(main) = main_start {
        block_starts.insert(main);
    }
    let block_starts: Vec<usize> = block_starts.into_iter().collect();
    let block_end = |start: usize| -> usize {
        block_starts
            .iter()
            .find(|other| **other > start)
            .copied()
            .unwrap_or(end_pc - base)
    };
    let is_return = |start: usize| -> bool {
        block_end(start) == start + 1
            && local(start)
                .and_then(|index| code.get(index))
                .is_some_and(|decoded| decoded.instruction.mnemonic == "RET")
    };
    let init_size = main_start.unwrap_or(slot0_end);
    let main_size = main_start.map(|main| block_end(main) - main);
    let main_slots: Vec<usize> = (1..32)
        .filter(|slot| !outside.contains(slot) && Some(offsets[*slot]) == main_start)
        .collect();
    // Every other block is an entry with all its slots.
    let mut candidates: Vec<(Placed, usize, bool)> = Vec::new();
    for start in &block_starts {
        if *start == 0 || Some(*start) == main_start {
            continue;
        }
        let slots: Vec<usize> = (1..32)
            .filter(|slot| !outside.contains(slot) && offsets[*slot] == *start)
            .collect();
        candidates.push((
            Placed {
                slots,
                size: block_end(*start) - start,
            },
            *start,
            is_return(*start),
        ));
    }
    let zero = |main_slots: &[usize]| SlotZero {
        init: init_size,
        main: main_size,
        main_slots: main_slots.to_vec(),
    };
    let can_start = |slot: usize| startable.contains(&slot);
    let matches = |main_slots: &[usize], entries: &[(Placed, usize, bool)]| -> bool {
        let placed: Vec<Placed> = entries
            .iter()
            .map(|(placed, _, _)| placed.clone())
            .collect();
        let (computed, _, size) = layout::layout(&zero(main_slots), &placed, &can_start);
        size == end_pc - base
            && (0..32).all(|slot| match outside.contains(&slot) {
                // A slot outside the code becomes a pointer to the last code.
                true => true,
                false => computed[slot] == offsets[slot],
            })
    };
    let mut entries = candidates;
    let mut main_names = main_slots.clone();
    if !matches(&main_names, &entries) {
        bail!("the slot table does not follow the entry layout");
    }
    // Leave out empty entries, then extra names, as long as the table stays the same.
    let mut position = 0;
    while position < entries.len() {
        // A block that a jump targets keeps its entry, which holds the label.
        let targeted = entries
            .get(position)
            .is_some_and(|(_, start, _)| targets.contains(&(base + start)));
        if !targeted && entries.get(position).is_some_and(|(_, _, ret)| *ret) {
            let mut trial: Vec<(Placed, usize, bool)> = entries.clone();
            trial.remove(position);
            if matches(&main_names, &trial) {
                entries = trial;
                continue;
            }
        }
        position += 1;
    }
    for position in 0..entries.len() {
        let slots = entries
            .get(position)
            .map(|(placed, _, _)| placed.slots.clone())
            .unwrap_or_default();
        let lowest = slots.iter().min().copied().unwrap_or(0);
        for slot in slots.iter().rev() {
            if *slot == lowest {
                continue;
            }
            let mut trial = entries.clone();
            if let Some((placed, _, _)) = trial.get_mut(position) {
                placed.slots.retain(|other| other != slot);
            }
            if matches(&main_names, &trial) {
                entries = trial;
            }
        }
    }
    for slot in main_slots.iter().rev() {
        let trial: Vec<usize> = main_names
            .iter()
            .copied()
            .filter(|other| other != slot)
            .collect();
        if matches(&trial, &entries) {
            main_names = trial;
        }
    }
    if !outside.is_empty() {
        note = Some(format!(
            "slots {:?} point to the end of the code; the compiler points them to the last code",
            outside
        ));
    }
    // Entry names of the slots, for requests.
    let mut names: Vec<String> = (0..32).map(slot_name).collect();
    let mut out = Vec::new();
    let init_range = range.start..init_end.unwrap_or_else(|| local(slot0_end).unwrap_or(range.end));
    out.push(Entry {
        names: vec!["init".to_string()],
        range: init_range,
    });
    if let Some(main) = main_start {
        let lo = local(main).unwrap_or(range.end);
        let hi = local(block_end(main)).unwrap_or(range.end);
        let only_return = main_size == Some(1) && is_return(main);
        if !(only_return && main_names.is_empty() && !targets.contains(&(base + main))) {
            let mut entry_names = vec!["main".to_string()];
            entry_names.extend(main_names.iter().map(|slot| slot_name(*slot)));
            out.push(Entry {
                names: entry_names,
                range: lo..hi,
            });
        }
    }
    for (placed, start, _) in &entries {
        let lo = local(*start).unwrap_or(range.end);
        let hi = local(block_end(*start)).unwrap_or(range.end);
        let mut sorted = placed.slots.clone();
        sorted.sort_unstable();
        for slot in &sorted {
            if let Some(cell) = names.get_mut(*slot) {
                *cell = slot_name(*slot);
            }
        }
        out.push(Entry {
            names: sorted.iter().map(|slot| slot_name(*slot)).collect(),
            range: lo..hi,
        });
    }
    Ok((out, names, note))
}

/// Returns whether execution can reach the end of nodes.
pub fn falls(nodes: &[Node<Statement, Condition>]) -> bool {
    let mut reachable = true;
    for node in nodes {
        match node {
            Node::Label { .. } => reachable = true,
            Node::End(_) | Node::Break(_) | Node::Fallthrough(_) => reachable = false,
            Node::Goto { unless: None, .. } => reachable = false,
            Node::Statement(Statement::LoopTo { .. }) => reachable = false,
            Node::If {
                then, otherwise, ..
            } => {
                if reachable {
                    reachable = falls(then) || otherwise.as_deref().is_none_or(falls);
                }
            }
            Node::Loop { body, .. } if reachable => {
                reachable = breaks(body);
            }
            _ => {}
        }
    }
    reachable
}

/// Returns whether nodes contain a `break` of the enclosing loop.
fn breaks(nodes: &[Node<Statement, Condition>]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Break(_) => true,
        Node::If {
            then, otherwise, ..
        } => breaks(then) || otherwise.as_deref().is_some_and(breaks),
        _ => false,
    })
}

/// Builds the nodes of an entity's lines.
pub struct Builder<'a> {
    /// Lines of the whole entity, by instruction index of the code.
    pub lines: &'a HashMap<usize, Line>,
    /// Code offset of each instruction index.
    pub pcs: &'a [usize],
    /// Instruction index by code offset.
    pub index_of: &'a HashMap<usize, usize>,
    /// Offsets that get a label.
    pub labels: BTreeSet<usize>,
    /// Offsets that a `goto` or `loop @L` targets.
    pub targets: BTreeSet<usize>,
    /// Label names by offset: `L1`, `L2`, ... in code order.
    pub names: HashMap<usize, String>,
}

impl Builder<'_> {
    /// Returns the label name of an offset.
    pub fn label_name(&self, pc: usize) -> String {
        self.names
            .get(&pc)
            .cloned()
            .unwrap_or_else(|| format!("L{pc:x}"))
    }

    /// Returns the code offset of an instruction index.
    fn pc(&self, index: usize) -> usize {
        self.pcs.get(index).copied().unwrap_or(usize::MAX)
    }

    /// Returns the instruction index of a code offset.
    fn index(&self, pc: usize) -> Result<usize> {
        self.index_of
            .get(&pc)
            .copied()
            .ok_or_else(|| anyhow!("L009: jump target {pc:#x} is inside an instruction"))
    }

    /// Returns the target index of a forward jump at `index`.
    fn forward_at(&self, index: usize) -> Option<usize> {
        match self.lines.get(&index) {
            Some(Line::Jump(target)) => self.index_of.get(target).copied(),
            _ => None,
        }
    }

    /// Builds the nodes of the instructions `lo..hi` and places a label of `hi` at the end.
    ///
    /// The line at `hi` of a loop body is the backward jump, and of a
    /// then-part with `else` the jump over the else part; no statement starts
    /// there, so a jump to it targets the end of the block.
    fn closed_block(
        &mut self,
        lo: usize,
        hi: usize,
        exit: Option<usize>,
    ) -> Result<Vec<Node<Statement, Condition>>> {
        let mut nodes = self.block(lo, hi, exit)?;
        let pc = self.pc(hi);
        if self.labels.contains(&pc) {
            nodes.push(Node::Label {
                name: self.label_name(pc),
                span: 0..0,
            });
        }
        Ok(nodes)
    }

    /// Builds the nodes of the instructions `lo..hi`; `exit` is the index after the innermost loop.
    pub fn block(
        &mut self,
        lo: usize,
        hi: usize,
        exit: Option<usize>,
    ) -> Result<Vec<Node<Statement, Condition>>> {
        let mut nodes = Vec::new();
        let mut index = lo;
        while index < hi {
            let pc = self.pc(index);
            if self.labels.contains(&pc) {
                nodes.push(Node::Label {
                    name: self.label_name(pc),
                    span: 0..0,
                });
            }
            // The farthest backward jump to this line closes a loop.
            let back = (index..hi)
                .rev()
                .find(|j| matches!(self.lines.get(j), Some(Line::Back(target)) if *target == pc));
            if let Some(back) = back {
                let loop_exit = back + 1;
                let node = match self.lines.get(&index) {
                    Some(Line::Branch { condition, target })
                        if self.index(*target)? == loop_exit =>
                    {
                        let condition = condition.clone();
                        Node::While {
                            condition,
                            body: self.closed_block(index + 1, back, Some(loop_exit))?,
                            span: 0..0,
                        }
                    }
                    _ => Node::Loop {
                        body: self.closed_block(index, back, Some(loop_exit))?,
                        span: 0..0,
                    },
                };
                nodes.push(node);
                index = loop_exit;
                continue;
            }
            index = self.line(index, hi, exit, &mut nodes)?;
        }
        Ok(nodes)
    }

    /// Builds the node of the line at `index` and returns the index after it.
    fn line(
        &mut self,
        index: usize,
        hi: usize,
        exit: Option<usize>,
        nodes: &mut Vec<Node<Statement, Condition>>,
    ) -> Result<usize> {
        let Some(line) = self.lines.get(&index).cloned() else {
            return Ok(index + 1);
        };
        match line {
            Line::Statement(statement) => nodes.push(Node::Statement(statement)),
            Line::Return => nodes.push(Node::End(0..0)),
            Line::Jump(target) => {
                let target_index = self.index(target)?;
                match Some(target_index) == exit {
                    true => nodes.push(Node::Break(0..0)),
                    false => {
                        self.targets.insert(target);
                        nodes.push(Node::Goto {
                            label: self.label_name(target),
                            unless: None,
                            span: 0..0,
                        });
                    }
                }
            }
            Line::Back(target) => {
                self.targets.insert(target);
                nodes.push(Node::Statement(Statement::LoopTo {
                    label: self.label_name(target),
                    span: 0..0,
                }));
            }
            Line::Branch { condition, target } => {
                let target_index = self.index(target)?;
                if target_index > index && target_index <= hi {
                    let otherwise_end = match target_index >= index + 2 {
                        true => self
                            .forward_at(target_index - 1)
                            .filter(|end| *end >= target_index && *end <= hi),
                        false => None,
                    };
                    let (then, otherwise, next) = match otherwise_end {
                        Some(end) => (
                            self.closed_block(index + 1, target_index - 1, exit)?,
                            Some(self.block(target_index, end, exit)?),
                            end,
                        ),
                        None => (
                            self.block(index + 1, target_index, exit)?,
                            None,
                            target_index,
                        ),
                    };
                    nodes.push(Node::If {
                        condition,
                        then,
                        otherwise,
                        span: 0..0,
                    });
                    return Ok(next);
                }
                self.targets.insert(target);
                nodes.push(Node::Goto {
                    label: self.label_name(target),
                    unless: Some(condition),
                    span: 0..0,
                });
            }
        }
        Ok(index + 1)
    }
}

/// Returns the source of an entity file.
///
/// `lines` holds the lines of all instructions, `entries` the entries of the entity.
/// `note` returns the comment text of a statement line.
pub fn render_entity(
    entries: &[Entry],
    lines: &HashMap<usize, Line>,
    pcs: &[usize],
    index_of: &HashMap<usize, usize>,
    note: &dyn Fn(&Statement) -> String,
) -> Result<String> {
    let mut builder = Builder {
        lines,
        pcs,
        index_of,
        labels: BTreeSet::new(),
        targets: BTreeSet::new(),
        names: HashMap::new(),
    };
    // The first pass finds the targets of jumps; the second places their labels.
    let mut bodies = entry_bodies(&mut builder, entries)?;
    if !builder.targets.is_empty() {
        builder.labels = std::mem::take(&mut builder.targets);
        builder.names = builder
            .labels
            .iter()
            .enumerate()
            .map(|(position, pc)| (*pc, format!("L{}", position + 1)))
            .collect();
        bodies = entry_bodies(&mut builder, entries)?;
        let placed = placed_labels(&bodies);
        if let Some(missing) = builder
            .labels
            .iter()
            .find(|label| !placed.contains(&builder.label_name(**label)))
        {
            bail!("L009: no statement starts at the jump target {missing:#x}");
        }
    }
    let mut writer = Writer::default();
    writer.line(".language field 1");
    for (entry, body) in entries.iter().zip(bodies) {
        writer.blank();
        writer.open(&format!("entry {}", entry.names.join(", ")));
        structure::print_body(
            &mut writer,
            &DIALECT,
            &body,
            &Printer {
                statement: &|line| noted(&statement::print(line), &note(line)),
                condition: &statement::print_condition,
                condition_note: &structure::no_note,
            },
        );
        writer.close();
    }
    Ok(writer.finish())
}

/// Returns the label names that nodes place.
fn placed_labels(bodies: &[Vec<Node<Statement, Condition>>]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    fn walk(nodes: &[Node<Statement, Condition>], names: &mut BTreeSet<String>) {
        for node in nodes {
            match node {
                Node::Label { name, .. } => {
                    names.insert(name.clone());
                }
                Node::If {
                    then, otherwise, ..
                } => {
                    walk(then, names);
                    if let Some(otherwise) = otherwise {
                        walk(otherwise, names);
                    }
                }
                Node::While { body, .. } | Node::Loop { body, .. } => walk(body, names),
                _ => {}
            }
        }
    }
    for body in bodies {
        walk(body, &mut names);
    }
    names
}

/// Returns the bodies of the entries: closing `return`s become the closing brace.
fn entry_bodies(
    builder: &mut Builder,
    entries: &[Entry],
) -> Result<Vec<Vec<Node<Statement, Condition>>>> {
    let mut bodies = Vec::with_capacity(entries.len());
    for entry in entries {
        let last_is_return = entry.range.end > entry.range.start
            && matches!(
                builder.lines.get(&(entry.range.end - 1)),
                Some(Line::Return)
            );
        let label_at_end = |builder: &Builder| {
            entry.range.end > entry.range.start
                && builder.labels.contains(&builder.pc(entry.range.end - 1))
        };
        if last_is_return && !label_at_end(builder) {
            let body = builder.block(entry.range.start, entry.range.end - 1, None)?;
            if falls(&body) {
                bodies.push(body);
                continue;
            }
        }
        let mut body = builder.block(entry.range.start, entry.range.end, None)?;
        if falls(&body) {
            body.push(Node::Fallthrough(0..0));
        }
        bodies.push(body);
    }
    Ok(bodies)
}

/// Returns the lines of instructions in a range, keyed by instruction index.
pub fn lines(
    code: &[Decoded],
    range: std::ops::Range<usize>,
    names: &RaiseNames,
    usage: &mut Usage,
) -> Result<HashMap<usize, Line>> {
    let mut out = HashMap::new();
    for index in range {
        let Some(decoded) = code.get(index) else {
            break;
        };
        let line = convert::raise(decoded.pc, &decoded.instruction, names, usage)
            .with_context(|| format!("instruction at {:#x}", decoded.pc))?;
        out.insert(index, line);
    }
    Ok(out)
}
