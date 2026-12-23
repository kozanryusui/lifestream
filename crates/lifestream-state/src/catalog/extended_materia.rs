//! Adds the Wind materia and its Aero spells to the catalog.
//!
//! The game data has no wind magic for the party. Lifestream gives the unused
//! materia slot [`WIND_MATERIA`] the Wind materia, which teaches the spells
//! of [`WIND_SPELLS`]: Aero, Aero2 and Aero3. Each spell is a copy of a Wind
//! enemy attack of the scene data with its own power and MP cost. They stay
//! above those of Fire, Ice and Lightning (power 8, 20 and 64 for 4, 22 and
//! 52 MP), because few enemies are weak against Wind:
//!
//! | Spell | Enemy attack | Power | MP | Enemy effect |
//! | --- | --- | --- | --- | --- |
//! | Aero | Flying Sickle (`0x1FC`) | 14 | 10 | `0x22` |
//! | Aero2 | Tornade Wave (`0x2FA`) | 28 | 38 | `0x67` |
//! | Aero3 | Aero3 (`0x2D0`) | 80 | 88 | `0x5C` |
//!
//! The materia keeps the native materia id range, so saves hold it in the
//! native materia slots. The spells take ids past the kernel attack table,
//! which no game data uses; [`is_magic_spell`] counts them as Magic.
//!
//! The game itself does not hand out the materia. Its owners, such as the
//! randomizer with extended items, grant it or put it into shops.

use super::materia::MateriaLevel;
use super::materia_effects::MateriaLevelEffect;
use super::{ability, ItemCatalog, MagicMenuPosition};

use lifestream_formats::common::text::{Battle, Field, Text};
use lifestream_formats::{Element, MagicId, MateriaAbility, MateriaId, Scene};

use anyhow::{ensure, Context, Result};

/// Raw id of the Wind materia; the kernel record of this Magic materia is empty.
pub const WIND_MATERIA: u8 = 0x42;

/// Raw spell ids of Aero, Aero2 and Aero3: the attack ids after the 128
/// kernel attacks.
pub const WIND_SPELLS: [u8; 3] = [0x80, 0x81, 0x82];

/// Returns whether `id` is a Magic spell: a kernel spell below `0x38` or a
/// spell of [`WIND_SPELLS`].
///
/// All, Mega All and the Magic command accept these spells; the higher kernel
/// ids are Summons, Enemy Skills and Limits.
pub fn is_magic_spell(id: &MagicId) -> bool {
    id.raw() < 0x38 || WIND_SPELLS.contains(&id.raw())
}

/// Describes a spell of the Wind materia.
struct WindSpell {
    /// Scene attack that the spell copies.
    attack: u16,
    /// Spell name.
    name: &'static str,
    /// Attack power.
    power: u8,
    /// MP cost.
    mp_cost: u16,
    /// Cell in the Attack group of the Magic menu; Demi3 has cell 17.
    cell: u8,
}

/// Wind spells in [`WIND_SPELLS`] order.
const SPELLS: [WindSpell; 3] = [
    WindSpell {
        attack: 0x1fc,
        name: "Aero",
        power: 14,
        mp_cost: 10,
        cell: 18,
    },
    WindSpell {
        attack: 0x2fa,
        name: "Aero2",
        power: 28,
        mp_cost: 38,
        cell: 19,
    },
    WindSpell {
        attack: 0x2d0,
        name: "Aero3",
        power: 80,
        mp_cost: 88,
        cell: 20,
    },
];

/// Materia that Wind takes its price, category, AP and equip effects from: Fire.
const FIRE_MATERIA: usize = 0x31;

/// Magic menu group of the Attack spells before the configured order applies.
const ATTACK_GROUP: u8 = 1;

/// Adds Wind and its spells to `catalog`.
///
/// Each spell takes the attack record of its enemy attack from `scene`:
/// element, targeting and effect. Fails when the scene data
/// lacks an attack or the catalog lacks the slots.
pub(super) fn add(catalog: &mut ItemCatalog, scene: &Scene) -> Result<()> {
    let mut spells = Vec::new();
    for (raw, spell) in WIND_SPELLS.into_iter().zip(SPELLS) {
        let WindSpell {
            attack: attack_id,
            name,
            power,
            mp_cost,
            cell,
        } = spell;
        let record = scene
            .battle_collections
            .iter()
            .find_map(|collection| {
                collection
                    .attack_id
                    .iter()
                    .position(|id| *id == Some(attack_id))
                    .and_then(|slot| collection.attack_data.get(slot))
            })
            .with_context(|| format!("scene data has no attack {attack_id:#x} for {name}"))?;
        let index = usize::from(raw);
        // The spells follow the kernel attacks without a gap.
        ensure!(
            catalog.abilities.attacks.len() == index,
            "attack table does not end before {name}"
        );
        let mut action = record.action_definition();
        action.damage.power = power;
        catalog.abilities.attacks.push(action);
        let magic = catalog
            .abilities
            .magic
            .get_mut(index)
            .with_context(|| format!("spell slot of {name} is missing"))?;
        *magic = ability::AbilityDefinition {
            name: Text::<Battle>::from_str_lossy(name).text,
            description: Text::<Battle>::from_str_lossy("Wind element attack").text,
            mp_cost,
            menu_effect: None,
            target: ability::AbilityTarget::from(record.target_flags()),
        };
        if catalog.magic_menu_positions.len() <= index {
            catalog.magic_menu_positions.resize(index + 1, None);
        }
        let position = catalog
            .magic_menu_positions
            .get_mut(index)
            .with_context(|| format!("menu position of {name} is missing"))?;
        *position = Some(MagicMenuPosition {
            group: ATTACK_GROUP,
            cell,
        });
        let id = MagicId::new(raw).with_context(|| format!("invalid spell id of {name}"))?;
        spells.push(MateriaLevel {
            effects: vec![MateriaLevelEffect::Ability(MateriaAbility::Magic(id))],
        });
    }
    // The last level marks the mastered materia, as with Fire.
    spells.push(MateriaLevel {
        effects: vec![MateriaLevelEffect::None],
    });
    let fire = catalog
        .materia
        .get(FIRE_MATERIA)
        .context("Fire materia is missing")?;
    let (price, category, ap_thresholds, stat_changes) = (
        fire.price,
        fire.category,
        fire.ap_thresholds.clone(),
        fire.stat_changes.clone(),
    );
    let id = MateriaId::new(WIND_MATERIA).context("invalid Wind materia id")?;
    let wind = catalog
        .materia
        .get_mut(usize::from(WIND_MATERIA))
        .context("materia slot of Wind is missing")?;
    wind.id = id;
    wind.name = Text::<Field>::from_str_lossy("Wind").text;
    wind.description = Text::<Battle>::from_str_lossy("Equips “Wind” magic").text;
    wind.price = price;
    wind.category = category;
    wind.element = Element::Wind;
    wind.statuses = Vec::new();
    wind.ap_thresholds = ap_thresholds;
    wind.stat_changes = stat_changes;
    wind.levels = spells;
    wind.commands_accept_support = false;
    Ok(())
}
