//! Arithmetic and memory opcode handlers.
//!
//! This module implements opcodes that read and write VM memory:
//!
//! - **SET**: Direct assignment (`SETBYTE`, `SETWORD`).
//! - **Arithmetic**: `PLUS`/`MINUS` wrap; `MUL`/`MUL2` cap at the positive
//!   bound; `DIV2` rounds toward negative infinity.
//! - **Saturating variants** (`PLUS!`, `MINUS!`, `INC!`, `DEC!`):
//!   - 8-bit variants clamp to both bounds.
//!   - 16-bit bang variants use one-sided clamping that matches FF7 behavior
//!     (`PLUS2!`/`INC2!` cap at `i16::MAX`, `MINUS2!`/`DEC2!` cap at
//!     `i16::MIN`).
//! - **Bitwise**: `AND`, `OR`, `XOR`, `BITON`, `BITOFF`, `BITXOR`.
//! - **Byte manipulation**: `LBYTE` (copy low byte), `HBYTE` (extract high
//!   byte), `TWOBYTE` (assemble u16 from two u8 values).
//! - **Trigonometry**: `SIN`/`COS` use FF7's 0..=255 angle representation
//!   with fixed-point 12-bit scaling.
//! - **Search**: `SEARCHX` scans a memory range for a matching byte.
//! - **RNG**: `RANDOM` writes a pseudo-random byte, `RDMSD` reseeds.
//!
//! # Compatibility notes
//!
//! - `RDMSD`/`RANDOM` use an internal LCG state in [`FieldVM`] instead of the
//!   original FF7 RNG behavior. This is acceptable for the
//!   current VM integration stage.
//! - `SIN`/`COS` use floating-point trig (`f64`) with FF7-style fixed-point
//!   scaling. Exact lookup-table parity can be validated later when gameplay
//!   comparisons against the original executable are available.
//!
//! # Arithmetic behavior reference
//!
//! The table below summarizes overflow, underflow, and rounding behavior used
//! by each arithmetic family.
//!
//! | Opcode(s) | Width | Behavior |
//! | --- | --- | --- |
//! | `PLUS`, `MINUS`, `INC`, `DEC` | 8-bit | Wrap in `0..=255`. |
//! | `PLUS2`, `MINUS2`, `INC2`, `DEC2` | 16-bit | Wrap in two's-complement `i16`. |
//! | `PLUS!`, `MINUS!`, `INC!`, `DEC!` | 8-bit | Clamp to `0..=255`. |
//! | `PLUS2!`, `INC2!` | 16-bit | Clamp positive overflow at `i16::MAX`; negative underflow wraps. |
//! | `MINUS2!`, `DEC2!` | 16-bit | Clamp negative underflow at `i16::MIN`; positive overflow wraps. |
//! | `MUL` | 8-bit | Multiply and cap at `255`. |
//! | `MUL2` | 16-bit | Multiply and cap positive overflow at `i16::MAX`; negative underflow wraps. |
//! | `DIV` | 8-bit | Integer division; skip when denominator is `0`. |
//! | `DIV2` | 16-bit | Floor division (round toward `-inf`); skip when denominator is `0`. |
//! | `MOD` | 8-bit | Unsigned remainder; skip when denominator is `0`. |
//! | `MOD2` | 16-bit | Floor-division remainder (sign follows denominator); skip when denominator is `0`. |

use crate::current_context::CurrentContext;
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use lifestream_fixed::{Angle, Trig, Q12};

handlers!(
    self;
    /// PLUS!: Add an 8-bit operand with saturation at `u8::MAX`.
    PlusBang {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, lhs.saturating_add(rhs));
    },

    /// PLUS2!: Add a 16-bit operand with one-sided saturation at `i16::MAX`.
    Plus2Bang {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        // FF7 PLUS2! clamps only on the positive side.
        let result = {
            let result = i32::from(lhs) + i32::from(rhs);
            if result > i32::from(i16::MAX) {
                i16::MAX
            } else {
                result as i16
            }
        };
        self.write_u16(banks.high(), *address, result as u16);
    },

    /// MINUS!: Subtract an 8-bit operand with saturation at `0`.
    MinusBang {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, lhs.saturating_sub(rhs));
    },

    /// MINUS2!: Subtract a 16-bit operand with one-sided saturation at
    /// `i16::MIN`.
    /// Unused in FF7. Correct behavior is unknown.
    Minus2Bang {banks: BankPair, address: u8, value: i16}  {
        warn_state!(self, "unused opcode executed");
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        // FF7 MINUS2! clamps only on the negative side.
        let result = {
            let result = i32::from(lhs) - i32::from(rhs);
            if result < i32::from(i16::MIN) {
                i16::MIN
            } else {
                result as i16
            }
        };
        self.write_u16(banks.high(), *address, result as u16);
    },

    /// INC!: Increment an 8-bit value with saturation at `u8::MAX`.
    IncBang {bank: Bank, address: u8}  {
        let value = self.memory().read_u8(bank.id(), *address);
        self.write_u8(bank.id(), *address, value.saturating_add(1));
    },

    /// INC2!: Increment a 16-bit value with one-sided saturation at
    /// `i16::MAX`.
    Inc2Bang {bank: Bank, address: u8}  {
        let value = self.memory().read_i16(bank.id(), i16::from(*address));
        let next = if value == i16::MAX { i16::MAX } else { value.wrapping_add(1) };
        self.write_u16(bank.id(), *address, next as u16);
    },

    /// DEC!: Decrement an 8-bit value with saturation at `0`.
    DecBang {bank: Bank, address: u8}  {
        let value = self.memory().read_u8(bank.id(), *address);
        self.write_u8(bank.id(), *address, value.saturating_sub(1));
    },

    /// DEC2!: Decrement a 16-bit value with one-sided saturation at
    /// `i16::MIN`.
    /// Unused in FF7. Correct behavior is unknown.
    Dec2Bang {bank: Bank, address: u8}  {
        warn_state!(self, "unused opcode executed");
        let value = self.memory().read_i16(bank.id(), i16::from(*address));
        let next = if value == i16::MIN { i16::MIN } else { value.wrapping_sub(1) };
        self.write_u16(bank.id(), *address, next as u16);
    },

    /// RDMSD: Reseed the VM RNG state.
    ///
    /// This VM uses an internal LCG state. It does not emulate FF7's
    /// table-offset seeding details.
    RdmSd {bank: Bank, seed: u8}  {
        let seed = self.memory().read_u8(bank.id(), *seed);
        self.random_state_mut().seed_low_byte(seed);
    },

    /// SETBYTE: Copy a byte value. The low bank resolves the source and the
    /// high bank selects the destination address.
    SetByte {banks: BankPair, address: u8, value: u8}  {
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, rhs);
    },

    /// SETWORD: Copy a 16-bit value. Same bank convention as SETBYTE.
    SetWord {banks: BankPair, address: u8, value: i16}  {
        let rhs = self.memory().read_i16(banks.low(), *value) as u16;
        self.write_u16(banks.high(), *address, rhs);
    },

    /// BITON: Set a bit in an 8-bit destination value. The low bank resolves
    /// the bit index, as for the source of SETBYTE.
    BitOn {banks: BankPair, address: u8, bit: u8}  {
        let current = self.memory().read_u8(banks.high(), *address);
        let mask = bit_mask_u8(self.memory().read_u8(banks.low(), *bit));
        self.write_u8(banks.high(), *address, current | mask);
    },

    /// BITOFF: Clear a bit in an 8-bit destination value. The low bank
    /// resolves the bit index.
    BitOff {banks: BankPair, address: u8, bit: u8}  {
        let current = self.memory().read_u8(banks.high(), *address);
        let mask = bit_mask_u8(self.memory().read_u8(banks.low(), *bit));
        self.write_u8(banks.high(), *address, current & !mask);
    },

    /// BITXOR: Toggle a bit in an 8-bit destination value.
    /// Unused in FF7. Correct behavior is unknown.
    BitXor {banks: BankPair, address: u8, bit: u8}  {
        warn_state!(self, "unused opcode executed");
        let current = self.memory().read_u8(banks.high(), *address);
        let mask = bit_mask_u8(self.memory().read_u8(banks.low(), *bit));
        self.write_u8(banks.high(), *address, current ^ mask);
    },

    /// PLUS: Add an 8-bit operand with wrapping arithmetic.
    Plus {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, lhs.wrapping_add(rhs));
    },

    /// PLUS2: Add a 16-bit operand with wrapping arithmetic.
    Plus2 {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        self.write_u16(banks.high(), *address, lhs.wrapping_add(rhs) as u16);
    },

    /// MINUS: Subtract an 8-bit operand with wrapping arithmetic.
    Minus {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, lhs.wrapping_sub(rhs));
    },

    /// MINUS2: Subtract a 16-bit operand with wrapping arithmetic.
    Minus2 {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        self.write_u16(banks.high(), *address, lhs.wrapping_sub(rhs) as u16);
    },

    /// MUL: Multiply two 8-bit values and cap the result at `255`.
    Mul {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        let product = u16::from(lhs) * u16::from(rhs);
        let result = product.min(u16::from(u8::MAX)) as u8;
        self.write_u8(banks.high(), *address, result);
    },

    /// MUL2: Multiply two 16-bit values and cap positive overflow at
    /// `i16::MAX`.
    Mul2 {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        // FF7 MUL2 clamps only on the positive side.
        let result = {
            let product = i32::from(lhs) * i32::from(rhs);
            if product > i32::from(i16::MAX) {
                i16::MAX
            } else {
                product as i16
            }
        };
        self.write_u16(banks.high(), *address, result as u16);
    },

    /// DIV: Divide an 8-bit value and skip the write when denominator is `0`.
    Div {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        if let Some(quotient) = lhs.checked_div(rhs) {
            self.write_u8(banks.high(), *address, quotient);
        }
    },

    /// DIV2: Divide a 16-bit value with floor rounding and skip division by
    /// zero.
    Div2 {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        if rhs != 0 {
            // FF7 DIV2 rounds toward negative infinity.
            let lhs_i32 = i32::from(lhs);
            let rhs_i32 = i32::from(rhs);
            let quotient = lhs_i32 / rhs_i32;
            let remainder = lhs_i32 % rhs_i32;
            let result = if remainder != 0 && (remainder.is_negative() != rhs_i32.is_negative()) {
                (quotient - 1) as i16
            } else {
                quotient as i16
            };
            self.write_u16(banks.high(), *address, result as u16);
        }
    },

    /// MOD: Compute an 8-bit remainder and skip the write when denominator is
    /// `0`.
    Mod {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        if rhs != 0 {
            self.write_u8(banks.high(), *address, lhs % rhs);
        }
    },

    /// MOD2: Compute a 16-bit remainder paired with [`Self::div2`] floor
    /// division semantics.
    Mod2 {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        if rhs != 0 {
            // Keep MOD2 paired with DIV2 floor semantics.
            let lhs_i32 = i32::from(lhs);
            let rhs_i32 = i32::from(rhs);
            let mut remainder = lhs_i32 % rhs_i32;
            if remainder != 0 && (remainder.is_negative() != rhs_i32.is_negative()) {
                remainder += rhs_i32;
            }
            let result = remainder as i16;
            self.write_u16(banks.high(), *address, result as u16);
        }
    },

    /// AND: Bitwise AND between two 8-bit values.
    And {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, lhs & rhs);
    },

    /// AND2: Bitwise AND between two 16-bit values.
    And2 {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        self.write_u16(banks.high(), *address, (lhs & rhs) as u16);
    },

    /// OR: Bitwise OR between two 8-bit values.
    Or {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, lhs | rhs);
    },

    /// OR2: Bitwise OR between two 16-bit values.
    Or2 {banks: BankPair, address: u8, value: i16}  {
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        self.write_u16(banks.high(), *address, (lhs | rhs) as u16);
    },

    /// XOR: Bitwise XOR between two 8-bit values.
    Xor {banks: BankPair, address: u8, value: u8}  {
        let lhs = self.memory().read_u8(banks.high(), *address);
        let rhs = self.memory().read_u8(banks.low(), *value);
        self.write_u8(banks.high(), *address, lhs ^ rhs);
    },

    /// XOR2: Bitwise XOR between two 16-bit values.
    /// Unused in FF7. Correct behavior is unknown.
    Xor2 {banks: BankPair, address: u8, value: i16}  {
        warn_state!(self, "unused opcode executed");
        let lhs = self.memory().read_i16(banks.high(), i16::from(*address));
        let rhs = self.memory().read_i16(banks.low(), *value);
        self.write_u16(banks.high(), *address, (lhs ^ rhs) as u16);
    },

    /// INC: Increment an 8-bit value with wrapping arithmetic.
    Inc {bank: Bank, address: u8}  {
        let value = self.memory().read_u8(bank.id(), *address);
        let next = value.wrapping_add(1);
        self.write_u8(bank.id(), *address, next);
    },

    /// INC2: Increment a 16-bit value with wrapping arithmetic.
    Inc2 {bank: Bank, address: u8}  {
        let value = self.memory().read_u16(bank.id(), u16::from(*address));
        let next = value.wrapping_add(1);
        self.write_u16(bank.id(), *address, next);
    },

    /// DEC: Decrement an 8-bit value with wrapping arithmetic.
    Dec {bank: Bank, address: u8}  {
        let value = self.memory().read_u8(bank.id(), *address);
        let previous = value.wrapping_sub(1);
        self.write_u8(bank.id(), *address, previous);
    },

    /// DEC2: Decrement a 16-bit value with wrapping arithmetic.
    Dec2 {bank: Bank, address: u8}  {
        let value = self.memory().read_u16(bank.id(), *address as u16);
        let next = value.wrapping_sub(1);
        self.write_u16(bank.id(), *address, next);
    },

    /// RANDOM: Write a pseudo-random byte (0..=255) to a memory address.
    ///
    /// This reads from the VM's internal LCG, which the host seeds on every
    /// field load; the original reads a 256-byte table whose position carries
    /// across fields.
    Random {bank: Bank, address: u8}  {
        let value = self.random_state_mut().next_u8();
        self.write_u8(bank.id(), *address, value);
    },

    /// LBYTE: Copy a byte from source to destination (low byte of a word).
    /// Unused in FF7. Correct behavior is unknown.
    LByte {banks: BankPair, dest: u8, source: u8}  {
        warn_state!(self, "unused opcode executed");
        let value = self.memory().read_u8(banks.low(), *source);
        self.write_u8(banks.high(), *dest, value);
    },

    /// HBYTE: Extract the high byte of a 16-bit source value.
    /// Unused in FF7. Correct behavior is unknown.
    HByte {banks: BankPair, dest: u8, source: u16}  {
        warn_state!(self, "unused opcode executed");
        let value = self.memory().read_u16(banks.low(), *source);
        self.write_u8(banks.high(), *dest, (value >> 8) as u8);
    },

    /// TWOBYTE: Assemble a u16 from two separate u8 values (low and high
    /// bytes) and write the result to the destination address.
    TwoByte {first_banks: BankPair, high_bank: LowNibbleBank, address: u8, low: u8, high: u8}  {
        let low_value = self.memory().read_u8(first_banks.low(), *low);
        let high_value = self.memory().read_u8(high_bank.id(), *high);
        let combined = u16::from_le_bytes([low_value, high_value]);
        self.write_u16(first_banks.high(), *address, combined);
    },

    /// SETX: Forward an extended-variable write request to the host runtime.
    /// Unused in FF7. Details are currently unknown.
    SetX {param1: u8, param2: u8, param3: u8, param4: u8, param5: u8, param6: u8}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// GETX: Forward an extended-variable read request to the host runtime.
    /// Unused in FF7. Details are currently unknown.
    GetX {param1: u8, param2: u8, param3: u8, param4: u8, param5: u8, param6: u8}  {
        warn_state!(self, "unimplemented opcode");
    },

    /// SEARCHX: Linear scan through a memory range looking for a matching
    /// byte. The scan starts at `index + start` and ends at `index + end`.
    /// Writes the matching address to `result`, or `0xFF` if not found.
    /// Unused in FF7. Correct behavior is unknown.
    SearchX {first_banks: BankPair, second_banks: BankPair, third_banks: BankPair, index: u8, start: u16, end: u16, value: u8, result: u8}  {
        warn_state!(self, "unused opcode executed");
        let start = self.memory().read_u16(first_banks.low(), *start);
        let end = self.memory().read_u16(second_banks.high(), *end);
        let value = self.memory().read_u8(second_banks.low(), *value);

        let base = usize::from(*index);
        let start_addr = base.saturating_add(usize::from(start)).min(usize::from(u8::MAX));
        let end_addr = base.saturating_add(usize::from(end)).min(usize::from(u8::MAX));

        let mut found = u8::MAX;
        if start_addr <= end_addr {
            for address in start_addr..=end_addr {
                let address = address as u8;
                if self.memory().read_u8(first_banks.high(), address) == value {
                    found = address;
                    break;
                }
            }
        }

        self.write_u8(third_banks.low(), *result, found);
    },

    /// SIN: Writes `(sin(angle) * multiplier + addend) >> 12` to the destination.
    ///
    /// The angle has 4096 units per turn. The addend is added before the shift,
    /// so it is in 1/4096 units. The 16-bit write keeps the low 16 bits of the
    /// result. `kuro_4` uses it to place points on circles.
    Sin {angle_multiplier_banks: BankPair, addend_destination_banks: BankPair, angle: u16, multiplier: u16, addend: u16, destination: u8}  {
        let angle = self.memory().read_i16(angle_multiplier_banks.high(), *angle as i16);
        let multiplier = self.memory().read_i16(angle_multiplier_banks.low(), *multiplier as i16);
        let addend = self.memory().read_i16(addend_destination_banks.high(), *addend as i16);

        let result = self.compute_trig_value(angle, multiplier, addend, true);
        self.write_u16(addend_destination_banks.low(), *destination, result);
    },

    /// COS: Writes `(cos(angle) * multiplier + addend) >> 12` to the destination,
    /// with the conventions of [`Self::sin`].
    Cos {angle_multiplier_banks: BankPair, addend_destination_banks: BankPair, angle: u16, multiplier: u16, addend: u16, destination: u8}  {
        let angle = self.memory().read_i16(angle_multiplier_banks.high(), *angle as i16);
        let multiplier = self.memory().read_i16(angle_multiplier_banks.low(), *multiplier as i16);
        let addend = self.memory().read_i16(addend_destination_banks.high(), *addend as i16);

        let result = self.compute_trig_value(angle, multiplier, addend, false);
        self.write_u16(addend_destination_banks.low(), *destination, result);
    },
);

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Computes a `SIN`/`COS` result as the 16-bit value the original writes.
    ///
    /// The wave is the [`Trig::F64Trunc`] sine or cosine. The product with the
    /// multiplier and the addend stay within `i32`: `4096 * 32768 + 32768`.
    fn compute_trig_value(&self, angle: i16, multiplier: i16, addend: i16, use_sine: bool) -> u16 {
        let angle = Angle::from(angle);
        let wave = if use_sine {
            Trig::F64Trunc.sin(angle)
        } else {
            Trig::F64Trunc.cos(angle)
        };
        // The addend joins the product before the shift, so the raw value is used.
        let scaled = wave.0 * i32::from(multiplier) + i32::from(addend);
        // The original writes the low 16 bits of the arithmetic shift.
        Q12(scaled).floor() as u16
    }
}

/// Returns the byte mask of a bit index; indices `8..=31` give no bit.
fn bit_mask_u8(bit: u8) -> u8 {
    // The shift uses the low five bits of the index on a 32-bit value, and the
    // destination keeps the low byte, so index 33 sets bit 1.
    (1u32 << (bit & 0x1f)) as u8
}
