//! Field opcode definitions and parsing.
//!
//! FF7 field scripts are encoded as a stream of mostly single-byte opcodes
//! (0x00 through 0xFF) followed by opcode-specific operand bytes. `SPECIAL`
//! (`0x0F`) acts as a prefix byte and therefore forms a prefixed two-byte
//! opcode together with its sub-opcode byte. The [`fvm_ops!`] macro generates
//! the flattened [`FieldOpcode`] enum and derives [`BinRead`] so that the
//! bytecode can be parsed directly into typed values.
//!
//! # Opcode categories
//!
//! | Range | Category |
//! |---|---|
//! | 0x00..=0x0F | Control flow, requests, party split, SPECIAL |
//! | 0x10..=0x1F | Jumps and IF conditionals |
//! | 0x20..=0x3F | Minigames, battle setup, wait, KAWAI, background |
//! | 0x40..=0x5F | Dialogs, menus, items, materia, camera shake |
//! | 0x60..=0x6F | Map jumps, camera scroll, fade |
//! | 0x70..=0x9F | Battle, party queries, arithmetic, memory ops |
//! | 0xA0..=0xDF | Entity model, animation, movement, palette |
//! | 0xE0..=0xFF | Background layers, palette ops, audio, movie |
//!
//! # Jump target resolution
//!
//! Jump distances are encoded relative to the opcode position. Forward jumps
//! add to `opcode_offset + 1`, backward jumps subtract from `opcode_offset`.
//! Conditional IF jumps use `opcode_offset + (opcode_size - 1)` or
//! `opcode_offset + (opcode_size - 2)` for their short/long variants.

#![allow(
    clippy::unit_arg,
    reason = "binrw's derive passes the unit argument of `parse_with` readers"
)]

mod akao;
mod cmusc;
mod kawai;
pub mod table;
mod types;

pub(crate) use akao::AkaoChannel;
pub use akao::AkaoOperation;
pub use cmusc::CMuscCommand;
pub use kawai::{
    EyeTextureSelector, KawaiEyeTextureCommand, KawaiEyeTextureOperation, KawaiLightColorMatrix,
    KawaiLightCommand, KawaiLightDirectionMatrix, KawaiLightMatrix, KawaiLightMatrixCommand,
    KawaiOperation, KawaiRgbOffset, KawaiShineCommand, KawaiSubObjectMaskPair,
    KawaiWaterSplashCommand,
};
pub use lifestream_formats::CharacterId;
pub(crate) use types::{menu_request, window_id, window_mode};
pub use types::{
    BackgroundDepthLayer, Bank, BankPair, BattleModeFlags, BattleModeFlagsPrimary,
    BattleModeFlagsQuaternary, BattleModeFlagsSecondary, BattleModeFlagsTertiary, BattleTable,
    BinarySwitch, CameraScrollType, CharacterActionSlot, ComparisonOp, FadeType, HighNibbleBank,
    InvertedBinarySwitch, LadderAdvanceKey, LowNibbleBank, MapDisplayMode, MenuKind, MinigameType,
    MinigameValue, MovieCameraPlayback, OffsetMovementType, PartySlot, PriorityFunction, ShakeType,
    TurnInterpolation, TurnSide, WindowSpecialType,
};

use anyhow::{anyhow, Result};
use binrw::BinRead;
use lifestream_types::{WindowId, WindowMode};

/// Converts the leading bytes of an opcode declaration to its table key.
trait OpcodeMagic {
    /// Returns the opcode byte and the `SPECIAL` sub-opcode byte.
    fn key(self) -> (u8, Option<u8>);
}

impl OpcodeMagic for u8 {
    fn key(self) -> (u8, Option<u8>) {
        (self, None)
    }
}

impl OpcodeMagic for &[u8; 2] {
    fn key(self) -> (u8, Option<u8>) {
        (self[0], Some(self[1]))
    }
}

/// A sampled operand value from a parsed [`FieldOpcode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpcodeOperandValue {
    /// Integer-like operand represented in signed form.
    Integer(i64),
    /// Non-integer operand represented by its debug text.
    Text(String),
}

/// Named operand sample from a parsed [`FieldOpcode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcodeOperand {
    /// Operand field name as declared in [`FieldOpcode`].
    pub name: &'static str,
    /// Operand value in analysis-friendly form.
    pub value: OpcodeOperandValue,
}

/// Converts an operand to an analysis-friendly value.
fn opcode_operand_value_from_debug<T: core::fmt::Debug>(value: &T) -> OpcodeOperandValue {
    let text = format!("{value:?}");
    match text.parse::<i64>() {
        Ok(integer) => OpcodeOperandValue::Integer(integer),
        Err(_) => OpcodeOperandValue::Text(text),
    }
}

/// Declares all field opcodes as a flattened `binrw`-parseable enum.
///
/// Each entry maps a magic literal to a named variant with typed operand
/// fields. Most entries use one-byte magics, while `SPECIAL`-prefixed opcodes
/// use byte-string magics such as `b"\x0F\xF5"`. The `BinRead` derive parses
/// each variant in declaration order using little-endian byte ordering for
/// numeric magic values and operand payloads.
///
/// The same declaration list also generates [`for_each_field_opcode!`], which
/// exposes variant and field names to other modules that need opcode-wide code
/// generation (for example dispatch).
macro_rules! fvm_ops {
    (
        $(
            $magic:literal => $name:ident {
                $($(#[$field_meta:meta])* $field:ident : $ty:ty),* $(,)?
            }
        ),* $(,)?
    ) => {
        /// Parsed FF7 field opcode with typed operand fields.
        #[derive(Debug, Clone, PartialEq, Eq, BinRead)]
        pub enum FieldOpcode {
            $(
                #[br(magic = $magic)]
                $name { $($(#[$field_meta])* $field: $ty),* },
            )*
        }

        impl FieldOpcode {
            /// Returns the variant name of a single-byte opcode.
            ///
            /// `SPECIAL` (`0x0F`) selects its variant with a second byte, so
            /// it has no name here.
            pub fn variant_name_from_byte(opcode: u8) -> Option<&'static str> {
                [$((OpcodeMagic::key($magic), stringify!($name))),*]
                    .into_iter()
                    .find(|(key, _)| *key == (opcode, None))
                    .map(|(_, name)| name)
            }

            /// Returns the opcode byte and the `SPECIAL` sub-opcode byte of the variant.
            pub fn opcode_key(&self) -> (u8, Option<u8>) {
                match self {
                    $(Self::$name { .. } => OpcodeMagic::key($magic),)*
                }
            }

            /// Returns the native mnemonic from [`table`]; unused opcodes have none.
            pub fn mnemonic(&self) -> Option<&'static str> {
                let (opcode, sub) = self.opcode_key();
                table::find(opcode, sub).map(|row| row.mnemonic)
            }

            /// Returns the variant name as a static string (e.g. `"Ret"`, `"Req"`).
            pub fn variant_name(&self) -> &'static str {
                match self {
                    $(Self::$name { .. } => stringify!($name),)*
                }
            }

            /// Returns all named operand values for this opcode instance.
            ///
            /// Integer-like values are exposed as [`OpcodeOperandValue::Integer`].
            /// Other values are exposed as [`OpcodeOperandValue::Text`] using
            /// their debug representation.
            pub fn operands(&self) -> Vec<OpcodeOperand> {
                match self {
                    $(
                        Self::$name { $($field),* } => {
                            vec![
                                $(OpcodeOperand {
                                    name: stringify!($field),
                                    value: opcode_operand_value_from_debug($field),
                                }),*
                            ]
                        }
                    ),*
                }
            }
        }

        /// Invokes a callback macro with all opcode variant names and field types.
        ///
        /// Callback shape:
        ///
        /// ```text
        /// callback! {
        ///     VariantName { field_a: FieldTypeA, field_b: FieldTypeB, ... },
        ///     ...
        /// }
        /// ```
        macro_rules! for_each_field_opcode {
            ($callback:ident) => {
                $callback! {
                    $(
                        $name { $($field: $ty),* },
                    )*
                }
            };
        }

        pub(crate) use for_each_field_opcode;
    };
}

fvm_ops! {
    0x00u8 => Ret {},
    0x01u8 => Req { entity: u8, priority_fn: PriorityFunction },
    0x02u8 => ReqSw { entity: u8, priority_fn: PriorityFunction },
    0x03u8 => ReqEw { entity: u8, priority_fn: PriorityFunction },
    0x04u8 => PReq { party_entity: PartySlot, priority_fn: PriorityFunction },
    0x05u8 => PrqSw { party_entity: PartySlot, priority_fn: PriorityFunction },
    0x06u8 => PrqEw { party_entity: PartySlot, priority_fn: PriorityFunction },
    0x07u8 => RetTo { priority_fn: PriorityFunction },
    0x08u8 => Join { speed: u8 },
    0x09u8 => Split {
        x1_y1_banks: BankPair,
        d1_x2_banks: BankPair,
        y2_d2_banks: BankPair,
        x1: i16,
        y1: i16,
        d1: u8,
        x2: i16,
        y2: i16,
        d2: u8,
        speed: u8,
    },
    0x0Au8 => SPtyE {
        first_banks: BankPair,
        second_banks: BankPair,
        first_character: u8,
        second_character: u8,
        third_character: u8,
    },
    0x0Bu8 => GtPyE {
        first_banks: BankPair,
        second_banks: BankPair,
        first_character: u8,
        second_character: u8,
        third_character: u8,
    },
    0x0Cu8 => Unused0C {},
    0x0Du8 => Unused0D {},
    0x0Eu8 => DskCg { disk: u8 },
    b"\x0F\xF5" => Arrow { setting: BinarySwitch },
    b"\x0F\xF6" => PName { banks: BankPair, address: u8, unused: u8, length: u8 },
    b"\x0F\xF7" => GmSpd { bank: LowNibbleBank, address: u8 },
    b"\x0F\xF8" => SmSpd { bank: LowNibbleBank, address: u8 },
    b"\x0F\xF9" => FlMat {},
    b"\x0F\xFA" => FlItm {},
    b"\x0F\xFB" => BtlLck { setting: BinarySwitch },
    b"\x0F\xFC" => MvLck { setting: BinarySwitch },
    b"\x0F\xFD" => SpcNm { slot: u8, name_id: u8 },
    b"\x0F\xFE" => RsGlb {},
    b"\x0F\xFF" => ClItm {},
    0x10u8 => JmpF { distance: u8 },
    0x11u8 => JmpFl { distance: u16 },
    0x12u8 => JmpB { distance: u8 },
    0x13u8 => JmpBl { distance: u16 },
    0x14u8 => IfUb { banks: BankPair, address: u8, value: u8, comparison: ComparisonOp, jump: u8 },
    0x15u8 => IfUbL { banks: BankPair, address: u8, value: u8, comparison: ComparisonOp, jump: u16 },
    0x16u8 => IfSw { banks: BankPair, address: u16, value: i16, comparison: ComparisonOp, jump: u8 },
    0x17u8 => IfSwL { banks: BankPair, address: u16, value: i16, comparison: ComparisonOp, jump: u16 },
    0x18u8 => IfUw { banks: BankPair, address: u16, value: u16, comparison: ComparisonOp, jump: u8 },
    0x19u8 => IfUwL { banks: BankPair, address: u16, value: u16, comparison: ComparisonOp, jump: u16 },
    0x1Au8 => Signal { id: u16 },
    0x1Bu8 => Query { bank: Bank, address: u8, query: u16 },
    0x1Cu8 => Unused1C {},
    0x1Du8 => Unused1D {},
    0x1Eu8 => Unused1E {},
    0x1Fu8 => Unused1F {},
    0x20u8 => Minigame {
        map_id: u16,
        x: i16,
        y: i16,
        walkmesh: u16,
        game_value: MinigameValue,
        game_type: MinigameType,
    },
    0x21u8 => Tutor { tutorial_id: u8 },
    0x22u8 => Btmd2 {
        primary: BattleModeFlagsPrimary,
        secondary: BattleModeFlagsSecondary,
        tertiary: BattleModeFlagsTertiary,
        quaternary: BattleModeFlagsQuaternary,
    },
    0x23u8 => Btrld { bank: Bank, address: u8 },
    0x24u8 => Wait { frames: u16 },
    0x25u8 => NFade {
        rg_banks: BankPair,
        bt_banks: BankPair,
        fade_type: FadeType,
        r: u8,
        g: u8,
        b: u8,
        target_frames: u16,
    },
    0x26u8 => Blink { setting: InvertedBinarySwitch },
    0x27u8 => BgMovie { setting: BinarySwitch },
    0x28u8 => Kawai { op: KawaiOperation },
    0x29u8 => KawaiWait {},
    0x2Au8 => PMovA { party_slot: PartySlot },
    0x2Bu8 => Slip { setting: BinarySwitch },
    0x2Cu8 => BgPdh { bank: HighNibbleBank, layer: BackgroundDepthLayer, depth: i16 },
    0x2Du8 => BgScr { banks: BankPair, layer: BackgroundDepthLayer, x: i16, y: i16 },
    0x2Eu8 => WCls { #[br(parse_with = window_id)] window: WindowId },
    0x2Fu8 => WSizW { #[br(parse_with = window_id)] window: WindowId, x: i16, y: i16, w: u16, h: u16 },
    0x30u8 => IfKey { key_mask: u16, jump: u8 },
    0x31u8 => IfKeyOn { key_mask: u16, jump: u8 },
    0x32u8 => IfKeyOff { key_mask: u16, jump: u8 },
    0x33u8 => UC { setting: InvertedBinarySwitch },
    0x34u8 => PDirA { character: CharacterId },
    0x35u8 => PTurA {
        party_slot: PartySlot,
        duration: u8,
        turn_side: TurnSide,
    },
    0x36u8 => WSpcl { #[br(parse_with = window_id)] window: WindowId, special_type: WindowSpecialType, x: u8, y: u8 },
    0x37u8 => WNumb { banks: BankPair, #[br(parse_with = window_id)] window: WindowId, value_low: u16, value_high: u16, digits: u8 },
    0x38u8 => StTim { hm_banks: BankPair, s_bank: LowNibbleBank, hours: u8, minutes: u8, seconds: u8 },
    0x39u8 => GoldU { banks: BankPair, low_amount: u16, high_amount: u16 },
    0x3Au8 => GoldD { banks: BankPair, low_amount: u16, high_amount: u16 },
    0x3Bu8 => ChGld { banks: BankPair, low_address: u8, high_address: u8 },
    0x3Cu8 => HmpMax1 {},
    0x3Du8 => HmpMax2 {},
    0x3Eu8 => Mhmmx {},
    0x3Fu8 => HmpMax3 {},
    0x40u8 => Message { #[br(parse_with = window_id)] window: WindowId, dialog: u8 },
    0x41u8 => MPara { banks: BankPair, #[br(parse_with = window_id)] window: WindowId, index: u8, value: u8 },
    0x42u8 => MPra2 { banks: BankPair, #[br(parse_with = window_id)] window: WindowId, index: u8, value: u16 },
    0x43u8 => MpNam { dialog_id: u8 },
    0x44u8 => Unused44 {},
    0x45u8 => MpU { bank: Bank, party_slot: PartySlot, value: u16 },
    0x46u8 => Unused46 {},
    0x47u8 => MpD { bank: Bank, party_slot: PartySlot, value: u16 },
    0x48u8 => Ask { bank: Bank, #[br(parse_with = window_id)] window: WindowId, dialog: u8, first: u8, last: u8, address: u8 },
    0x49u8 => Menu { bank: Bank, menu_type: MenuKind, param: u8 },
    0x4Au8 => Menu2 { setting: InvertedBinarySwitch },
    0x4Bu8 => BtlTb { table_index: BattleTable },
    0x4Cu8 => Unused4C {},
    0x4Du8 => HpUp { bank: Bank, party_slot: PartySlot, value: u16 },
    0x4Eu8 => Unused4E {},
    0x4Fu8 => HpDwn { bank: Bank, party_slot: PartySlot, value: u16 },
    0x50u8 => Window { #[br(parse_with = window_id)] window: WindowId, x: i16, y: i16, w: u16, h: u16 },
    0x51u8 => WMove { #[br(parse_with = window_id)] window: WindowId, x: i16, y: i16 },
    0x52u8 => WMode { #[br(parse_with = window_id)] window: WindowId, #[br(parse_with = window_mode)] mode: WindowMode, no_interact: BinarySwitch },
    0x53u8 => WRest { #[br(parse_with = window_id)] window: WindowId },
    0x54u8 => WClse { #[br(parse_with = window_id)] window: WindowId },
    0x55u8 => WRow { #[br(parse_with = window_id)] window: WindowId, rows: u8 },
    0x56u8 => GWcol {
        first_banks: BankPair,
        second_banks: BankPair,
        corner: u8,
        r: u8,
        g: u8,
        b: u8,
    },
    0x57u8 => SWcol {
        first_banks: BankPair,
        second_banks: BankPair,
        corner: u8,
        r: u8,
        g: u8,
        b: u8,
    },
    0x58u8 => StItm { banks: BankPair, item_id: u16, amount: u8 },
    0x59u8 => DlItm { banks: BankPair, item_id: u16, amount: u8 },
    0x5Au8 => CkItm { banks: BankPair, item_id: u16, address: u8 },
    0x5Bu8 => SMtra {
        item_banks: BankPair,
        ap_banks: BankPair,
        materia_id: u8,
        ap_low: u8,
        ap_mid: u8,
        ap_high: u8,
    },
    0x5Cu8 => DMtra {
        item_banks: BankPair,
        ap_banks: BankPair,
        materia_id: u8,
        ap_low: u8,
        ap_mid: u8,
        ap_high: u8,
        amount: u8,
    },
    0x5Du8 => Unused5D {},
    0x5Eu8 => Shake {
        x_banks: BankPair,
        y_banks: BankPair,
        shake_type: ShakeType,
        x_amplitude: u8,
        x_frames: u8,
        y_amplitude: u8,
        y_frames: u8,
    },
    0x5Fu8 => Nop {},
    0x60u8 => MapJump { field: u16, x: i16, y: i16, walkmesh: i16, direction: u8 },
    0x61u8 => ScrlO { entity: u8 },
    0x62u8 => ScrlC {
        bank: Bank,
        speed: u16,
        scroll_type: CameraScrollType,
    },
    0x63u8 => ScrlA {
        bank: Bank,
        speed: u16,
        entity: u8,
        scroll_type: CameraScrollType,
    },
    0x64u8 => Scr2D { banks: BankPair, target_x: i16, target_y: i16 },
    0x65u8 => ScrCc {},
    0x66u8 => Scr2Dc {
        xy_banks: BankPair,
        speed_bank: LowNibbleBank,
        x: i16,
        y: i16,
        speed: u16,
    },
    0x67u8 => ScrlW {},
    0x68u8 => Scr2Dl {
        xy_banks: BankPair,
        speed_bank: LowNibbleBank,
        x: i16,
        y: i16,
        speed: u16,
    },
    0x69u8 => MpDsp { mode: MapDisplayMode },
    0x6Au8 => VwOft {
        banks: BankPair,
        z_offset: u16,
        duration: u16,
        mode: u8,
    },
    0x6Bu8 => Fade { rg_banks: BankPair, b_bank: LowNibbleBank, r: u8, g: u8, b: u8, speed: u8, fade_type: FadeType, initial_progress: u8 },
    0x6Cu8 => FadeW {},
    0x6Du8 => IdLck { walkmesh: u16, setting: BinarySwitch },
    0x6Eu8 => LstMp { bank: Bank, address: u8 },
    0x6Fu8 => ScrlP {
        bank: Bank,
        speed: u16,
        party_slot: PartySlot,
        scroll_type: CameraScrollType,
    },
    0x70u8 => Battle { bank: Bank, battle_id: u16 },
    0x71u8 => BtlOn { setting: InvertedBinarySwitch },
    0x72u8 => BtlMd { primary: BattleModeFlagsPrimary, secondary: BattleModeFlagsSecondary },
    0x73u8 => Pgtdr { bank: Bank, party_slot: PartySlot, address: u8 },
    0x74u8 => GetPc { bank: Bank, party_slot: PartySlot, address: u8 },
    0x75u8 => Pxyzi { xy_banks: BankPair, zt_banks: BankPair, party_slot: PartySlot, x_address: u8, y_address: u8, z_address: u8, walkmesh_address: u8 },
    0x76u8 => PlusBang { banks: BankPair, address: u8, value: u8 },
    0x77u8 => Plus2Bang { banks: BankPair, address: u8, value: i16 },
    0x78u8 => MinusBang { banks: BankPair, address: u8, value: u8 },
    0x79u8 => Minus2Bang { banks: BankPair, address: u8, value: i16 },
    0x7Au8 => IncBang { bank: Bank, address: u8 },
    0x7Bu8 => Inc2Bang { bank: Bank, address: u8 },
    0x7Cu8 => DecBang { bank: Bank, address: u8 },
    0x7Du8 => Dec2Bang { bank: Bank, address: u8 },
    0x7Eu8 => TlkOn { setting: InvertedBinarySwitch },
    0x7Fu8 => RdmSd { bank: Bank, seed: u8 },
    0x80u8 => SetByte { banks: BankPair, address: u8, value: u8 },
    0x81u8 => SetWord { banks: BankPair, address: u8, value: i16 },
    0x82u8 => BitOn { banks: BankPair, address: u8, bit: u8 },
    0x83u8 => BitOff { banks: BankPair, address: u8, bit: u8 },
    0x84u8 => BitXor { banks: BankPair, address: u8, bit: u8 },
    0x85u8 => Plus { banks: BankPair, address: u8, value: u8 },
    0x86u8 => Plus2 { banks: BankPair, address: u8, value: i16 },
    0x87u8 => Minus { banks: BankPair, address: u8, value: u8 },
    0x88u8 => Minus2 { banks: BankPair, address: u8, value: i16 },
    0x89u8 => Mul { banks: BankPair, address: u8, value: u8 },
    0x8Au8 => Mul2 { banks: BankPair, address: u8, value: i16 },
    0x8Bu8 => Div { banks: BankPair, address: u8, value: u8 },
    0x8Cu8 => Div2 { banks: BankPair, address: u8, value: i16 },
    0x8Du8 => Mod { banks: BankPair, address: u8, value: u8 },
    0x8Eu8 => Mod2 { banks: BankPair, address: u8, value: i16 },
    0x8Fu8 => And { banks: BankPair, address: u8, value: u8 },
    0x90u8 => And2 { banks: BankPair, address: u8, value: i16 },
    0x91u8 => Or { banks: BankPair, address: u8, value: u8 },
    0x92u8 => Or2 { banks: BankPair, address: u8, value: i16 },
    0x93u8 => Xor { banks: BankPair, address: u8, value: u8 },
    0x94u8 => Xor2 { banks: BankPair, address: u8, value: i16 },
    0x95u8 => Inc { bank: Bank, address: u8 },
    0x96u8 => Inc2 { bank: Bank, address: u8 },
    0x97u8 => Dec { bank: Bank, address: u8 },
    0x98u8 => Dec2 { bank: Bank, address: u8 },
    0x99u8 => Random { bank: Bank, address: u8 },
    0x9Au8 => LByte { banks: BankPair, dest: u8, source: u8 },
    0x9Bu8 => HByte { banks: BankPair, dest: u8, source: u16 },
    0x9Cu8 => TwoByte { first_banks: BankPair, high_bank: LowNibbleBank, address: u8, low: u8, high: u8 },
    0x9Du8 => SetX { param1: u8, param2: u8, param3: u8, param4: u8, param5: u8, param6: u8 },
    0x9Eu8 => GetX { param1: u8, param2: u8, param3: u8, param4: u8, param5: u8, param6: u8 },
    0x9Fu8 => SearchX {
        first_banks: BankPair,
        second_banks: BankPair,
        third_banks: BankPair,
        index: u8,
        start: u16,
        end: u16,
        value: u8,
        result: u8,
    },
    0xA0u8 => PC { character: CharacterId },
    0xA1u8 => Char { model: u8 },
    0xA2u8 => DfAnm { animation: u8, speed: u8 },
    0xA3u8 => Anime1 { animation: u8, speed: u8 },
    0xA4u8 => Visi { setting: BinarySwitch },
    0xA5u8 => Xyzi { xy_banks: BankPair, zt_banks: BankPair, x: i16, y: i16, z: i16, walkmesh: u16 },
    0xA6u8 => Xyi { xy_banks: BankPair, walkmesh_banks: BankPair, x: i16, y: i16, walkmesh: u16 },
    0xA7u8 => Xyz { xy_banks: BankPair, z_banks: BankPair, x: i16, y: i16, z: u16 },
    0xA8u8 => Move { banks: BankPair, x: i16, y: i16 },
    0xA9u8 => CMove { banks: BankPair, x: i16, y: i16 },
    0xAAu8 => MovA { entity: u8 },
    0xABu8 => TurA {
        entity: u8,
        duration: u8,
        turn_side: TurnSide,
    },
    0xACu8 => AnimW {},
    0xADu8 => FMove { banks: BankPair, x: i16, y: i16 },
    0xAEu8 => Anime2 { animation: u8, speed: u8 },
    0xAFu8 => AnimBang1 { animation: u8, speed: u8 },
    0xB0u8 => CAnim1 { animation: u8, first: u8, last: u8, speed_divisor: u8 },
    0xB1u8 => CAnmBang1 { animation: u8, first: u8, last: u8, speed_divisor: u8 },
    0xB2u8 => MSped { bank: Bank, factor: u16 },
    0xB3u8 => Dir { bank: Bank, direction: u8 },
    0xB4u8 => TurnGen {
        bank: Bank,
        rotation: u8,
        turn_side: TurnSide,
        duration: u8,
        interpolation: TurnInterpolation,
    },
    0xB5u8 => Turn {
        bank: Bank,
        target: u16,
        duration: u8,
        interpolation: TurnInterpolation,
    },
    0xB6u8 => DirA { entity: u8 },
    0xB7u8 => GetDir { bank: Bank, entity: u8, address: u8 },
    0xB8u8 => GetAxy { banks: BankPair, entity: u8, x_address: u8, y_address: u8 },
    0xB9u8 => GetAi { bank: Bank, entity: u8, address: u8 },
    0xBAu8 => AnimBang2 { animation: u8, speed: u8 },
    0xBBu8 => CAnim2 { animation: u8, first: u8, last: u8, speed_divisor: u8 },
    0xBCu8 => CAnmBang2 { animation: u8, first: u8, last: u8, speed_divisor: u8 },
    0xBDu8 => ASped { bank: Bank, speed: u16 },
    0xBEu8 => UnusedBE {},
    0xBFu8 => CC { entity: u8 },
    0xC0u8 => Jump { xy_banks: BankPair, th_banks: BankPair, x: i16, y: i16, walkmesh: i16, height: u16 },
    0xC1u8 => Axyzi {
        xy_banks: BankPair,
        zt_banks: BankPair,
        entity: u8,
        x_address: u8,
        y_address: u8,
        z_address: u8,
        walkmesh_address: u8,
    },
    0xC2u8 => Lader {
        xy_banks: BankPair,
        zt_banks: BankPair,
        x: i16,
        y: i16,
        z: i16,
        walkmesh: u16,
        advance_key: LadderAdvanceKey,
        animation: u8,
        direction: u8,
        speed: u8,
    },
    0xC3u8 => Ofst {
        xy_banks: BankPair,
        zs_banks: BankPair,
        movement: OffsetMovementType,
        x: i16,
        y: i16,
        z: i16,
        duration: u16,
    },
    0xC4u8 => OfstW {},
    0xC5u8 => TalkR { bank: Bank, radius: u8 },
    0xC6u8 => SlidR { bank: Bank, radius: u8 },
    0xC7u8 => Solid { setting: InvertedBinarySwitch },
    0xC8u8 => PrtyP { character: CharacterId },
    0xC9u8 => PrtyM { character: CharacterId },
    0xCAu8 => PrtyE {
        first: CharacterId,
        second: CharacterId,
        third: CharacterId
    },
    0xCBu8 => IfPrTyQ { character: CharacterId, jump: u8 },
    0xCCu8 => IfMemBq { character: CharacterId, jump: u8 },
    0xCDu8 => MmbUd { setting: BinarySwitch, character: CharacterId },
    0xCEu8 => MmbLk { character: CharacterId },
    0xCFu8 => MmbUk { character: CharacterId },
    0xD0u8 => Line { x1: i16, y1: i16, z1: i16, x2: i16, y2: i16, z2: i16 },
    0xD1u8 => LinOn { setting: BinarySwitch },
    0xD2u8 => MpJpO { setting: InvertedBinarySwitch },
    0xD3u8 => SLine {
        x1_y1_banks: BankPair,
        z1_x2_banks: BankPair,
        y2_z2_banks: BankPair,
        x1: i16,
        y1: i16,
        z1: i16,
        x2: i16,
        y2: i16,
        z2: i16,
    },
    0xD4u8 => Sin {
        angle_multiplier_banks: BankPair,
        addend_destination_banks: BankPair,
        angle: u16,
        multiplier: u16,
        addend: u16,
        destination: u8,
    },
    0xD5u8 => Cos {
        angle_multiplier_banks: BankPair,
        addend_destination_banks: BankPair,
        angle: u16,
        multiplier: u16,
        addend: u16,
        destination: u8,
    },
    0xD6u8 => TlkR2 { bank: Bank, radius: u16 },
    0xD7u8 => SldR2 { bank: Bank, radius: u16 },
    0xD8u8 => PMJmp { jump_id: u16 },
    0xD9u8 => PMJmp2 {},
    0xDAu8 => Akao2 {
        first_banks: BankPair,
        second_banks: BankPair,
        op_bank: LowNibbleBank,
        operation: AkaoOperation,
        param1: u16,
        param2: u16,
        param3: u16,
        param4: u16,
        param5: u16,
    },
    0xDBu8 => FcFix { setting: BinarySwitch },
    0xDCu8 => CCanm { animation: u8, speed: u8, action_id: CharacterActionSlot },
    0xDDu8 => AnimB {},
    0xDEu8 => TurnW {},
    0xDFu8 => MpPal {
        first_banks: BankPair,
        second_banks: BankPair,
        third_bank: LowNibbleBank,
        source_palette: u8,
        destination_palette: u8,
        start: u8,
        blue: u8,
        green: u8,
        red: u8,
        size: u8,
    },
    0xE0u8 => BgOn { banks: BankPair, background_state_id: u8, background_state_bit: u8 },
    0xE1u8 => BgOff { banks: BankPair, background_state_id: u8, background_state_bit: u8 },
    0xE2u8 => BgRol { bank: Bank, background_state_id: u8 },
    0xE3u8 => BgRol2 { bank: Bank, background_state_id: u8 },
    0xE4u8 => BgClr { bank: Bank, background_state_id: u8 },
    0xE5u8 => StPal { banks: BankPair, source: u8, destination: u8, size: u8 },
    0xE6u8 => LdPal { banks: BankPair, source: u8, destination: u8, size: u8 },
    0xE7u8 => CpPal { banks: BankPair, source: u8, destination: u8, size: u8 },
    0xE8u8 => RtPal {
        first_banks: BankPair,
        second_banks: BankPair,
        source: u8,
        destination: u8,
        count: u8,
        amount: u8,
    },
    0xE9u8 => AdPal {
        first_banks: BankPair,
        second_banks: BankPair,
        third_bank: HighNibbleBank,
        source_palette: u8,
        destination_palette: u8,
        blue: u8,
        green: u8,
        red: u8,
        size: u8,
    },
    0xEAu8 => MpPal2 {
        first_banks: BankPair,
        second_banks: BankPair,
        third_bank: HighNibbleBank,
        source_palette: u8,
        destination_palette: u8,
        blue: u8,
        green: u8,
        red: u8,
        size: u8,
    },
    0xEBu8 => StPls { source: u8, destination: u8, start: u8, size: u8 },
    0xECu8 => LdPls { source: u8, destination: u8, start: u8, size: u8 },
    0xEDu8 => CpPal2 {
        first_banks: BankPair,
        second_banks: BankPair,
        source: u8,
        destination: u8,
        source_size: u8,
        destination_size: u8,
        start: u8,
    },
    0xEEu8 => RtPal2 { param1: u8, param2: u8, param3: u8, param4: u8, param5: u8, param6: u8, param7: u8 },
    0xEFu8 => AdPal2 {
        first_banks: BankPair,
        second_banks: BankPair,
        third_banks: BankPair,
        source_palette: u8,
        destination_palette: u8,
        start: u8,
        blue: u8,
        green: u8,
        red: u8,
        size: u8,
    },
    0xF0u8 => Music { track: u8 },
    0xF1u8 => Sound { banks: BankPair, sound_id: u16, pan: u8 },
    0xF2u8 => Akao {
        first_banks: BankPair,
        second_banks: BankPair,
        op_bank: LowNibbleBank,
        operation: AkaoOperation,
        param1: u8,
        param2: u16,
        param3: u16,
        param4: u16,
        param5: u16,
    },
    0xF3u8 => MusVt { track: u8 },
    0xF4u8 => MusVm { track: u8 },
    0xF5u8 => MuLck { setting: BinarySwitch },
    0xF6u8 => BMusc { track: u8 },
    0xF7u8 => UnusedF7 {},
    0xF8u8 => PMvie { movie: u8 },
    0xF9u8 => Movie {},
    0xFAu8 => MVieF { bank: Bank, address: u8 },
    0xFBu8 => MvCam { setting: MovieCameraPlayback },
    0xFCu8 => FMusc { track: u8 },
    0xFDu8 => CMusc {
        track: u8,
        banks: BankPair,
        command: CMuscCommand,
        param1: u16,
        param2: u16,
    },
    0xFEu8 => ChMst { bank: Bank, address: u8 },
    0xFFu8 => GameOver {}
}

impl FieldOpcode {
    /// Returns the deterministic jump target for static script validation.
    ///
    /// Non-jump opcodes return `Ok(None)`.
    pub fn jump_target(&self, opcode_offset: usize, opcode_size: usize) -> Result<Option<usize>> {
        match self {
            // Forward jumps: base is opcode_offset + 1 (the byte after the
            // magic byte). Distance is added to the base.
            Self::JmpF { distance } => {
                let base = opcode_offset
                    .checked_add(1)
                    .ok_or_else(|| anyhow!("jump base offset overflow"))?;
                let target = base
                    .checked_add(usize::from(*distance))
                    .ok_or_else(|| anyhow!("forward jump target overflow"))?;
                Ok(Some(target))
            }
            Self::JmpFl { distance } => {
                let base = opcode_offset
                    .checked_add(1)
                    .ok_or_else(|| anyhow!("jump base offset overflow"))?;
                let target = base
                    .checked_add(usize::from(*distance))
                    .ok_or_else(|| anyhow!("forward jump target overflow"))?;
                Ok(Some(target))
            }
            // Backward jumps: target is opcode_offset - distance.
            Self::JmpB { distance } => {
                let target = opcode_offset
                    .checked_sub(usize::from(*distance))
                    .ok_or_else(|| anyhow!("backward jump target underflow"))?;
                Ok(Some(target))
            }
            Self::JmpBl { distance } => {
                let target = opcode_offset
                    .checked_sub(usize::from(*distance))
                    .ok_or_else(|| anyhow!("backward jump target underflow"))?;
                Ok(Some(target))
            }
            // Short conditional jumps: the jump distance field is the last
            // byte of the opcode (1 byte), so the base is
            // opcode_offset + (opcode_size - 1).
            Self::IfUb { jump, .. }
            | Self::IfSw { jump, .. }
            | Self::IfUw { jump, .. }
            | Self::IfKey { jump, .. }
            | Self::IfKeyOn { jump, .. }
            | Self::IfKeyOff { jump, .. }
            | Self::IfPrTyQ { jump, .. }
            | Self::IfMemBq { jump, .. } => {
                let delta = opcode_size
                    .checked_sub(1)
                    .ok_or_else(|| anyhow!("short conditional opcode has invalid size"))?;
                let base = opcode_offset
                    .checked_add(delta)
                    .ok_or_else(|| anyhow!("short conditional jump base overflow"))?;
                let target = base
                    .checked_add(usize::from(*jump))
                    .ok_or_else(|| anyhow!("short conditional jump target overflow"))?;
                Ok(Some(target))
            }
            // Long conditional jumps: the jump distance field is a 2-byte
            // little-endian u16 at the end, so the base is
            // opcode_offset + (opcode_size - 2).
            Self::IfUbL { jump, .. } | Self::IfSwL { jump, .. } | Self::IfUwL { jump, .. } => {
                let delta = opcode_size
                    .checked_sub(2)
                    .ok_or_else(|| anyhow!("long conditional opcode has invalid size"))?;
                let base = opcode_offset
                    .checked_add(delta)
                    .ok_or_else(|| anyhow!("long conditional jump base overflow"))?;
                let target = base
                    .checked_add(usize::from(*jump))
                    .ok_or_else(|| anyhow!("long conditional jump target overflow"))?;
                Ok(Some(target))
            }
            _ => Ok(None),
        }
    }

    /// Returns whether this opcode yields execution after it runs.
    ///
    /// This method covers opcodes with unconditional yield behavior.
    /// Opcodes with runtime-dependent control flow (for example IF-family and
    /// request variants that only block in some cases) are handled by execution
    /// logic at runtime.
    pub fn yields(&self) -> bool {
        matches!(
            self,
            Self::Ret {}
                | Self::JmpB { .. }
                | Self::JmpBl { .. }
                | Self::Wait { .. }
                | Self::Move { .. }
                | Self::CMove { .. }
                | Self::FMove { .. }
                | Self::PMovA { .. }
                | Self::Anime1 { .. }
                | Self::Message { .. }
                | Self::Tutor { .. }
                | Self::Ask { .. }
                | Self::MapJump { .. }
                | Self::Battle { .. }
                | Self::Jump { .. }
                | Self::GameOver {}
                | Self::MovA { .. }
                | Self::ScrlW {}
                | Self::KawaiWait {}
                | Self::AnimW {}
                | Self::TurnW {}
                | Self::OfstW {}
                | Self::PMvie { .. }
                | Self::Movie {}
                | Self::DfAnm { .. }
                | Self::Dir { .. }
                | Self::DirA { .. }
                | Self::PDirA { .. }
        )
    }
}
