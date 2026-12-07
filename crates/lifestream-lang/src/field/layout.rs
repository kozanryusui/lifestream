//! Computes the entry slot table of an entity from its entries.
//!
//! The rule of `doc/languages/FIELD.md` (entry layout):
//!
//! 1. Slot 0 holds the init code, then the main code.
//! 2. Each defined entry is placed at the lowest of its slots; its other
//!    slots point to the same code.
//! 3. Each undefined slot gets a `return`; undefined slots that follow each
//!    other share it.
//! 4. Undefined slots above the highest defined slot get no code if nothing
//!    can start them; they point to the start of the last block of the
//!    entity. The slot 0 block holds the init and the main code, so without
//!    later blocks they point to slot 0.
//!
//! The decompiler and the compiler use the same function, so that the
//! decompiler can check that its entries recreate the stock table.

/// Describes an entry for the layout: its slots and its code size in bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Slots of the entry, 1 to 31; the lowest slot places the code.
    pub slots: Vec<usize>,
    /// Code size in bytes.
    pub size: usize,
}

/// Describes the parts of slot 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotZero {
    /// Size of the init code with its `return`.
    pub init: usize,
    /// Size of the main code, or `None` when init cannot reach its `return` and there is no main code.
    pub main: Option<usize>,
    /// Slots other than 0 that start the main code.
    pub main_slots: Vec<usize>,
}

/// Describes a block of the computed layout, in emission order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// The init code.
    Init,
    /// The main code; an undefined main is a `return`.
    Main,
    /// The entry at this index of the input.
    Entry(usize),
    /// A `return` of undefined slots.
    Return,
}

/// Returns the slot table (offsets from the entity start), the blocks in emission order with their offsets, and the code size.
pub fn layout(
    zero: &SlotZero,
    entries: &[Placed],
    startable: &dyn Fn(usize) -> bool,
) -> ([usize; 32], Vec<(Block, usize)>, usize) {
    let mut table = [0usize; 32];
    let mut blocks = vec![(Block::Init, 0)];
    let mut offset = zero.init;
    let mut last = 0;
    if let Some(main) = zero.main {
        blocks.push((Block::Main, offset));
        for slot in &zero.main_slots {
            if let Some(entry) = table.get_mut(*slot) {
                *entry = offset;
            }
        }
        // Main is part of the slot 0 block, whose start stays the last code.
        offset += main;
    }
    let highest = entries
        .iter()
        .flat_map(|entry| entry.slots.iter())
        .chain(zero.main_slots.iter())
        .copied()
        .max()
        .unwrap_or(0);
    let defined = |slot: usize| {
        zero.main_slots.contains(&slot) || entries.iter().any(|entry| entry.slots.contains(&slot))
    };
    let mut shared_return: Option<usize> = None;
    let mut deferred = Vec::new();
    for slot in 1..32 {
        if let Some((index, entry)) = entries
            .iter()
            .enumerate()
            .find(|(_, entry)| entry.slots.iter().min() == Some(&slot))
        {
            for other in &entry.slots {
                if let Some(cell) = table.get_mut(*other) {
                    *cell = offset;
                }
            }
            blocks.push((Block::Entry(index), offset));
            last = offset;
            offset += entry.size;
            shared_return = None;
            continue;
        }
        if defined(slot) {
            shared_return = None;
            continue;
        }
        if slot > highest && !startable(slot) {
            deferred.push(slot);
            continue;
        }
        let at = match shared_return {
            Some(at) => at,
            None => {
                blocks.push((Block::Return, offset));
                last = offset;
                offset += 1;
                shared_return = Some(offset - 1);
                offset - 1
            }
        };
        if let Some(cell) = table.get_mut(slot) {
            *cell = at;
        }
    }
    for slot in deferred {
        if let Some(cell) = table.get_mut(slot) {
            *cell = last;
        }
    }
    (table, blocks, offset)
}
