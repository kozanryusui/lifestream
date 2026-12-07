//! Resolves persistent party loadouts and formation presentation inputs.
//!
//! Preparation snapshots characters before scene acceptance. Home placement uses
//! occupied-slot count and preserves persistent party positions for result updates.
//! Native coordinates convert to Bevy battle world units here.

use super::{ActorSetup, FormationId, FormationView, BATTLE_SCALE};
use crate::combatant::{party::PreparedParty, ActorSource};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{BattleLayout, CharacterId, CharacterRow};
use lifestream_state::{ActivePartySlot, FF7Memory};
use std::f32::consts::PI;

/// Supplies party model instances and character snapshots for scene acceptance.
pub(crate) struct PartySetup {
    /// Presentation inputs in persistent party-slot order.
    pub actors: Vec<ActorSetup>,
    /// Character snapshots authoritative at preparation time.
    pub party: PreparedParty,
}

/// Resolves occupied persistent slots and their formation home poses.
pub(crate) fn prepare(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    formation: &FormationId,
    view: &FormationView,
) -> Result<PartySetup> {
    let mut members = Vec::new();
    for slot in [
        ActivePartySlot::First,
        ActivePartySlot::Second,
        ActivePartySlot::Third,
    ]
    .into_iter()
    .zip(memory.party_members())
    {
        let (slot, character) = slot;
        if matches!(character, CharacterId::None | CharacterId::Blocked) {
            continue;
        }
        members.push((slot, CharacterState::read(memory, catalog, &character)?));
    }
    let mut actors = Vec::new();
    for (ordinal, (slot, character)) in members.iter().enumerate() {
        let model = character
            .weapon
            .weapon_model
            .as_ref()
            .context("party weapon has no model selector")?;
        let number = match &character.character_id {
            CharacterId::Cloud if view.stage == 0x4e => 476,
            CharacterId::Cloud | CharacterId::YoungCloud => 461,
            CharacterId::Barret => match model.body_variant {
                1 => 470,
                2 => 471,
                3 => 472,
                _ => 469,
            },
            CharacterId::Tifa => 462,
            CharacterId::Aeris => 463,
            CharacterId::RedXIII => 464,
            CharacterId::Yuffie => 465,
            CharacterId::CaitSith => 466,
            CharacterId::Vincent => match model.body_variant {
                1 => 474,
                2 => 475,
                _ => 473,
            },
            CharacterId::Cid => 467,
            CharacterId::Sephiroth => 468,
            _ => bail!("party character has no battle model"),
        };
        let (home, base_facing) = home(
            &view.layout,
            formation,
            members.len(),
            slot.index(),
            ordinal,
            &character.row,
        )?;
        actors.push(ActorSetup {
            source: ActorSource::Party {
                slot: *slot,
                character: character.identity,
            },
            model: number,
            weapon: Some(model.mesh),
            home,
            base_facing,
            visible: true,
            eligible: true,
            limit_effects: catalog.limit_effects(&character.character_id),
            // Vincent's transformations load Galian Beast, Death Gigas, Hellmasker and
            // Chaos from packages 477 through 480.
            replacements: if character.character_id == CharacterId::Vincent {
                vec![477, 478, 479, 480]
            } else {
                Vec::new()
            },
        });
    }
    Ok(PartySetup {
        actors,
        party: PreparedParty { members },
    })
}

/// Computes home placement, displayed facing and base facing from layout and row.
///
/// Back attacks retain a half-turn base facing while startup display faces forward.
fn home(
    layout: &BattleLayout,
    formation: &FormationId,
    count: usize,
    physical: usize,
    ordinal: usize,
    row: &CharacterRow,
) -> Result<(Transform, Quat)> {
    ensure!(
        count > 0 && count <= 3 && physical < 3 && ordinal < count,
        "invalid party placement"
    );
    let (three, two): ([(i16, i16, bool); 3], [(i16, i16, bool); 2]) = match layout {
        BattleLayout::Normal | BattleLayout::Preemptive | BattleLayout::ForcedFrontRow => (
            [(-1600, 1700, false), (0, 1700, false), (1600, 1700, false)],
            [(-1000, 1700, false), (1000, 1700, false)],
        ),
        BattleLayout::BackAttack => (
            [(-1600, -1700, true), (0, -1700, true), (1600, -1700, true)],
            [(-1000, -1700, true), (1000, -1700, true)],
        ),
        BattleLayout::SideAttack => (
            [(-1000, 2500, false), (0, -2500, true), (1000, 2500, false)],
            [(0, 2500, false), (0, -2500, true)],
        ),
        BattleLayout::PincerAttack => (
            [(-1600, -200, false), (0, 200, true), (1600, -200, false)],
            [(-1000, -200, false), (1000, 200, true)],
        ),
        BattleLayout::PincerAttack2 => (
            [(-1000, 3500, false), (0, -3500, true), (1000, 3500, false)],
            [(0, 3500, false), (0, -3500, true)],
        ),
        BattleLayout::SideAttack2 => (
            [(-1000, 4500, false), (0, -4500, true), (1000, 4500, false)],
            [(0, 4500, false), (0, -4500, true)],
        ),
        BattleLayout::SideAttack3 => (
            [(-1000, -2500, true), (0, 2500, false), (1000, -2500, true)],
            [(0, 2500, false), (0, -2500, true)],
        ),
        BattleLayout::None => bail!("formation has no party layout"),
    };
    let (mut x, z, reversed) = if count == 2 {
        two.get(ordinal)
            .cloned()
            .context("missing two-party placement")?
    } else {
        three
            .get(physical)
            .cloned()
            .context("missing party placement")?
    };
    if count == 1 {
        x = 0;
    }
    let position_flag = match layout {
        BattleLayout::BackAttack => matches!(row, CharacterRow::Front),
        BattleLayout::Normal | BattleLayout::Preemptive => matches!(row, CharacterRow::Back),
        _ => false,
    };
    // Back row enables the initial position flag; back attack inverts it.
    // The flag shifts native Z by 0x204 = 516 native units along physical facing.
    let z = f32::from(z)
        + if position_flag {
            if reversed {
                -516.0
            } else {
                516.0
            }
        } else {
            0.0
        };
    let displayed_reversed = reversed
        && !matches!(layout, BattleLayout::BackAttack)
        && !(count != 2 && formation.value == 0x3d6);
    Ok((
        Transform {
            translation: Vec3::new(f32::from(x), 0.0, -z) * BATTLE_SCALE,
            rotation: Quat::from_rotation_y(if displayed_reversed { -PI } else { 0.0 }),
            ..default()
        },
        Quat::from_rotation_y(if reversed { -PI } else { 0.0 }),
    ))
}
