//! Selects materia labels by element, statistic and independent materia.
//!
//! The party and shop screens draw the same label families from their own
//! text tables, so the selection takes the table as a parameter.

use lifestream_formats::{Element, Stat};
use lifestream_localization::game::{ElementNames, IndependentEffects, MateriaStats};

/// Returns the displayed label of a materia element, or `None` for elements without a label.
pub(crate) fn element_label(text: &ElementNames, element: &Element) -> Option<&'static str> {
    match element {
        Element::Fire => Some(text.fire),
        Element::Ice => Some(text.ice),
        Element::Lightning => Some(text.lightning),
        Element::Earth => Some(text.earth),
        Element::Poison => Some(text.poison),
        Element::Gravity => Some(text.gravity),
        Element::Water => Some(text.water),
        Element::Wind => Some(text.wind),
        Element::Holy => Some(text.holy),
        Element::Restore
        | Element::Cut
        | Element::Hit
        | Element::Punch
        | Element::Shoot
        | Element::Shout
        | Element::Hidden
        | Element::None => None,
    }
}

/// Returns the displayed label of an equipment statistic, or `None` for statistics without a label.
pub(crate) fn stat_label(text: &MateriaStats, stat: &Stat) -> Option<&'static str> {
    match stat {
        Stat::Strength => Some(text.strength),
        Stat::Vitality => Some(text.vitality),
        Stat::Magic => Some(text.magic),
        Stat::Spirit => Some(text.spirit),
        Stat::Dexterity => Some(text.dexterity),
        Stat::Luck => Some(text.luck),
        Stat::MaxHp => Some(text.max_hp),
        Stat::MaxMp => Some(text.max_mp),
        Stat::Attack | Stat::Defense => None,
    }
}

/// Returns the effect label of independent materia `id`, or `None` above identifier `0x10`.
pub(crate) fn independent_label(text: &IndependentEffects, id: u8) -> Option<&'static str> {
    match id {
        0x00 => Some(text.max_mp_up),
        0x01 => Some(text.max_hp_up),
        0x02 => Some(text.dexterity),
        0x03 => Some(text.magic),
        0x04 => Some(text.luck),
        0x05 => Some(text.exp_up),
        0x06 => Some(text.gil_up),
        0x07 => Some(text.encounter_down),
        0x08 => Some(text.encounter_up),
        0x09 => Some(text.meet_chocobos),
        0x0A => Some(text.pre_emptive),
        0x0B => Some(text.long_range),
        0x0C => Some(text.attack_all),
        0x0D => Some(text.counter_attack),
        0x0E => Some(text.attack_all_hits),
        0x0F => Some(text.continuous_attack),
        0x10 => Some(text.cover),
        _ => None,
    }
}
