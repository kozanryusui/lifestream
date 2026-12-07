//! Shared parsed opcode storage for FF7 field script arenas.
//!
//! In FF7, all entities on a field share a single contiguous bytecode blob
//! (the "script arena"). Each entity has 32 script entry offsets that point
//! into this arena.
//!
//! [`ParsedArena`] parses the bytecode once into typed opcodes and builds a
//! byte-offset to opcode-index map. The [`FieldVM`](crate::vm::FieldVM) owns
//! the arena directly, while each internal entity slot stores only its
//! per-entity entrypoint indices.
//!
//! The compilation process:
//! 1. Collect all entity script entry offsets as parsing boundaries.
//! 2. Parse each boundary region into [`FieldOpcode`] values (once).
//! 3. Build a byte-offset to opcode-index map for jump resolution.
//! 4. Optionally validate that all jump targets land on opcode boundaries.
//! 5. For each entity, map its script entry offsets to opcode indices via
//!    [`build_entrypoints`](ParsedArena::build_entrypoints).

use crate::opcode::FieldOpcode;
use crate::script::ScriptIndex;

use anyhow::{anyhow, Result};
use binrw::{BinRead, Endian};
use lifestream_formats::fld::{Entity, ENTITY_SCRIPT_COUNT};
use log::warn;
use std::collections::HashMap;
use std::io::Cursor;

/// Shared parsed opcode storage for a field's script arena.
///
/// The [`FieldVM`](crate::vm::FieldVM) owns a single `ParsedArena` per field.
/// Entity slots reference opcodes by index into this arena.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedArena {
    /// Opcodes with absolute byte offsets in the field script arena.
    opcodes: Vec<(usize, FieldOpcode)>,
    /// Byte offset to opcode index mapping.
    offset_to_index: HashMap<usize, usize>,
    /// Total byte length of the script arena.
    bytecode_len: usize,
    /// Synthetic `RET` opcode index used for malformed script entry offsets.
    fallback_ret_pc: usize,
}

impl ParsedArena {
    /// Parses the shared bytecode arena into typed opcodes.
    ///
    /// All entity script entry offsets are collected as parsing boundaries so
    /// that the parser never runs past a script boundary into another entity's
    /// data.
    pub fn from_entities_and_bytecode(all_entities: &[Entity], bytecode: &[u8]) -> Result<Self> {
        let boundaries = Self::collect_boundaries(all_entities, bytecode.len());

        let mut opcodes = Vec::<(usize, FieldOpcode)>::new();
        for (boundary_index, start) in boundaries.iter().enumerate() {
            let end = boundaries
                .get(boundary_index + 1)
                .copied()
                .unwrap_or(bytecode.len());
            if *start >= end {
                continue;
            }

            let mut cursor = Cursor::new(&bytecode[*start..end]);
            while (cursor.position() as usize) < end.saturating_sub(*start) {
                let local_offset = cursor.position() as usize;
                let offset = start + local_offset;
                let opcode = FieldOpcode::read_options(&mut cursor, Endian::Little, ())
                    .map_err(|error| anyhow!("failed to parse opcode at byte {offset}: {error}"))?;
                opcodes.push((offset, opcode));
            }
        }

        let fallback_ret_pc = opcodes.len();
        opcodes.push((bytecode.len(), FieldOpcode::Ret {}));

        let mut offset_to_index = HashMap::<usize, usize>::new();
        for (index, (offset, _)) in opcodes.iter().enumerate() {
            if index == fallback_ret_pc {
                continue;
            }

            if offset_to_index.insert(*offset, index).is_some() {
                return Err(anyhow!("duplicate opcode offset in parsed arena: {offset}"));
            }
        }

        Ok(Self {
            opcodes,
            offset_to_index,
            bytecode_len: bytecode.len(),
            fallback_ret_pc,
        })
    }

    /// Builds per-entity script entrypoints from an entity's raw offsets.
    pub fn build_entrypoints(
        &self,
        field_name: &str,
        entity: &Entity,
    ) -> Result<[usize; ENTITY_SCRIPT_COUNT]> {
        let mut entrypoints = [0usize; ENTITY_SCRIPT_COUNT];
        for (script_index_usize, raw_offset) in entity.script_entry_offsets.iter().enumerate() {
            let script_index_raw = u8::try_from(script_index_usize).map_err(|_| {
                anyhow!(
                    "script index conversion failed: entity={} script={}",
                    entity.name,
                    script_index_usize
                )
            })?;
            let script_index = ScriptIndex::from_u8(script_index_raw);

            let Some(raw_offset) = raw_offset else {
                warn!(
                    "invalid script entry: field={} entity={} script={}; using fallback RET",
                    field_name,
                    entity.name,
                    script_index.as_u8()
                );
                entrypoints[script_index.as_index()] = self.fallback_ret_pc;
                continue;
            };
            let offset = usize::from(*raw_offset);
            let entrypoint = if offset >= self.bytecode_len {
                warn!(
                    "script entry offset out of range: field={} entity={} script={} offset={} bytecode_len={}; using fallback RET",
                    field_name,
                    entity.name,
                    script_index.as_u8(),
                    offset,
                    self.bytecode_len
                );
                self.fallback_ret_pc
            } else if let Some(resolved_pc) = self.resolve_offset(offset) {
                resolved_pc
            } else {
                warn!(
                    "script entry offset is not an opcode boundary: field={} entity={} script={} offset={}; using fallback RET",
                    field_name,
                    entity.name,
                    script_index.as_u8(),
                    offset
                );
                self.fallback_ret_pc
            };

            entrypoints[script_index.as_index()] = entrypoint;
        }
        Ok(entrypoints)
    }

    /// Validates that an entity's script entrypoints resolve and script `0` can
    /// be split into init/main sections.
    pub fn validate_entity_entrypoints(&self, field_name: &str, entity: &Entity) -> Result<()> {
        let entrypoints = self.build_entrypoints(field_name, entity)?;
        self.split_script_zero_entrypoints(&entrypoints)?;
        Ok(())
    }

    /// Returns the synthetic fallback `RET` opcode index.
    pub fn fallback_ret_pc(&self) -> usize {
        self.fallback_ret_pc
    }

    /// Returns the opcode count.
    pub fn len(&self) -> usize {
        self.opcodes.len()
    }

    /// Returns whether the arena holds no opcode.
    pub fn is_empty(&self) -> bool {
        self.opcodes.is_empty()
    }

    /// Returns total field script arena byte length.
    pub fn bytecode_len(&self) -> usize {
        self.bytecode_len
    }

    /// Returns the opcode at a program counter index.
    pub fn get(&self, pc: usize) -> Option<&(usize, FieldOpcode)> {
        self.opcodes.get(pc)
    }

    /// Returns the opcode index after `pc`.
    pub fn next_pc(&self, pc: usize) -> Option<usize> {
        let next = pc.saturating_add(1);
        if next < self.opcodes.len() {
            Some(next)
        } else {
            None
        }
    }

    /// Returns the byte offset for an opcode index.
    pub fn offset_for_pc(&self, pc: usize) -> Option<usize> {
        self.opcodes.get(pc).map(|(offset, _)| *offset)
    }

    /// Returns the encoded byte size of the opcode at `pc`.
    pub fn opcode_size(&self, pc: usize) -> Option<usize> {
        let offset = self.offset_for_pc(pc)?;
        let next_offset = self
            .next_pc(pc)
            .and_then(|next_pc| self.offset_for_pc(next_pc))
            .unwrap_or(self.bytecode_len);
        Some(next_offset.saturating_sub(offset))
    }

    /// Resolves a byte offset to an opcode index.
    pub fn resolve_offset(&self, byte_offset: usize) -> Option<usize> {
        self.offset_to_index.get(&byte_offset).cloned()
    }

    /// Resolves the jump target program counter for the opcode at `executing_pc`.
    pub(crate) fn resolve_jump_target_pc(&self, executing_pc: usize) -> Option<usize> {
        let (offset, opcode) = self.get(executing_pc)?;
        let opcode_size = self.opcode_size(executing_pc)?;
        let target_offset = opcode.jump_target(*offset, opcode_size).ok().flatten()?;

        self.resolve_offset(target_offset)
    }

    /// Splits script slot `0` into init and main entrypoints.
    pub(crate) fn split_script_zero_entrypoints(
        &self,
        entrypoints: &[usize; ENTITY_SCRIPT_COUNT],
    ) -> Result<(usize, usize)> {
        let init_script = ScriptIndex::from_u8(0);
        let init_pc = entrypoints[init_script.as_index()];
        let fallback_ret_pc = self.fallback_ret_pc();

        let mut pc = init_pc;
        loop {
            if pc == fallback_ret_pc && init_pc != fallback_ret_pc {
                return Err(anyhow!(
                    "script 0 split failed: missing RET before fallback RET (init_pc={})",
                    init_pc
                ));
            }

            let Some((_, opcode)) = self.get(pc) else {
                return Err(anyhow!(
                    "script 0 split failed: missing RET before program end at pc={}",
                    pc
                ));
            };

            if matches!(opcode, FieldOpcode::Ret {}) {
                let main_entrypoint = self.next_pc(pc).unwrap_or(pc);
                return Ok((init_pc, main_entrypoint));
            }

            let Some(next_pc) = self.next_pc(pc) else {
                return Err(anyhow!(
                    "script 0 split failed: missing RET before end (last pc={})",
                    pc
                ));
            };
            pc = next_pc;
        }
    }

    /// Validates that every jump target in the arena lands on an opcode boundary.
    pub fn validate_jump_targets(&self) -> Result<()> {
        for (index, (offset, opcode)) in self.opcodes.iter().enumerate() {
            let next_offset = self
                .opcodes
                .get(index + 1)
                .map(|(next, _)| *next)
                .unwrap_or(self.bytecode_len);
            let opcode_size = next_offset.saturating_sub(*offset);

            let jump_target = opcode.jump_target(*offset, opcode_size).map_err(|error| {
                anyhow!(
                    "invalid jump target calculation for opcode {:?} at offset {offset}: {error}",
                    opcode
                )
            })?;
            let Some(target) = jump_target else {
                continue;
            };

            if self.offset_to_index.contains_key(&target) {
                continue;
            }

            return Err(anyhow!(
                "invalid jump target for opcode {:?} at offset {offset}: target {target} is not an opcode boundary",
                opcode,
            ));
        }

        Ok(())
    }

    /// Builds sorted, deduplicated byte offsets that form parsing region edges.
    fn collect_boundaries(entities: &[Entity], bytecode_len: usize) -> Vec<usize> {
        let mut boundaries = entities
            .iter()
            .flat_map(|entity| entity.script_entry_offsets.iter().flatten().cloned())
            .map(usize::from)
            .filter(|offset| *offset <= bytecode_len)
            .collect::<Vec<usize>>();
        boundaries.sort_unstable();
        boundaries.dedup();
        boundaries
    }
}
