//! Runtime catalog loading and kernel joins live here.

use super::{
    ability, extended_equipment, extended_materia, EquipmentDefinition, ItemCatalog,
    ItemDefinition, ItemId, ItemKind,
};

use super::{item::KeyItemDefinition, ItemMenuEffect};
use anyhow::anyhow;
use lifestream_formats::battle::action::TargetDefinition;
use lifestream_formats::common::text::Character;
use lifestream_formats::kernel::kernel1::types::Restrictions;
use lifestream_formats::{Kernel1, Kernel2, MateriaId, Scene};
use serde::Deserialize;

/// Embedded executable-owned price resource.
const ITEM_PRICES_JSON: &str = include_str!("item_prices.json");

/// Stores the price tables consumed during catalog construction.
#[derive(Deserialize)]
struct ItemPricesDto {
    /// Normal-item prices in unified identifier order.
    items: Vec<u32>,
    /// Materia prices in identifier order.
    materia: Vec<u32>,
}

/// Joins kernel definitions and text with embedded prices for menu consumers.
///
/// `ranks` holds the name sort rank of each item identifier in the selected
/// language. `scene` gives the enemy attack that the Wind materia's spell
/// copies.
pub fn build_item_catalog(
    kernel1: Kernel1,
    kernel2: Kernel2,
    ranks: &[u16; 320],
    scene: &Scene,
) -> anyhow::Result<ItemCatalog> {
    let prices: ItemPricesDto = serde_json::from_str(ITEM_PRICES_JSON)?;
    if prices.items.len() != 320 || prices.materia.len() != 128 {
        return Err(anyhow!("embedded item price counts are invalid"));
    }
    let key_items = kernel2
        .key_item_names
        .iter()
        .zip(&kernel2.key_item_descs)
        .map(|(name, description)| KeyItemDefinition {
            name: name.text.clone(),
            description: description.text.clone(),
        })
        .collect();
    let abilities = ability_catalog(&kernel1, &kernel2);
    let limits = super::limit::LimitCatalog::new(&kernel1, &kernel2)?;
    let item_kinds = kernel1
        .items
        .into_iter()
        .map(ItemKind::Item)
        .chain(kernel1.weapons.into_iter().map(ItemKind::Weapon))
        .chain(kernel1.armor.into_iter().map(ItemKind::Armor))
        .chain(kernel1.accessories.into_iter().map(ItemKind::Accessory));
    let item_texts = kernel2
        .item_names
        .iter()
        .zip(&kernel2.item_descs)
        .chain(kernel2.weapon_names.iter().zip(&kernel2.weapon_descs))
        .chain(kernel2.armor_names.iter().zip(&kernel2.armor_descs))
        .chain(kernel2.accessory_names.iter().zip(&kernel2.accessory_descs));
    let mut items = Vec::with_capacity(prices.items.len());
    let mut equipment = Vec::with_capacity(prices.items.len());
    for (((raw_id, kind), (name, description)), price) in
        (0_u16..).zip(item_kinds).zip(item_texts).zip(prices.items)
    {
        let id = ItemId::new(raw_id).ok_or_else(|| anyhow!("invalid item id {raw_id}"))?;
        let name = name.text.clone();
        let description = description.text.clone();
        equipment.push(EquipmentDefinition::from_item(
            &id,
            &name,
            &description,
            &kind,
        ));
        items.push(ItemDefinition {
            battle_action: match &kind {
                ItemKind::Item(item) => Some(item.action_definition()),
                _ => None,
            },
            menu_effect: ItemMenuEffect::for_item(&id),
            usable_field: kind.permits(&Restrictions::UsableWorld),
            usable_battle: kind.permits(&Restrictions::UsableBattle),
            throwable: kind.permits(&Restrictions::Throwable),
            sellable: kind.permits(&Restrictions::Sellable),
            name_rank: ranks.get(usize::from(id.raw())).copied().unwrap_or(20000),
            id,
            name,
            description,
            kind,
            price,
            kept: false,
        });
    }
    let mut materia = Vec::with_capacity(prices.materia.len());
    let materia_sources = kernel1
        .materia
        .into_iter()
        .zip(kernel2.material_names.iter())
        .zip(kernel2.material_descs.iter())
        .zip(prices.materia);
    for (raw_id, (((record, name), description), price)) in (0_u8..).zip(materia_sources) {
        let id = MateriaId::new(raw_id).ok_or_else(|| anyhow!("invalid materia id"))?;
        materia.push(super::MateriaDefinition::from_record(
            id,
            &name.text,
            &description.text,
            price,
            &record,
        ));
    }
    let experience_label = kernel2
        .battle_texts
        .get(9)
        .map_or_else(Vec::new, |text| text.text.clone());
    let next_level_label = kernel2
        .battle_texts
        .get(0x2c)
        .map_or_else(Vec::new, |text| text.text.clone());
    let extended_equipment = extended_equipment::load(|id| {
        id.inventory_item()
            .and_then(|item| equipment.get(usize::from(item.raw())))
            .and_then(Option::as_ref)
    })?;
    let mut catalog = ItemCatalog {
        config_help: kernel2
            .battle_texts
            .iter()
            .skip(0x37)
            .take(10)
            .map(|text| text.text.clone())
            .collect(),
        key_items,
        extension_items: Vec::new(),
        magic_menu_positions: kernel1.magic_menu_order_positions.to_vec(),
        experience_label,
        next_level_label,
        items,
        equipment,
        extended_equipment,
        materia,
        abilities,
        limits,
    };
    extended_materia::add(&mut catalog, scene)?;
    Ok(catalog)
}

/// Projects kernel ability records into runtime definitions.
fn ability_catalog(kernel1: &Kernel1, kernel2: &Kernel2) -> ability::AbilityCatalog {
    let definitions = |names: Vec<Vec<Character>>, attack_offset: usize| {
        names
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let attack = kernel1.attacks.get(attack_offset + index);
                ability::AbilityDefinition {
                    name,
                    description: kernel2
                        .magic_descs
                        .get(attack_offset + index)
                        .map_or_else(Vec::new, |description| description.text.clone()),
                    mp_cost: attack.map_or(0, |definition| definition.mp_cost()),
                    menu_effect: if attack_offset == 0 {
                        match index {
                            0 => Some(ability::MenuRecovery::Cure(110)),
                            1 => Some(ability::MenuRecovery::Cure(660)),
                            2 => Some(ability::MenuRecovery::Cure(1760)),
                            7 => Some(ability::MenuRecovery::Life),
                            8 => Some(ability::MenuRecovery::Life2),
                            0x33 => Some(ability::MenuRecovery::FullCure),
                            _ => None,
                        }
                    } else {
                        None
                    },
                    target: attack
                        .map(|definition| ability::AbilityTarget::from(definition.target_flags()))
                        .unwrap_or_default(),
                }
            })
            .collect()
    };
    let magic = definitions(
        kernel2
            .skill_names
            .iter()
            .map(|name| name.text.clone())
            .collect(),
        0,
    );
    let summons = definitions(
        kernel2
            .summon_names
            .iter()
            .map(|name| name.text.clone())
            .collect(),
        0x38,
    );
    let commands = kernel2
        .command_names
        .iter()
        .enumerate()
        .map(|(index, name)| ability::AbilityDefinition {
            name: name.text.clone(),
            description: kernel2
                .command_descs
                .get(index)
                .map_or_else(Vec::new, |description| description.text.clone()),
            mp_cost: 0,
            menu_effect: None,
            target: kernel1
                .commands
                .get(index)
                .and_then(|command| command.target_flags.as_ref())
                .map(ability::AbilityTarget::from)
                .unwrap_or_default(),
        })
        .collect();
    let mechanics = kernel1
        .commands
        .iter()
        .map(|command| ability::CommandMechanics {
            // Absent targeting and cameras leave the loaded attack's values in place.
            targets: command.target_flags.as_ref().map(TargetDefinition::from),
            cameras: [command.camera_id_single, command.camera_id_multi],
        })
        .collect();
    ability::AbilityCatalog::new(
        magic,
        summons,
        commands,
        mechanics,
        kernel1
            .attacks
            .iter()
            .map(|attack| attack.action_definition())
            .collect(),
    )
}
