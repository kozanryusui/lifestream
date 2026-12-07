//! Parsed field script representation for diagnostic tools.
//!
//! [`Script`] is a simpler alternative to [`crate::script::ParsedArena`]
//! that parses a single contiguous bytecode slice without entity context.
//! The `tools` crate uses it to decode script fragments for debugging.

use crate::opcode::FieldOpcode;

use anyhow::{anyhow, Result};
use binrw::{BinRead, Endian};
use std::collections::HashMap;
use std::io::Cursor;

/// Parsed script with opcode offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// Opcodes with byte offsets in the source bytecode.
    opcodes: Vec<(usize, FieldOpcode)>,
    /// Byte offset to opcode index mapping for jump resolution.
    offset_to_index: HashMap<usize, usize>,
}

impl Script {
    /// Parses raw script bytecode into typed opcodes.
    pub fn parse(bytecode: &[u8]) -> Result<Self> {
        Self::parse_internal(bytecode, true)
    }

    /// Parses raw script bytecode without validating jump targets.
    ///
    /// This is useful for parser diagnostics when jump base semantics are still
    /// under investigation.
    pub fn parse_unvalidated(bytecode: &[u8]) -> Result<Self> {
        Self::parse_internal(bytecode, false)
    }

    fn parse_internal(bytecode: &[u8], validate_jumps: bool) -> Result<Self> {
        let mut cursor = Cursor::new(bytecode);
        let mut opcodes = Vec::<(usize, FieldOpcode)>::new();

        while (cursor.position() as usize) < bytecode.len() {
            let offset = cursor.position() as usize;
            let opcode = FieldOpcode::read_options(&mut cursor, Endian::Little, ())
                .map_err(|error| anyhow!("failed to parse opcode at byte {offset}: {error}"))?;
            opcodes.push((offset, opcode));
        }

        let offset_to_index = opcodes
            .iter()
            .enumerate()
            .map(|(index, (offset, _))| (*offset, index))
            .collect::<HashMap<usize, usize>>();

        let script = Self {
            opcodes,
            offset_to_index,
        };
        if validate_jumps {
            script.validate_jump_targets(bytecode.len())?;
        }
        Ok(script)
    }

    /// Resolves a byte offset to the corresponding opcode index.
    pub fn resolve_offset(&self, byte_offset: usize) -> Option<usize> {
        self.offset_to_index.get(&byte_offset).cloned()
    }

    /// Returns an opcode by index.
    pub fn get(&self, index: usize) -> Option<&FieldOpcode> {
        self.opcodes.get(index).map(|(_, opcode)| opcode)
    }

    /// Returns the opcode count.
    pub fn len(&self) -> usize {
        self.opcodes.len()
    }

    /// Returns whether the script has no opcodes.
    pub fn is_empty(&self) -> bool {
        self.opcodes.is_empty()
    }

    fn validate_jump_targets(&self, byte_len: usize) -> Result<()> {
        for index in 0..self.opcodes.len() {
            let (offset, opcode) = match self.opcodes.get(index) {
                Some(item) => item,
                None => continue,
            };

            let next_offset = self
                .opcodes
                .get(index + 1)
                .map(|(next, _)| *next)
                .unwrap_or(byte_len);
            let opcode_size = next_offset.saturating_sub(*offset);

            let jump_target = opcode.jump_target(*offset, opcode_size).map_err(|error| {
                anyhow!("invalid jump target calculation for opcode at offset {offset}: {error}")
            })?;
            let Some(target) = jump_target else {
                continue;
            };

            if self.offset_to_index.contains_key(&target) {
                continue;
            }

            return Err(anyhow!(
                "invalid jump target for opcode at offset {offset}: target {target} is not an opcode boundary"
            ));
        }

        Ok(())
    }
}
