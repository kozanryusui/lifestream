//! Adds the Wind materia and its Aero spells to the catalog.
//!
//! The game data has no wind magic for the party. Lifestream gives the unused
//! materia slot [`WIND_MATERIA`] the Wind materia, which teaches the spells
//! of [`WIND_SPELLS`]: Aero, Aero2 and Aero3. Each spell is a copy of a Wind
//! enemy attack of the scene data:
//!
//! | Spell | Enemy attack | Power | MP | Enemy effect |
//! | --- | --- | --- | --- | --- |
//! | Aero | Flying Sickle (`0x1FC`) | 12 | 8 | `0x22` |
//! | Aero2 | Tornade Wave (`0x2FA`) | 20 | 20 | `0x67` |
//! | Aero3 | Aero3 (`0x2D0`) | 50 | 50 | `0x5C` |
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

/// Copies of the Wind spells, in [`WIND_SPELLS`] order: scene attack id, name
/// and cell in the Attack group of the Magic menu, after Demi3 (cell 17).
const SPELLS: [(u16, &str, u8); 3] = [
    (0x1fc, "Aero", 18),
    (0x2fa, "Aero2", 19),
    (0x2d0, "Aero3", 20),
];

/// Materia that Wind takes its price, category, AP and equip effects from: Fire.
const FIRE_MATERIA: usize = 0x31;

/// Magic menu group of the Attack spells before the configured order applies.
const ATTACK_GROUP: u8 = 1;

/// Adds Wind and its spells to `catalog`.
///
/// Each spell takes the attack record of its enemy attack from `scene`:
/// power, MP cost, element, targeting and effect. Fails when the scene data
/// lacks an attack or the catalog lacks the slots.
pub(super) fn add(catalog: &mut ItemCatalog, scene: &Scene) -> Result<()> {
    let mut spells = Vec::new();
    for (raw, (attack_id, name, cell)) in WIND_SPELLS.into_iter().zip(SPELLS) {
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
        catalog.abilities.attacks.push(record.action_definition());
        let magic = catalog
            .abilities
            .magic
            .get_mut(index)
            .with_context(|| format!("spell slot of {name} is missing"))?;
        *magic = ability::AbilityDefinition {
            name: Text::<Battle>::from_str_lossy(name).text,
            description: Text::<Battle>::from_str_lossy("Wind element attack").text,
            mp_cost: record.mp_cost(),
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
