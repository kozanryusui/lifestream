//! Shared kernel1 data types and bitflag helpers.
//!
//! This module defines parser-specific enums and bitflag types and consumes
//! canonical game-domain values that appear across KERNEL.BIN sections:
//!
//! - [`Element`] — canonical elemental and physical damage values
//! - [`StatusEffect`] — the 32 status conditions (Poison, Haste, Berserk, etc.)
//! - [`EquipFlags`] — per-character equipment eligibility
//! - [`MateriaSlotType`] — materia slot layout on weapons/armor
//! - [`TargetFlags`] — targeting rules for actions
//! - [`SpecialAttackType`] — modifier flags on attacks (drain, reflect, etc.)
//! - [`ReductionType`] — elemental resistance behavior (absorb, nullify, halve)
//! - [`GrowthRate`] — materia AP growth multipliers
//! - Various bitflag wrapper structs that parse packed `u16`/`u32` fields
//!   into vectors of the above enums
use crate::battle::action::ConditionDisplay;
/// Modifiers enabled by cleared action flag bits.
pub use crate::battle::action::Modifier as SpecialAttackType;
pub use crate::Element;
use crate::{CharacterId, StatusEffect};
use binrw::{parser, BinRead, BinResult};

#[derive(BinRead, Debug)]
/// Additional effect descriptor referenced by attacks and items.
pub struct AdditionalEffectRecord {
    /// Record selector from 0x00 through 0x23, 0xff for none, or an unknown mod value.
    pub(super) id: u8,
}

#[derive(BinRead, Debug)]
#[br(repr = u8)]
/// Condition sub-menu used by certain actions.
pub enum ConditionMenu {
    /// Selector 0: party HP.
    PartyHP = 0,
    /// Selector 1: party MP.
    PartyMP = 1,
    /// Selector 2: party statuses.
    PartyStatus = 2,
    /// Selector 0xff: no sub-menu.
    None = 0xFF,
}

impl ConditionMenu {
    /// Returns the party resource the sub-menu lists, absent for selector 0xff.
    pub(super) fn display(&self) -> Option<ConditionDisplay> {
        match self {
            Self::PartyHP => Some(ConditionDisplay::Hp),
            Self::PartyMP => Some(ConditionDisplay::Mp),
            Self::PartyStatus => Some(ConditionDisplay::Status),
            Self::None => None,
        }
    }
}

#[derive(BinRead, Debug)]
/// Damage formula identifier used by attacks.
pub struct DamageCalculation {
    /// Record selector combining accuracy/statistic category and formula index.
    pub(super) id: u8,
}

#[derive(BinRead, Debug)]
/// Bitfield-decoded element list in ascending raw bit order.
pub struct ElementFlags {
    #[br(parse_with = parse_element_flags)]
    flags: Vec<Element>,
}

impl ElementFlags {
    /// Returns the elements represented by the bitfield.
    pub(super) fn iter(&self) -> impl Iterator<Item = &Element> {
        self.flags.iter()
    }
}

#[parser(reader)]
fn parse_element_flags() -> BinResult<Vec<Element>> {
    let mut buf = [0u8; 2];
    reader.read_exact(&mut buf)?;
    let flags = u16::from_le_bytes(buf);

    let mut elements = Vec::<Element>::new();
    for i in 0..16 {
        if flags & (1 << i) != 0 {
            let Some(element) = Element::from_raw(i) else {
                return Err(binrw::Error::AssertFail {
                    pos: reader.stream_position()?.saturating_sub(2),
                    message: format!("invalid element bit index: {i:#04x}"),
                });
            };
            elements.push(element);
        }
    }

    Ok(elements)
}

#[derive(BinRead, Clone, Copy, Debug, Eq, PartialEq)]
#[br(repr = u8)]
/// Materia growth rate values.
pub enum GrowthRate {
    /// Value `0`: equipped materia gains no AP.
    None = 0,
    /// Value `1`: equipped materia gains the awarded AP.
    Normal = 1,
    /// Value `2`: equipped materia gains twice the awarded AP.
    Double = 2,
    /// Value `3`: equipped materia gains three times the awarded AP.
    Triple = 3,
    /// Value `4`: equipped materia gains four times the awarded AP.
    ///
    /// The game data does not use it; Lifestream's extended equipment does.
    Quadruple = 4,
}

#[derive(BinRead, Debug)]
/// Bitflag wrapper describing which characters can equip an item.
pub struct EquipFlags {
    /// Character mask; bit `n` allows character id `n` for ids 0 through 10.
    flags: u16,
}

impl EquipFlags {
    /// Returns whether the character is included in the equipment mask.
    pub(super) fn contains(&self, character: &CharacterId) -> bool {
        let index = u32::from(character.to_raw());
        if index > 10 {
            return false;
        }
        match 1_u16.checked_shl(index) {
            Some(mask) => self.flags & mask != 0,
            None => false,
        }
    }
}

#[derive(BinRead, Debug, Clone, Copy, PartialEq, Eq)]
#[br(repr = u8)]
/// Materia slot layout values for equipment.
pub enum MateriaSlotType {
    None = 0,
    EmptyUnlinked = 1,
    EmptyLeftLinked = 2,
    EmptyRightLinked = 3,
    Unlinked = 5,
    LeftLinked = 6,
    RightLinked = 7,
}

#[derive(BinRead, Clone, Copy, Debug)]
#[br(repr = u8)]
/// Elemental reduction behavior.
pub enum ReductionType {
    Absorb = 0,
    Nullify = 1,
    Halve = 2,
    Normal = 0xFF,
}

impl ReductionType {
    /// Converts a raw byte into a reduction type.
    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Absorb,
            1 => Self::Nullify,
            2 => Self::Halve,
            0xFF => Self::Normal,
            _ => Self::Normal,
        }
    }
}

#[derive(BinRead, Debug, Clone, Copy, PartialEq, Eq)]
#[br(repr = u8)]
/// Item usage restrictions.
pub enum Restrictions {
    /// Can be sold
    Sellable = 0,
    /// Can be used as an item in battle
    UsableBattle = 1,
    /// Can be used outside battle from the menu
    UsableWorld = 2,
    /// Can be thrown in battle
    Throwable = 3,
}

#[derive(BinRead, Debug)]
/// Bitflag wrapper for item restrictions.
pub struct RestrictionFlags {
    #[br(parse_with = parse_restriction_flags)]
    flags: Vec<Restrictions>,
}

impl RestrictionFlags {
    /// Returns whether the kernel permits the requested item operation.
    pub fn permits(&self, operation: &Restrictions) -> bool {
        self.flags.contains(operation)
    }

    /// Returns whether the restriction bits permit selling the object.
    pub(super) fn is_sellable(&self) -> bool {
        self.flags
            .iter()
            .any(|restriction| matches!(restriction, Restrictions::Sellable))
    }
}

impl GrowthRate {
    /// Returns the serialized materia growth identifier.
    pub fn as_u8(&self) -> u8 {
        match self {
            Self::None => 0,
            Self::Normal => 1,
            Self::Double => 2,
            Self::Triple => 3,
            Self::Quadruple => 4,
        }
    }
}

impl MateriaSlotType {
    /// Returns the serialized materia slot identifier.
    pub fn as_u8(&self) -> u8 {
        match self {
            Self::None => 0,
            Self::EmptyUnlinked => 1,
            Self::EmptyLeftLinked => 2,
            Self::EmptyRightLinked => 3,
            Self::Unlinked => 5,
            Self::LeftLinked => 6,
            Self::RightLinked => 7,
        }
    }
}

#[parser(reader)]
fn parse_restriction_flags() -> BinResult<Vec<Restrictions>> {
    let mut buf = [0u8; 2];
    reader.read_exact(&mut buf)?;
    let flags = u16::from_le_bytes(buf);

    let mut restrictions = Vec::<Restrictions>::new();
    for i in 0..4 {
        if flags & (1 << i) == 0 {
            let tmp = [i; 1];
            restrictions.push(Restrictions::read_le(&mut std::io::Cursor::new(&tmp))?);
        }
    }
    Ok(restrictions)
}

#[derive(BinRead, Debug)]
/// Bitflag wrapper for special attack modifiers.
pub struct SpecialAttackFlags {
    /// Record action bits, including unnamed bits retained for script visibility.
    pub(super) raw: u16,
    /// Record modifiers in ascending action-bit order.
    #[br(parse_with = parse_special_attack_flags, args(raw))]
    pub(super) flags: Vec<SpecialAttackType>,
}

/// Projects cleared action bits into their named modifier identities.
#[parser]
fn parse_special_attack_flags(flags: u16) -> BinResult<Vec<SpecialAttackType>> {
    let mut types = Vec::<SpecialAttackType>::new();
    for i in 0..14 {
        if flags & (1 << i) == 0 {
            let tmp = [i; 1];
            types.push(SpecialAttackType::read_le(&mut std::io::Cursor::new(&tmp))?);
        }
    }
    Ok(types)
}

#[derive(BinRead, Debug)]
/// Status change descriptor embedded in attack data.
pub struct StatusChange {
    /// Record mutation category in the high two bits and probability units in the low six.
    pub(super) flags: u8,
}

#[derive(BinRead, Debug)]
/// Bitflag wrapper for status effect lists.
pub struct StatusEffectFlags {
    /// Record statuses in ascending status-bit order.
    #[br(parse_with = parse_status_effect_flags)]
    pub(super) flags: Vec<StatusEffect>,
}

impl StatusEffectFlags {
    /// Returns the status effects represented by the bitfield.
    pub(super) fn iter(&self) -> impl Iterator<Item = &StatusEffect> {
        self.flags.iter()
    }
}

#[parser(reader)]
fn parse_status_effect_flags() -> BinResult<Vec<StatusEffect>> {
    let mut buf = [0u8; 4];
    reader.read_exact(&mut buf)?;
    let flags = u32::from_le_bytes(buf);

    let mut effects = Vec::<StatusEffect>::new();
    for i in 0..32 {
        if flags & (1 << i) != 0 {
            let tmp = [i; 1];
            effects.push(StatusEffect::read_le(&mut std::io::Cursor::new(&tmp))?);
        }
    }

    Ok(effects)
}

#[derive(BinRead, Debug)]
/// Targeting rules for an action or item.
pub struct TargetFlags {
    /// Record targeting bits consumed by recipient-policy projection; commands use `0xff` for none.
    pub(crate) flag_byte: u8,
    #[br(calc = flag_byte & 0x01 != 0)]
    /// Player can select influence target selection
    pub selection_enabled: bool,
    #[br(calc = flag_byte & 0x02 != 0)]
    /// Enemies are selected by default
    pub select_enemies: bool,
    #[br(calc = flag_byte & 0x04 != 0)]
    /// Entire row will be selected by default
    pub select_row: bool,
    #[br(calc = flag_byte & 0x08 != 0)]
    /// Selection can be changed between single target and multiple targets
    pub can_toggle_single_multi: bool,
    #[br(calc = flag_byte & 0x10 != 0)]
    /// Cannot change selection from enemies or allies to the opposing side
    pub forced_side: bool,
    #[br(calc = flag_byte & 0x20 != 0)]
    /// The command is restricted to short range
    pub short_range: bool,
    #[br(calc = flag_byte & 0x40 != 0)]
    /// Everyone is selected
    pub select_all: bool,
    #[br(calc = flag_byte & 0x80 != 0)]
    /// Random target will be chosen from selection
    pub random: bool,
}
