//! Inventory, materia, and currency opcode handlers.
//!
//! Opcodes in this module manage inventory and gil state:
//!
//! - **Currency**: `GOLDU`/`GOLDD` modify gil, and `CHGLD` reads gil.
//! - **Items**: `STITM`/`DLITM` add and remove items through [`lifestream_state::FF7Memory`].
//! - **Inventory read**: `CKITM` writes current item count from [`lifestream_state::FF7Memory`].
//! - **Materia**: `SMTRA` and `FLMAT` add materia through [`lifestream_state::FF7Memory`].

use crate::handler_macros::handlers;
use crate::opcode::*;
use lifestream_formats::decode_packed_materia;
use lifestream_state::BankId;

/// Bank 4 byte that receives the `SMTRA` result.
const MATERIA_RESULT_ADDRESS: u8 = 31;

handlers!(
    self;
    /// Add gil to the player's wallet.
    GoldU {banks: BankPair, low_amount: u16, high_amount: u16}  {
        let memory = self.memory();
        let low = u32::from(memory.read_u16(banks.high(), *low_amount));
        let high = u32::from(memory.read_u16(banks.low(), *high_amount));
        memory.add_gil(low | (high << 16));
    },

    /// Remove gil from the player's wallet.
    GoldD {banks: BankPair, low_amount: u16, high_amount: u16}  {
        let memory = self.memory();
        let low = u32::from(memory.read_u16(banks.high(), *low_amount));
        let high = u32::from(memory.read_u16(banks.low(), *high_amount));
        memory.remove_gil(low | (high << 16));
    },

    /// Write the player's gil value to two script-memory words.
    ChGld {banks: BankPair, low_address: u8, high_address: u8}  {
        let gil = self.memory().gil();
        self.write_u16(banks.high(), *low_address, gil as u16);
        self.write_u16(banks.low(), *high_address, (gil >> 16) as u16);
    },

    /// Add an item stack to inventory.
    StItm {banks: BankPair, item_id: u16, amount: u8}  {
        let item_id = self.memory().read_u16(banks.high(), *item_id);
        let amount = self.memory().read_u8(banks.low(), *amount);
        self.memory().add_item(item_id, amount);
    },

    /// Remove an item stack from inventory.
    DlItm {banks: BankPair, item_id: u16, amount: u8}  {
        let item_id = self.memory().read_u16(banks.high(), *item_id);
        let amount = self.memory().read_u8(banks.low(), *amount);
        self.memory().remove_item(item_id, amount);
    },

    /// Write the inventory count for an item index to script memory.
    CkItm {banks: BankPair, item_id: u16, address: u8}  {
        let memory = self.memory();
        let item_id = memory.read_u16(banks.high(), *item_id);
        let item_count = memory.item_count(item_id);
        memory.write_u8(banks.low(), *address, item_count);
    },

    /// Fill the materia inventory with one of each materia id.
    FlMat {}  {
        self.memory().fill_all_materia();
    },

    /// Remove all items from the inventory.
    ClItm {}  {
        self.memory().clear_items();
    },

    /// Add materia to inventory with AP data encoded in three bytes.
    ///
    /// Writes the result to bank 4 byte 31: 0 when the materia was added,
    /// otherwise 1. Pickup scripts show "Received" and set their taken flag
    /// only for 0, for example field `prisila`, entity 12. They test only for
    /// 0; the original's nonzero value is not known.
    SMtra {item_banks: BankPair, ap_banks: BankPair, materia_id: u8, ap_low: u8, ap_mid: u8, ap_high: u8}  {
        let materia_id = self.memory().read_u8(item_banks.high(), *materia_id);
        let ap_low = self.memory().read_u8(item_banks.low(), *ap_low);
        let ap_mid = self.memory().read_u8(ap_banks.high(), *ap_mid);
        let ap_high = self.memory().read_u8(ap_banks.low(), *ap_high);
        // SMTRA encodes materia as little-endian bytes:
        // [materia_id, ap_low, ap_mid, ap_high].
        let raw = u32::from_le_bytes([
            materia_id, ap_low, ap_mid, ap_high,
        ]);

        let added = match decode_packed_materia(raw) {
            Ok(Some(materia)) => self.memory().add_materia(materia),
            _ => false,
        };
        self.write_u8(&BankId::Bank4U8, MATERIA_RESULT_ADDRESS, u8::from(!added));
    },

    /// Read a materia removal request without changing stock.
    DMtra {item_banks: BankPair, ap_banks: BankPair, materia_id: u8, ap_low: u8, ap_mid: u8, ap_high: u8, amount: u8}  {
        let memory = self.memory();
        let _ = memory.read_u8(item_banks.high(), *materia_id);
        let _ = memory.read_u8(item_banks.low(), *ap_low);
        let _ = memory.read_u8(ap_banks.high(), *ap_mid);
        let _ = memory.read_u8(ap_banks.low(), *ap_high);
        let _ = amount;
    },

    /// Fill the item inventory with 99 of each item id.
    FlItm {}  {
        self.memory().fill_all_items();
    },
);
