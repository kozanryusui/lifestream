//! Materia section parsing for KERNEL.BIN.

use crate::{
    Command, MagicId, MateriaAbility, MateriaCategory, Stat, StatChange, StatusEffect, SummonId,
};
use binrw::{parser, BinRead, BinResult};
use log::warn;
use std::io::{Read, Seek};

use super::types::{Element, ReductionType, StatusEffectFlags};
use super::MATERIA_COUNT;

#[derive(BinRead, Debug)]
/// Materia record with AP, stat, and effect data.
pub struct Materia {
    #[br(map = |v: [u16; 4]| v.into_iter().take_while(|x| *x != 0xFFFF).map(|x| (x as u64) * 100).collect())]
    ap_levels_cost: Vec<u64>,
    #[br(parse_with = parse_stat_effects)]
    stat_effects: Vec<MateriaEffect>,
    #[br(parse_with = parse_status_24)]
    status_effects: StatusEffectFlags,
    #[br(parse_with = parse_element)]
    element: Element,
    #[br(parse_with = parse_materia_properties, args(ap_levels_cost.len()))]
    // The second parameter defines the materia's effect for each materia level.
    // The third parameter is set for type 6, whose commands accept linked support materia.
    properties: (MateriaCategory, Vec<MateriaEffect>, bool),
}

/// Parses a scalar element identifier into the canonical domain enum.
#[parser(reader)]
fn parse_element() -> BinResult<Element> {
    let position = reader.stream_position()?;
    let raw = u8::read_le(reader)?;
    Element::from_raw(raw).ok_or_else(|| binrw::Error::AssertFail {
        pos: position,
        message: format!("invalid materia element: {raw:#04x}"),
    })
}

impl Materia {
    /// Resolves status affinities granted when paired with Added Effect.
    pub fn linked_status_effects(&self) -> Vec<StatusEffect> {
        self.status_effects.iter().cloned().collect()
    }

    /// Returns cumulative level thresholds in normal AP units.
    pub fn ap_levels(&self) -> &[u64] {
        &self.ap_levels_cost
    }

    /// Returns the materia element.
    pub fn element(&self) -> &Element {
        &self.element
    }

    /// Returns the materia category.
    pub fn category(&self) -> &MateriaCategory {
        &self.properties.0
    }

    /// Returns whether linked support materia apply to the commands this materia grants.
    ///
    /// Only type 6 (Steal, Sense, Coin, Throw, Morph, Deathblow, Manipulate and
    /// Mime) accepts them. Slash-All, 2x-Cut, the W- commands and Enemy Skill
    /// ignore linked HP Absorb, MP Absorb, Steal as Well and Added Cut.
    pub fn commands_accept_support(&self) -> bool {
        self.properties.2
    }

    /// Returns the semantic equipment-stat changes applied by the materia.
    pub fn stat_changes(&self) -> Vec<StatChange> {
        self.stat_effects
            .iter()
            .filter_map(|effect| match effect {
                MateriaEffect::StatChange(change) => Some(change.clone()),
                _ => None,
            })
            .collect()
    }

    /// Returns the materia's abilities.
    pub fn abilities(&self) -> Vec<MateriaAbility> {
        self.properties
            .1
            .iter()
            .filter_map(|effect| match effect {
                MateriaEffect::Ability(ability) => Some(ability.clone()),
                _ => None,
            })
            .collect()
    }

    /// Returns the effect available at each materia level.
    pub fn level_effects(&self) -> &[MateriaEffect] {
        &self.properties.1
    }
}

/// Reads the materia table and resolves order-dependent character effects.
pub(super) fn read_materia_table<R: Read + Seek>(
    reader: &mut R,
) -> BinResult<[Materia; MATERIA_COUNT]> {
    let mut materias = <[Materia; MATERIA_COUNT]>::read_le(reader)?;
    // Enemy Away and Enemy Lure share the same serialized subtype. Table order
    // distinguishes the second occurrence as Enemy Lure.
    let mut away_found = false;
    for materia in materias.iter_mut() {
        let (_, effects, _) = &mut materia.properties;
        if away_found {
            for effect in effects.iter_mut() {
                if let MateriaEffect::EnableCharacterEffect(CharacterEffect::EnemyAway(rate)) =
                    effect
                {
                    *effect =
                        MateriaEffect::EnableCharacterEffect(CharacterEffect::EnemyLure(*rate));
                }
            }
        }
        for effect in effects.iter_mut() {
            if let MateriaEffect::EnableCharacterEffect(CharacterEffect::EnemyAway(_)) = effect {
                away_found = true;
            }
        }
    }

    Ok(materias)
}

#[parser(reader)]
fn parse_stat_effects() -> BinResult<Vec<MateriaEffect>> {
    let mut index = [0u8; 1];
    reader.read_exact(&mut index)?;

    let effects = match index[0] {
        0x1 => vec![
            stat_value(Stat::Strength, -2),
            stat_value(Stat::Vitality, -1),
            stat_value(Stat::Magic, 2),
            stat_value(Stat::Spirit, 1),
            stat_percentage(Stat::MaxHp, -5),
            stat_percentage(Stat::MaxMp, 5),
        ],
        0x2 => vec![
            stat_value(Stat::Strength, -4),
            stat_value(Stat::Vitality, -2),
            stat_value(Stat::Magic, 4),
            stat_value(Stat::Spirit, 2),
            stat_percentage(Stat::MaxHp, -10),
            stat_percentage(Stat::MaxMp, 10),
        ],
        0x3 => vec![stat_value(Stat::Dexterity, 2), stat_value(Stat::Luck, -2)],
        0x4 => vec![
            stat_value(Stat::Strength, -1),
            stat_value(Stat::Vitality, -1),
            stat_value(Stat::Magic, 1),
            stat_value(Stat::Spirit, 1),
        ],
        0x5 => vec![
            stat_value(Stat::Strength, 1),
            stat_value(Stat::Vitality, 1),
            stat_value(Stat::Magic, -1),
            stat_value(Stat::Spirit, -1),
        ],
        0x6 => vec![stat_value(Stat::Vitality, 1)],
        0x7 => vec![stat_value(Stat::Luck, 1)],
        0x8 => vec![stat_value(Stat::Luck, -1)],
        0x9 => vec![stat_value(Stat::Dexterity, -2)],
        0xA => vec![stat_value(Stat::Dexterity, 2)],
        0xB => vec![
            stat_value(Stat::Strength, -1),
            stat_value(Stat::Magic, 1),
            stat_percentage(Stat::MaxHp, -2),
            stat_percentage(Stat::MaxMp, 2),
        ],
        0xC => vec![
            stat_value(Stat::Magic, 1),
            stat_percentage(Stat::MaxHp, -2),
            stat_percentage(Stat::MaxMp, 2),
        ],
        0xD => vec![
            stat_value(Stat::Magic, 1),
            stat_value(Stat::Spirit, 1),
            stat_percentage(Stat::MaxHp, -5),
            stat_percentage(Stat::MaxMp, 5),
        ],
        0xE => vec![
            stat_value(Stat::Magic, 2),
            stat_value(Stat::Spirit, 2),
            stat_percentage(Stat::MaxHp, -10),
            stat_percentage(Stat::MaxMp, 10),
        ],
        0xF => vec![
            stat_value(Stat::Magic, 4),
            stat_value(Stat::Spirit, 4),
            stat_percentage(Stat::MaxHp, -10),
            stat_percentage(Stat::MaxMp, 15),
        ],
        0x10 => vec![
            stat_value(Stat::Magic, 8),
            stat_value(Stat::Spirit, 8),
            stat_percentage(Stat::MaxHp, -10),
            stat_percentage(Stat::MaxMp, 20),
        ],
        0x15 => vec![
            stat_value(Stat::Strength, 1),
            stat_value(Stat::Vitality, 2),
            stat_value(Stat::Magic, 4),
            stat_value(Stat::Spirit, 8),
            stat_value(Stat::Dexterity, 16),
            stat_value(Stat::Luck, 32),
            stat_percentage(Stat::MaxHp, 54),
            stat_percentage(Stat::MaxMp, 128),
        ],
        _ => Vec::new(),
    };

    Ok(effects)
}

/// Wraps a signed statistic value from the materia stat-effect table.
fn stat_value(stat: Stat, amount: i16) -> MateriaEffect {
    MateriaEffect::StatChange(StatChange::Value { stat, amount })
}

/// Wraps signed percentage points from the materia stat-effect table.
fn stat_percentage(stat: Stat, percentage: i16) -> MateriaEffect {
    MateriaEffect::StatChange(StatChange::Percentage { stat, percentage })
}

/// Converts a serialized magic identifier into a typed materia effect.
fn magic_ability(raw: u8) -> MateriaEffect {
    match MagicId::new(raw) {
        Some(id) => MateriaEffect::Ability(MateriaAbility::Magic(id)),
        None => MateriaEffect::None,
    }
}

/// Converts a serialized summon attack identifier into a typed materia effect.
///
/// Summon materia store the kernel attack identity `0x38..=0x47`; the summon
/// table index is that identity minus `0x38`.
fn summon_ability(raw: u8) -> MateriaEffect {
    match raw
        .checked_sub(0x38)
        .filter(|index| *index < 16)
        .and_then(SummonId::new)
    {
        Some(id) => MateriaEffect::Ability(MateriaAbility::Summon(id)),
        None => MateriaEffect::None,
    }
}

/// Converts a serialized command identifier into a typed materia effect.
fn command_ability(raw: u8) -> MateriaEffect {
    match Command::from_raw(raw) {
        Some(command) => MateriaEffect::Ability(MateriaAbility::Command(command)),
        None => MateriaEffect::None,
    }
}

#[parser(reader)]
fn parse_status_24() -> BinResult<StatusEffectFlags> {
    let mut buf = [0u8; 4];
    reader.read_exact(&mut buf[0..3])?;

    let mut cursor = std::io::Cursor::new(&buf);

    StatusEffectFlags::read_le(&mut cursor)
}

#[parser(reader)]
fn parse_materia_properties(
    ap_levels: usize,
) -> BinResult<(MateriaCategory, Vec<MateriaEffect>, bool)> {
    // buf[0] is the materia type.
    // buf[1..7] are the additional materia parameters.
    let mut buf = [0u8; 7];
    reader.read_exact(&mut buf)?;

    // Get materia type first
    let materia_type = match buf[0] & 0xF {
        0x0 | 0x1 | 0x4 | 0xD | 0xE | 0xF => MateriaCategory::Independent,
        0x2 | 0x3 | 0x6 | 0x7 | 0x8 => MateriaCategory::Command,
        0x5 => MateriaCategory::Support,
        0x9 | 0xA => MateriaCategory::Magic,
        0xB | 0xC => MateriaCategory::Summon,
        _ => MateriaCategory::Independent,
    };

    // 0xFF is generally used to indicate no effect or similar.
    // We remove such materia effects so that the upper layer does not have to handle magic numbers.
    let clip_0xff = |e: MateriaEffect, v: u8| if v == 0xFF { MateriaEffect::None } else { e };

    // Extract metaria effects.
    let materia_effect: Vec<MateriaEffect> = match buf[0] {
        0x0 => {
            match buf[1] {
                0xC => {
                    // Underwater. No additional parameters.
                    vec![MateriaEffect::EnableCharacterEffect(
                        CharacterEffect::Underwater,
                    )]
                }
                0x62 => {
                    // HP<->MP. No additional parameters.
                    vec![MateriaEffect::EnableCharacterEffect(
                        CharacterEffect::HPMPSwap,
                    )]
                }
                _ => {
                    warn!("Unknown materia properties: {:x?}", buf);
                    vec![MateriaEffect::None; 1 + ap_levels]
                }
            }
        }
        0x8 => {
            //Master Command. No additional parameters.
            vec![MateriaEffect::EnableCharacterEffect(
                CharacterEffect::MasterCommand,
            )]
        }
        0xA => {
            // Master Magic. No additional parameters.
            vec![MateriaEffect::EnableCharacterEffect(
                CharacterEffect::MasterMagic,
            )]
        }
        0xC => {
            // Master Summon. No additional parameters.
            vec![MateriaEffect::EnableCharacterEffect(
                CharacterEffect::MasterSummon,
            )]
        }
        0x3B => {
            // Summon. The additional parameter is the summon's kernel attack ID.
            vec![summon_ability(buf[1])]
        }
        0x12 => {
            // Replacement commands. Additional parameters define the command IDs for each materia level.
            buf[1..2 + ap_levels]
                .iter()
                .map(|&c| command_ability(c))
                .collect()
        }
        0x16 | 0x33 => {
            // Commands. Additional parameters define the command IDs for each materia level.
            buf[1..2 + ap_levels]
                .iter()
                .map(|&c| command_ability(c))
                .collect()
        }
        0x19 => {
            // Magic. Additional parameters define the magic IDs for each materia level.
            buf[1..2 + ap_levels]
                .iter()
                .map(|&c| magic_ability(c))
                .collect()
        }
        0x20 => {
            match buf[1] {
                (0..=9) => {
                    // Stat increases. Additional parameters define the stat type and the increase as a percentage.
                    let Some(stat) = Stat::from_raw(buf[1]) else {
                        return Err(binrw::Error::AssertFail {
                            pos: 0,
                            message: format!("invalid materia stat: {:#04x}", buf[1]),
                        });
                    };
                    buf[2..3 + ap_levels]
                        .iter()
                        .map(|&c| clip_0xff(stat_percentage(stat, i16::from(c)), c))
                        .collect()
                }
                0xb => {
                    // Cover. Additional parameters define the cover rate.
                    buf[2..3 + ap_levels]
                        .iter()
                        .map(|&c| {
                            clip_0xff(
                                MateriaEffect::EnableCharacterEffect(CharacterEffect::Cover(
                                    c as f64 / 100.0,
                                )),
                                c,
                            )
                        })
                        .collect()
                }
                0x53 => {
                    // Counter attack. Additional parameters define the counter attack rate.
                    buf[2..3 + ap_levels]
                        .iter()
                        .map(|&c| {
                            clip_0xff(
                                MateriaEffect::EnableCharacterEffect(
                                    CharacterEffect::CounterAttack(c as f64 / 100.0),
                                ),
                                c,
                            )
                        })
                        .collect()
                }
                _ => {
                    warn!("Unknown materia properties: {:x?}", buf);
                    vec![MateriaEffect::None; 1 + ap_levels]
                }
            }
        }
        0x25 | 0x35 => {
            // Support materia. Additional parameters define the support type and the value.
            buf[2..3 + ap_levels]
                .iter()
                .map(|&c| clip_0xff(MateriaEffect::Support(Support::from_u8(buf[1], c)), c))
                .collect()
        }
        0x21 => {
            // Preemptive attack. Additional parameters define the preemptive attack rate.
            buf[2..3 + ap_levels]
                .iter()
                .map(|&c| {
                    MateriaEffect::EnableCharacterEffect(CharacterEffect::PreemptiveAttack(
                        c as f64 / 256.0,
                    ))
                })
                .collect()
        }
        0x30 => {
            // Long range. No additional parameters.
            vec![MateriaEffect::EnableCharacterEffect(
                CharacterEffect::LongRange,
            )]
        }
        0x34 => {
            // Mega All. Additional parameters define number of uses per materia level.
            buf[2..3 + ap_levels]
                .iter()
                .map(|&c| {
                    clip_0xff(
                        MateriaEffect::EnableCharacterEffect(CharacterEffect::MegaAll(c)),
                        c,
                    )
                })
                .collect()
        }
        0x40 => {
            // Exp plus. Additional parameters define the increase.
            buf[2..3 + ap_levels]
                .iter()
                .map(|&c| {
                    clip_0xff(
                        MateriaEffect::EnableCharacterEffect(CharacterEffect::ExpPlus(
                            c as f64 / 16.0,
                        )),
                        c,
                    )
                })
                .collect()
        }
        0x41 => {
            match buf[1] {
                0x0 => {
                    // Gil plus. Additional parameters define the increase.
                    buf[2..3 + ap_levels]
                        .iter()
                        .map(|&c| {
                            clip_0xff(
                                MateriaEffect::EnableCharacterEffect(CharacterEffect::GilPlus(
                                    c as f64 / 16.0,
                                )),
                                c,
                            )
                        })
                        .collect()
                }
                0x1 => {
                    // Encounter chance modification. Additional parameters define the increase.
                    buf[2..3 + ap_levels]
                        .iter()
                        .map(|&c| {
                            clip_0xff(
                                MateriaEffect::EnableCharacterEffect(CharacterEffect::EnemyAway(
                                    c as f64 / 16.0,
                                )),
                                c,
                            )
                        })
                        .collect()
                }
                0x2 => {
                    // Chocobo encounters. Additional parameters define the encounter rate.
                    buf[2..3 + ap_levels]
                        .iter()
                        .map(|&c| {
                            clip_0xff(
                                MateriaEffect::EnableCharacterEffect(CharacterEffect::ChocoboLure(
                                    (c as f64 / 8.0 - 1.0) / 100.0,
                                )),
                                c,
                            )
                        })
                        .collect()
                }
                _ => {
                    warn!("Unknown materia properties: {:x?}", buf);
                    vec![MateriaEffect::None; 1 + ap_levels]
                }
            }
        }
        0x57 => {
            // Enemy skill. No additional parameters.
            vec![MateriaEffect::Ability(MateriaAbility::Command(
                Command::EnemySkill,
            ))]
        }
        _ => {
            warn!("Unknown materia properties: {:x?}", buf);
            vec![MateriaEffect::None; 1 + ap_levels]
        }
    };

    Ok((materia_type, materia_effect, buf[0] & 0xF == 0x6))
}

#[derive(Clone, Debug)]
/// Character-level effects granted by materia.
pub enum CharacterEffect {
    /// Chocobo lure. Encapsulates the enounter rate increase percentage.
    ChocoboLure(f64),
    /// Counter attack. Encapsulates the activation percentage.
    CounterAttack(f64),
    /// Cover. Encapsulates the activation percentage.
    Cover(f64),
    /// Exp plus. Encapsulates the modifier percentage.
    ExpPlus(f64),
    /// Gil plus. Encapsulates the modifier percentage.
    GilPlus(f64),
    /// Enemy away. Encapsulates the enounter rate decrease percentage.
    EnemyAway(f64),
    /// Enemy lure. Encapsulates the enounter rate increase percentage.
    EnemyLure(f64),
    /// Swap HP and MP values.
    HPMPSwap,
    /// Enable long range attacks.
    LongRange,
    /// Mega all. Encapsulates the number of uses.
    MegaAll(u8),
    /// Grants all command materia.
    MasterCommand,
    /// Grants all magic materia.
    MasterMagic,
    /// Grants all summon materia.
    MasterSummon,
    /// Preemptive attack. Encapsulates the increase percentage.
    PreemptiveAttack(f64),
    /// Enable underwater combat.
    Underwater,
}

#[derive(Clone, Debug)]
/// Support effects that modify linked materia.
pub enum Support {
    /// Added cut. Execute normal attack after supported materia is used.
    AddedCut,
    /// Added effect. 20% chance to inflict linked element on weapon. Immune to status on armor.
    AddedEffect,
    /// All. Encapsulates the number of uses.
    All(u8),
    /// Command counter. Encapsulates the activation percentage.
    CommandCounter(f64),
    /// Elemental. Encapsulates the reduction type for armor.
    Elemental(ReductionType),
    /// Final attack. Encapsulates the number of uses.
    FinalAttack(u8),
    /// HP absorb. Gain 1% of dealt damage as HP.
    HPAbsorb,
    /// Magic counter. Encapsulates the activation percentage.
    MagicCounter(f64),
    /// MP absorb. Gain 1% of dealt damage as MP.
    MPAbsorb,
    /// MP turbo. Encapsulates the MP and damage increase percentage.
    MPTurbo(f64),
    /// Quadra magic. Encapsulates the number of uses.
    QuadraMagic(u8),
    /// Sneak attack. Encapsulates the activation percentage.
    SneakAttack(f64),
    /// Steal as well. Performs steal on the targets of the supported materia.
    /// Steal as well. Performs steal on the targets of the supported materia.
    StealAsWell,
    /// No support effect.
    None,
}

impl Support {
    /// Maps materia IDs and parameters into support effects.
    pub fn from_u8(materia: u8, value: u8) -> Self {
        match materia {
            0x51 => Self::All(value),
            0x54 => Self::CommandCounter(value as f64 / 100.0),
            0x55 => Self::MagicCounter(value as f64 / 100.0),
            0x56 => Self::SneakAttack(value as f64 / 100.0),
            0x57 => Self::FinalAttack(value),
            0x58 => Self::MPTurbo(value as f64 / 100.0),
            0x59 => Self::MPAbsorb,
            0x5A => Self::HPAbsorb,
            0x5C => Self::AddedCut,
            0x5D => Self::StealAsWell,
            // The per-level bytes 00 01 02 count materia levels from zero: in armor,
            // level 1 halves, level 2 nullifies and level 3 or higher absorbs.
            0x5E => Self::Elemental(match value {
                0 => ReductionType::Halve,
                1 => ReductionType::Nullify,
                _ => ReductionType::Absorb,
            }),
            0x5F => Self::AddedEffect,
            0x63 => Self::QuadraMagic(value),
            // This actually exists...
            0xFF => Self::None,
            _ => Self::None,
            // _ => Self::None,
        }
    }
}

#[derive(Clone, Debug)]
/// Effects produced by materia at a given level.
pub enum MateriaEffect {
    /// Semantic character-stat change.
    StatChange(StatChange),
    /// Character effects.
    EnableCharacterEffect(CharacterEffect),
    /// Magic, summon, or command ability.
    Ability(MateriaAbility),
    /// Materia support effects.
    Support(Support),
    /// No effect.
    None,
}
