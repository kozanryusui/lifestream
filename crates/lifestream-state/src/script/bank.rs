//! Script-bank identities and width-aware access live here.
//!
//! Field VMs use [`BankId`] and [`FF7Memory`] accessors without handling the
//! physical storage behind 8-bit and 16-bit bank variants. These accessors are
//! the script operand interface of the field and battle AI VMs; engine code
//! uses the named variables of the `variables` module instead.

use crate::FF7Memory;

use anyhow::{anyhow, Result};

/// Identifies a field script memory bank and operand width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankId {
    /// Bank 0: reads return the address operand as a literal value.
    Literal,
    /// Field bank 1 with 8-bit addressing.
    Bank1U8,
    /// Field bank 1 with 16-bit addressing.
    Bank1U16,
    /// Field bank 2 with 8-bit addressing.
    Bank2U8,
    /// Field bank 2 with 16-bit addressing.
    Bank2U16,
    /// Temporary field bank with 8-bit addressing.
    TempU8,
    /// Temporary field bank with 16-bit addressing.
    TempU16,
    /// Field bank 3 with 8-bit addressing.
    Bank3U8,
    /// Field bank 3 with 16-bit addressing.
    Bank3U16,
    /// Field bank 4 with 8-bit addressing.
    Bank4U8,
    /// Field bank 4 with 16-bit addressing.
    Bank4U16,
    /// Field bank 5 with 8-bit addressing.
    Bank5U8,
    /// Field bank 5 with 16-bit addressing.
    Bank5U16,
}

impl BankId {
    /// Converts a raw opcode nibble into a typed bank identity.
    pub fn from_raw(id: u8) -> Result<Self> {
        match id {
            0x0 => Ok(Self::Literal),
            0x1 => Ok(Self::Bank1U8),
            0x2 => Ok(Self::Bank1U16),
            0x3 => Ok(Self::Bank2U8),
            0x4 => Ok(Self::Bank2U16),
            0x5 => Ok(Self::TempU8),
            0x6 => Ok(Self::TempU16),
            0x7 => Ok(Self::Bank5U16),
            0xB => Ok(Self::Bank3U8),
            0xC => Ok(Self::Bank3U16),
            0xD => Ok(Self::Bank4U8),
            0xE => Ok(Self::Bank4U16),
            0xF => Ok(Self::Bank5U8),
            _ => Err(anyhow!("invalid bank id: {id:#04x}")),
        }
    }
}

impl FF7Memory {
    /// Reads an unsigned byte from `bank` at `address`.
    pub fn read_u8(&self, bank: &BankId, address: u8) -> u8 {
        match bank {
            BankId::Literal => address,
            _ => self.bank_slice(bank)[usize::from(address)],
        }
    }

    /// Reads an unsigned little-endian 16-bit value from `bank`.
    ///
    /// Literal reads return `operand`. Other reads truncate `operand` to an
    /// 8-bit address and use a zero high byte at address `255`.
    pub fn read_u16(&self, bank: &BankId, operand: u16) -> u16 {
        if matches!(bank, BankId::Literal) {
            return operand;
        }
        let address = operand as u8;
        let low = self.bank_slice(bank)[usize::from(address)];
        let high = if address == u8::MAX {
            0
        } else {
            self.bank_slice(bank)[usize::from(address) + 1]
        };
        u16::from_le_bytes([low, high])
    }

    /// Reads a signed byte from `bank` at `address`.
    pub fn read_i8(&self, bank: &BankId, address: u8) -> i8 {
        self.read_u8(bank, address) as i8
    }

    /// Reads a signed little-endian 16-bit value from `bank`.
    pub fn read_i16(&self, bank: &BankId, operand: i16) -> i16 {
        if matches!(bank, BankId::Literal) {
            operand
        } else {
            self.read_u16(bank, operand as u16) as i16
        }
    }

    /// Writes an unsigned byte to `bank`; literal writes and bytes that the
    /// [`crate::ScriptWriteGuard`] protects are ignored.
    pub fn write_u8(&mut self, bank: &BankId, address: u8, value: u8) {
        self.write_guarded(bank, usize::from(address), &[value]);
    }

    /// Writes an unsigned little-endian 16-bit value to `bank`.
    ///
    /// Address `255` receives only the low byte. Literal writes and protected
    /// bytes are ignored.
    pub fn write_u16(&mut self, bank: &BankId, address: u8, value: u16) {
        self.write_guarded(bank, usize::from(address), &value.to_le_bytes());
    }

    /// Writes a signed little-endian 16-bit value to `bank`.
    pub fn write_i16(&mut self, bank: &BankId, address: u8, value: i16) {
        self.write_u16(bank, address, value as u16);
    }

    /// Writes bytes into a bank and truncates at its 256-byte boundary.
    /// Literal writes and protected bytes are ignored.
    pub fn write_bank_slice(&mut self, bank: &BankId, offset: u8, data: &[u8]) {
        self.write_guarded(bank, usize::from(offset), data);
    }

    /// Writes bytes from `start`, truncated at the 256-byte boundary, and
    /// skips literal writes and the bytes that the write guard protects.
    fn write_guarded(&mut self, bank: &BankId, start: usize, data: &[u8]) {
        if matches!(bank, BankId::Literal) {
            return;
        }
        let index = field_bank_index(bank);
        let target = match index {
            Some(index) => &mut self.field_banks[index],
            None => &mut self.field_temp,
        };
        for (address, value) in (start..256).zip(data) {
            if index.is_some_and(|index| self.extension.write_guard.protects(index, address)) {
                continue;
            }
            target[address] = *value;
        }
    }

    /// Reads `length` bytes of the field banks from `offset`, with the banks
    /// 1 to 5 laid out in order at 256 bytes each.
    ///
    /// Dialog inline data addresses the banks this way: offset `0x0320` is
    /// bank 4 byte `0x20`. Bytes past the end of bank 5 are not read, so the
    /// result can be shorter than `length`.
    pub fn read_field_bank_bytes(&self, offset: u16, length: u16) -> Vec<u8> {
        let start = usize::from(offset);
        self.field_banks
            .as_flattened()
            .iter()
            .skip(start)
            .take(usize::from(length))
            .copied()
            .collect()
    }

    /// Returns the 256-byte storage selected by `bank`.
    fn bank_slice(&self, bank: &BankId) -> &[u8; 256] {
        match bank {
            BankId::Literal | BankId::TempU8 | BankId::TempU16 => &self.field_temp,
            BankId::Bank1U8 | BankId::Bank1U16 => &self.field_banks[0],
            BankId::Bank2U8 | BankId::Bank2U16 => &self.field_banks[1],
            BankId::Bank3U8 | BankId::Bank3U16 => &self.field_banks[2],
            BankId::Bank4U8 | BankId::Bank4U16 => &self.field_banks[3],
            BankId::Bank5U8 | BankId::Bank5U16 => &self.field_banks[4],
        }
    }
}

/// Returns the persistent field bank index (0 for bank 1 to 4 for bank 5), or
/// `None` for the temporary and literal banks.
fn field_bank_index(bank: &BankId) -> Option<usize> {
    match bank {
        BankId::Literal | BankId::TempU8 | BankId::TempU16 => None,
        BankId::Bank1U8 | BankId::Bank1U16 => Some(0),
        BankId::Bank2U8 | BankId::Bank2U16 => Some(1),
        BankId::Bank3U8 | BankId::Bank3U16 => Some(2),
        BankId::Bank4U8 | BankId::Bank4U16 => Some(3),
        BankId::Bank5U8 | BankId::Bank5U16 => Some(4),
    }
}
