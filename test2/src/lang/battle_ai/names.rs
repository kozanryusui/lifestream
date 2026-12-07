//! Names battle AI memory by VM bit address and width.
//!
//! Built-in names come from `doc/languages/BATTLE_AI_REFERENCE.md`. Owners
//! declare other memory in `definitions.aiasm`; the decompiler writes
//! generated names for memory without a name:
//!
//! | Bit addresses | Area | Generated name |
//! | --- | --- | --- |
//! | `0x0000` to `0x03FF` | `local[byte]` | `local_8`, `local_8w`, `local_8d`, `local_9_bit0` |
//! | `0x2000` to `0x3FFF` | `battle[byte]` | `battle_3`, `battle_3_bit1` |
//! | `0x4000` and up | `status[offset]`, per actor | `status_16`, `status_34_bit0` (hexadecimal offset) |
//!
//! The suffix gives the width: none for `u8`, `w` for `u16`, `d` for `u32`.

use crate::diagnostic::{Code, Diagnostic};
use crate::memory::SavedNames;
use crate::syntax::declaration::{Declaration, Place};

use lifestream_vm_battle::instruction::ValueWidth;
use std::collections::HashMap;
use std::path::Path;

/// Lists the battle fields by bit address, width, and name.
const BATTLE_FIELDS: [(u16, Width, &str); 25] = [
    (0x2000, Width::U8, "command"),
    (0x2008, Width::U8, "command_argument"),
    (0x2010, Width::U8, "transfer_byte"),
    (0x2020, Width::U8, "formation_layout"),
    (0x2038, Width::U8, "vincent_form"),
    (0x2040, Width::U16, "empty_mask"),
    (0x2050, Width::U16, "active"),
    (0x2060, Width::U16, "self"),
    (0x2070, Width::U16, "targets"),
    (0x2080, Width::U16, "allies"),
    (0x2090, Width::U16, "dead_opponents"),
    (0x20A0, Width::U16, "opponents"),
    (0x20B0, Width::U16, "dead_allies"),
    (0x20C0, Width::U16, "party_side"),
    (0x20D0, Width::U16, "enemy_side"),
    (0x20E0, Width::U16, "targetable"),
    (0x2110, Width::U16, "battle_flags"),
    (0x2120, Width::U16, "attack_elements"),
    (0x2140, Width::U16, "battle_id"),
    (0x2150, Width::U16, "attack_id"),
    (0x2160, Width::U16, "setup_flags"),
    (0x2170, Width::U16, "action_flags"),
    (0x2180, Width::U16, "stage_parameter"),
    (0x21A0, Width::U16, "text_parameter"),
    (0x21C0, Width::U32, "gil"),
];

/// Lists the status fields by byte offset, width, and name.
const STATUS_FIELDS: [(u16, Width, &str); 39] = [
    (0x00, Width::U32, "status"),
    (0x04, Width::U32, "flags"),
    (0x08, Width::U8, "character"),
    (0x09, Width::U8, "level"),
    (0x0B, Width::U8, "element_response"),
    (0x0C, Width::U8, "ordinal"),
    (0x0D, Width::U8, "strength"),
    (0x0E, Width::U8, "magic"),
    (0x0F, Width::U8, "evasion"),
    (0x10, Width::U8, "idle_pose"),
    (0x11, Width::U8, "hurt_action"),
    (0x12, Width::U8, "back_damage"),
    (0x13, Width::U8, "size"),
    (0x14, Width::U8, "dexterity"),
    (0x15, Width::U8, "luck"),
    (0x17, Width::U8, "covered_ordinal"),
    (0x18, Width::U16, "last_targets"),
    (0x1A, Width::U16, "last_attacker"),
    (0x1C, Width::U16, "attacker_flag_clear"),
    (0x1E, Width::U16, "attacker_flag_set"),
    (0x20, Width::U16, "defense"),
    (0x22, Width::U16, "magic_defense"),
    (0x24, Width::U16, "enemy_id"),
    (0x26, Width::U16, "absorb_elements"),
    (0x28, Width::U16, "mp"),
    (0x2A, Width::U16, "max_mp"),
    (0x2C, Width::U32, "hp"),
    (0x30, Width::U32, "max_hp"),
    (0x34, Width::U32, "actor_scratch_flag"),
    (0x38, Width::U32, "actor_scratch_a"),
    (0x3C, Width::U32, "actor_scratch_b"),
    (0x40, Width::U32, "actor_scratch_c"),
    (0x44, Width::U32, "previous_status"),
    (0x4E, Width::U8, "row"),
    (0x4F, Width::U8, "model_point"),
    (0x56, Width::U8, "hit_reaction"),
    (0x58, Width::U32, "reward_gil"),
    (0x5C, Width::U32, "reward_exp"),
    (0x60, Width::U16, "actor_scratch_mask"),
];

/// Lists the status flags by bit of the `status` word.
pub const STATUS_FLAGS: [&str; 32] = [
    "death",
    "near_death",
    "sleep",
    "poison",
    "sadness",
    "fury",
    "confusion",
    "silence",
    "haste",
    "slow",
    "stop",
    "frog",
    "small",
    "numb",
    "petrify",
    "regen",
    "barrier",
    "magic_barrier",
    "reflect",
    "dual",
    "shield",
    "death_sentence",
    "manipulate",
    "berserk",
    "peerless",
    "paralysis",
    "darkness",
    "dual_drain",
    "death_force",
    "resist",
    "lucky_girl",
    "imprisoned",
];

/// Lists the action flags by bit of the `flags` word.
const ACTION_FLAGS: [&str; 15] = [
    "visible",
    "second_side",
    "stream_target",
    "target_enabled",
    "ai_turns",
    "defending",
    "back_row",
    "facing",
    "nullify_flag_clear",
    "nullify_flag_set",
    "free_actions",
    "covered",
    "death_immune",
    "death_handled",
    "untouchable",
];

/// First bit address of the battle area.
const BATTLE_BASE: u16 = 0x2000;

/// First bit address of the status area.
const STATUS_BASE: u16 = 0x4000;

/// Number of bytes of each area: `local`, `battle`, and `status`.
const AREA_BYTES: [(&str, u16, u16); 3] = [
    ("local", 0, 128),
    ("battle", BATTLE_BASE, 1024),
    ("status", STATUS_BASE, 104),
];

/// Lists the memory widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Width {
    /// Width code 0: a bit, as `0` or `1`.
    Bit,
    /// Width code 1: a byte.
    U8,
    /// Width code 2: a little-endian word.
    U16,
    /// Width code 3: a 32-bit value, read and written as its low 24 bits.
    U32,
}

impl Width {
    /// Returns the width code of the native operands.
    pub fn code(&self) -> u8 {
        match self {
            Self::Bit => 0,
            Self::U8 => 1,
            Self::U16 => 2,
            Self::U32 => 3,
        }
    }

    /// Returns the width of a width code, or `None` above 3.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Bit),
            1 => Some(Self::U8),
            2 => Some(Self::U16),
            3 => Some(Self::U32),
            _ => None,
        }
    }

    /// Returns the width of a decoded load.
    pub fn from_value_width(width: &ValueWidth) -> Self {
        match width {
            ValueWidth::Bit => Self::Bit,
            ValueWidth::Byte => Self::U8,
            ValueWidth::Word => Self::U16,
            ValueWidth::Dword => Self::U32,
        }
    }

    /// Returns the width of a load instruction.
    pub fn value_width(&self) -> ValueWidth {
        match self {
            Self::Bit => ValueWidth::Bit,
            Self::U8 => ValueWidth::Byte,
            Self::U16 => ValueWidth::Word,
            Self::U32 => ValueWidth::Dword,
        }
    }

    /// Returns the source type name.
    fn name(&self) -> &'static str {
        match self {
            Self::Bit => "bit",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
        }
    }

    /// Returns the suffix of generated names.
    fn suffix(&self) -> &'static str {
        match self {
            Self::U16 => "w",
            Self::U32 => "d",
            Self::Bit | Self::U8 => "",
        }
    }
}

/// Describes memory by width and VM bit address.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    /// Value width at the address: bit, byte, word or 32-bit value.
    pub width: Width,
    /// Bit address; byte-wide widths start at a multiple of 8.
    pub address: u16,
}

impl Location {
    /// Returns whether the location is a per-actor status field.
    pub fn is_status(&self) -> bool {
        self.address >= STATUS_BASE
    }

    /// Returns the generated name and its declaration line.
    ///
    /// Returns `None` for a byte-wide width at an address that is not a multiple of 8.
    pub fn generated(&self) -> Option<(String, String)> {
        let (area, base) = match self.address {
            0..BATTLE_BASE => ("local", 0),
            BATTLE_BASE..STATUS_BASE => ("battle", BATTLE_BASE),
            _ => ("status", STATUS_BASE),
        };
        let relative = self.address - base;
        let (byte, bit) = (relative / 8, relative % 8);
        if self.width != Width::Bit && bit != 0 {
            return None;
        }
        Some(match (area, &self.width) {
            ("status", Width::Bit) => {
                let name = format!("status_{byte:02x}_bit{bit}");
                let line = format!(".status {name}: bit at status[{byte:#04x}] bit {bit}");
                (name, line)
            }
            ("status", width) => {
                let name = format!("status_{byte:02x}{}", width.suffix());
                let line = format!(".status {name}: {} at status[{byte:#04x}]", width.name());
                (name, line)
            }
            (area, Width::Bit) => {
                let name = format!("{area}_{byte}_bit{bit}");
                let line = format!(".flag {name} at {area}[{byte}] bit {bit}");
                (name, line)
            }
            (area, width) => {
                let name = format!("{area}_{byte}{}", width.suffix());
                let line = format!(".var {name}: {} at {area}[{byte}]", width.name());
                (name, line)
            }
        })
    }
}

/// Describes what a name stands for.
#[derive(Clone, Debug)]
pub enum Symbol {
    /// Battle AI memory; a status location is read through a mask.
    Memory(Location),
    /// Value of a `.const` declaration.
    Constant(i64),
}

/// Holds the names of the memory and constants that an owner's scripts can use.
pub struct Names {
    /// Symbols by name.
    by_name: HashMap<String, Symbol>,
    /// Names by location, for the decompiler.
    by_location: HashMap<Location, String>,
    /// Saved memory that the owner declares.
    pub saved: SavedNames,
}

impl Names {
    /// Returns the built-in names.
    pub fn builtin() -> Self {
        let mut names = Self {
            by_name: HashMap::new(),
            by_location: HashMap::new(),
            saved: SavedNames::default(),
        };
        for (address, width, name) in BATTLE_FIELDS {
            names.insert(name, Location { width, address });
        }
        for (offset, width, name) in STATUS_FIELDS {
            let address = STATUS_BASE + offset * 8;
            names.insert(name, Location { width, address });
        }
        for (bit, name) in STATUS_FLAGS.iter().chain(ACTION_FLAGS.iter()).enumerate() {
            let address = STATUS_BASE + bit as u16;
            names.insert(
                name,
                Location {
                    width: Width::Bit,
                    address,
                },
            );
        }
        names
    }

    /// Adds a built-in, declared, or generated memory name.
    pub(super) fn insert(&mut self, name: &str, location: Location) {
        self.by_location
            .entry(location.clone())
            .or_insert_with(|| name.to_string());
        self.by_name
            .insert(name.to_string(), Symbol::Memory(location));
    }

    /// Returns the symbol of a name.
    pub fn resolve(&self, name: &str) -> Option<&Symbol> {
        self.by_name.get(name)
    }

    /// Returns the name of a location, if it has one.
    pub fn name_of(&self, location: &Location) -> Option<&str> {
        self.by_location.get(location).map(String::as_str)
    }

    /// Adds a declaration of `definitions.aiasm`.
    ///
    /// Saved memory goes to [`Names::saved`]; `catalog` holds the saved names
    /// of the catalog, which owner declarations cannot reuse.
    pub fn declare(
        &mut self,
        declaration: &Declaration,
        path: &Path,
        catalog: &SavedNames,
    ) -> Result<(), Diagnostic> {
        let error = |code: Code, message: String| {
            Diagnostic::error(code, declaration.span.clone(), message)
        };
        if self.by_name.contains_key(&declaration.name) {
            return Err(error(
                Code::Name,
                format!("`{}` is already a name", declaration.name),
            ));
        }
        if self.saved.add(declaration, path, Some(catalog))? {
            return Ok(());
        }
        let location = match declaration.keyword.as_str() {
            "const" => {
                let value = declaration.value.unwrap_or(0);
                self.by_name
                    .insert(declaration.name.clone(), Symbol::Constant(value));
                return Ok(());
            }
            "var" | "status" => {
                let width =
                    match declaration.width.as_deref() {
                        Some("bit") if declaration.keyword == "status" => Width::Bit,
                        Some("u8") => Width::U8,
                        Some("u16") => Width::U16,
                        Some("u32") => Width::U32,
                        _ => return Err(error(
                            Code::Memory,
                            match declaration.keyword.as_str() {
                                "var" => {
                                    "a `.var` is `u8`, `u16`, or `u32`; declare bits with `.flag`"
                                }
                                _ => "a `.status` is `bit`, `u8`, `u16`, or `u32`",
                            }
                            .to_string(),
                        )),
                    };
                let Some(Place::Indexed { area, index }) = &declaration.place else {
                    return Err(error(
                        Code::Memory,
                        "expected a location such as `local[8]`".to_string(),
                    ));
                };
                let allowed: &[&str] = match declaration.keyword.as_str() {
                    "var" => &["local", "battle"],
                    _ => &["status"],
                };
                if !allowed.contains(&area.as_str()) {
                    return Err(error(
                        Code::Memory,
                        format!("`.{}` cannot be at `{area}`", declaration.keyword),
                    ));
                }
                let mut address = byte_address(area, *index).ok_or_else(|| {
                    error(
                        Code::Memory,
                        format!("`{area}[{index}]` is outside the area"),
                    )
                })?;
                match (&width, declaration.bit) {
                    (Width::Bit, Some(bit @ 0..=7)) => address += bit as u16,
                    (Width::Bit, _) => {
                        return Err(error(
                            Code::Memory,
                            "a status bit needs `bit` 0 to 7".to_string(),
                        ))
                    }
                    (_, Some(_)) => {
                        return Err(error(
                            Code::Memory,
                            "only `bit` fields have `bit`".to_string(),
                        ))
                    }
                    _ => {}
                }
                Location { width, address }
            }
            "flag" => {
                let bit = declaration
                    .bit
                    .filter(|bit| (0..8).contains(bit))
                    .ok_or_else(|| error(Code::Memory, "a flag needs `bit` 0 to 7".to_string()))?
                    as u16;
                let address = match &declaration.place {
                    Some(Place::Indexed { area, index }) if area == "local" || area == "battle" => {
                        byte_address(area, *index).ok_or_else(|| {
                            error(
                                Code::Memory,
                                format!("`{area}[{index}]` is outside the area"),
                            )
                        })?
                    }
                    Some(Place::Name(name)) => match self.by_name.get(name) {
                        Some(Symbol::Memory(location))
                            if location.width != Width::Bit && !location.is_status() =>
                        {
                            location.address
                        }
                        _ => {
                            return Err(error(
                                Code::Name,
                                format!("`{name}` is not a `local` or `battle` variable"),
                            ))
                        }
                    },
                    _ => {
                        return Err(error(
                            Code::Memory,
                            "a flag is at `local[N]`, `battle[N]`, a saved byte, or a variable"
                                .to_string(),
                        ))
                    }
                };
                Location {
                    width: Width::Bit,
                    address: address + bit,
                }
            }
            other => {
                return Err(error(
                    Code::Syntax,
                    format!("battle AI has no declaration `.{other}`"),
                ))
            }
        };
        self.insert(&declaration.name, location);
        Ok(())
    }
}

/// Returns the bit address of byte `index` of an area, or `None` outside the area.
fn byte_address(area: &str, index: i64) -> Option<u16> {
    let (_, base, bytes) = AREA_BYTES.iter().find(|(name, _, _)| *name == area)?;
    let index = u16::try_from(index).ok().filter(|index| index < bytes)?;
    Some(base + index * 8)
}
