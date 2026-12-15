//! Prepares the stage, actor packages and party snapshots for offscreen inspection.
//!
//! All requested resources load before the inspector constructs its app.
//! Party inspection resolves kernel initial records with the gameplay catalog.

use super::{outcome, Options};
use crate::{
    actor, ai, arena,
    catalog::{formation_view, party, BattleCatalog, FormationId, FormationMode},
    checks::{EnemyStatParameters, LevelScaling},
    combatant::{enemy::PreparedEnemies, party::PreparedParty},
    effect,
    turn::{self, PreparedTurns},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{build_item_catalog, GrowthCatalog, ItemCatalog, KernelText};
use lifestream_app::vfs::VFS;
use lifestream_localization::Localization;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    kernel::kernel1::types::MateriaSlotType, EnemySkillSet, Kernel1, Kernel2, Scene,
};
use lifestream_formats::{
    CharacterId, LimitAttackSlot, LimitLevel, MateriaId, PARTY_MATERIA_SLOT_COUNT,
};
use lifestream_state::character_state::CharacterState;
use lifestream_state::{
    catalog, CameraMode, CharacterMateriaSlot, CursorMode, EquipmentMateriaCapacity,
    EquipmentMateriaRow, EquipmentMateriaSlot, FF7Memory, MateriaInstance, MateriaSocketIndex,
    MateriaStockIndex, StartingEquipment,
};
use log::info;

/// Holds resources awaiting the offscreen scene's construction.
pub(super) struct SceneAssets {
    /// Persistent inspection memory used to construct battle stock and later host state.
    pub memory: GameMemory,
    /// Kernel definitions used to check command permissions.
    pub catalog: Option<ItemCatalog>,
    /// Encoded kernel text retained for timed message substitution.
    pub text: Option<KernelText>,
    /// Character growth definitions retained for ending transactions.
    pub growth: Option<GrowthCatalog>,
    /// Stage geometry and camera in Bevy battle world units.
    pub stage: arena::PreparedStage,
    /// Optional actor packages selected by the caller.
    pub actors: Option<actor::PreparedActors>,
    /// Optional party snapshots owned until registration.
    pub party: Option<PreparedParty>,
    /// Enemy combat components owned until actor registration.
    pub enemies: Option<PreparedEnemies>,
    /// Timer policy and gameplay seed owned until scene registration.
    pub turns: Option<PreparedTurns>,
    /// Compiled AI and scene actions owned until scene registration.
    pub ai: Option<ai::catalog::PreparedAi>,
    /// Parsed scene archive and party AI that wave construction reads.
    pub battle: BattleCatalog,
    /// Effect definitions and visual assets owned until scene registration.
    pub effects: Option<effect::PreparedEffects>,
}

/// Loads the selected formation and caller-supplied party initial conditions.
pub(super) fn load(vfs: &VFS, options: &Options) -> Result<SceneAssets> {
    let id = FormationId {
        value: options.formation,
    };
    let mode = match (options.battle_square, options.stage) {
        (true, _) => FormationMode::BattleSquare { camera: 0x60 },
        (false, Some(stage)) => FormationMode::Stage { stage },
        (false, None) => FormationMode::Ordinary,
    };
    let kernel: Kernel1 = vfs.get_parsed("ff7/data/lang/kernel/kernel.bin")?;
    let scene: Scene = vfs.get_parsed("ff7/data/lang/battle/scene.bin")?;
    let battle = BattleCatalog::new(scene, &kernel.character_ai_data)?;
    let enemy_stats = EnemyStatParameters {
        level: options.level_anchor.map(|anchor| LevelScaling {
            anchor,
            weaken_percent: options.level_gap,
            strengthen_percent: options.level_gap,
            rewards: options.level_rewards,
        }),
        ..EnemyStatParameters::default()
    };
    let view = formation_view(vfs, &battle, &id, &mode, options.preemptive, &enemy_stats)?;
    info!(
        "Formation {} uses stage {}, idle camera {:?}",
        id.value, view.stage, view.camera.initial
    );
    for member in &view.combat.members {
        let (vitals, stats) = (&member.combat.vitals.0, &member.combat.stats);
        info!(
            "Enemy {} level {} HP {} MP {} Strength {} Magic {} Defense {} Magic Defense {} Dexterity {}",
            member.enemy,
            stats.level,
            vitals.hp_max,
            vitals.mp_max,
            stats.attack,
            stats.magic,
            stats.defense / 2,
            stats.magic_defense / 2,
            stats.dexterity
        );
    }
    let mut turn_memory = FF7Memory::for_inspection();
    let (catalog, text, growth) = if options.actors {
        let text: Kernel2 = vfs.get_parsed("ff7/data/lang/kernel/kernel2.bin")?;
        turn_memory = FF7Memory::from_kernel(&kernel);
        let kernel_text = KernelText(catalog::KernelText::new(&text));
        let growth = GrowthCatalog(catalog::GrowthCatalog::new(&kernel)?);
        (
            Some(ItemCatalog(build_item_catalog(
                kernel,
                text,
                &Localization::new(&options.language).game.item.name_ranks,
                &battle.scene,
            )?)),
            Some(kernel_text),
            Some(growth),
        )
    } else {
        (None, None, None)
    };
    outcome::prepare(&mut turn_memory, &options.outcome)?;
    let party = if options.party.is_empty() {
        None
    } else {
        let catalog = catalog
            .as_ref()
            .context("party inspection requires a kernel catalog")?;
        if options.playable_sephiroth {
            let growth = growth
                .as_ref()
                .context("playable Sephiroth requires the growth catalog")?;
            turn_memory.add_playable_sephiroth(growth.sephiroth_record.clone());
        }
        let mut members = [CharacterId::None, CharacterId::None, CharacterId::None];
        for (target, raw) in members.iter_mut().zip(&options.party) {
            *target = CharacterId::from_raw(*raw).context("unknown party character ID")?;
            // Cait Sith and Vincent take over their shared records with their
            // join records, as the name entry does when they join.
            if matches!(target, CharacterId::CaitSith | CharacterId::Vincent) {
                ensure!(
                    turn_memory.apply_name_entry_default_record(*target),
                    "party character has no join record"
                );
            }
        }
        turn_memory.set_party_members(members);
        for learned in options.learn_limit.chunks_exact(3) {
            let [character, level, slot] = learned else {
                continue;
            };
            let character =
                CharacterId::from_raw(*character).context("unknown Limit character ID")?;
            let level =
                LimitLevel::from_raw(*level).context("Limit level is outside 1 through 4")?;
            let slot = LimitAttackSlot::ALL
                .get(usize::from(*slot))
                .context("Limit position is outside 0 through 2")?;
            ensure!(
                turn_memory.learn_limit(&character, &level, slot),
                "Limit character has no saved record"
            );
        }
        for pair in options.extended_equipment.chunks_exact(2) {
            let [character, key] = pair else {
                continue;
            };
            let character = character
                .parse::<u8>()
                .ok()
                .and_then(CharacterId::from_raw)
                .context("unknown extended equipment character ID")?;
            let definition = catalog
                .extended_equipment_by_key(key)
                .with_context(|| format!("unknown extended equipment {key}"))?;
            let record = turn_memory
                .character_record(&character)
                .context("extended equipment character has no record")?;
            let mut equipment = StartingEquipment {
                weapon: record.weapon.clone(),
                armor: record.armor.clone(),
                accessory: record.accessory.clone(),
                materia_weapon: record.materia_weapon.clone(),
                materia_armor: record.materia_armor.clone(),
            };
            if let Some(weapon) = definition.as_weapon() {
                equipment.weapon = weapon;
            } else if let Some(armor) = definition.as_armor() {
                equipment.armor = armor;
            } else {
                equipment.accessory = definition.as_accessory();
            }
            ensure!(
                turn_memory.set_starting_equipment(&character, equipment),
                "extended equipment was rejected"
            );
        }
        let installs = options
            .equip_materia
            .chunks_exact(4)
            .map(|install| (EquipmentMateriaRow::Weapon, install))
            .chain(
                options
                    .equip_armor_materia
                    .chunks_exact(4)
                    .map(|install| (EquipmentMateriaRow::Armor, install)),
            );
        for (row, install) in installs {
            let [character, socket, materia, ap] = install else {
                continue;
            };
            let character = u8::try_from(*character)
                .ok()
                .and_then(CharacterId::from_raw)
                .context("unknown materia install character ID")?;
            let id = u8::try_from(*materia)
                .ok()
                .and_then(MateriaId::new)
                .context("unknown materia install ID")?;
            let slot = CharacterMateriaSlot {
                character,
                slot: EquipmentMateriaSlot {
                    row,
                    index: usize::try_from(*socket)
                        .ok()
                        .and_then(MateriaSocketIndex::new)
                        .context("materia install socket exceeds seven")?,
                },
            };
            // Enemy Skill materia (0x2c) takes the AP argument as its learned-skill mask.
            let instance = if id.raw() == 0x2c {
                MateriaInstance::EnemySkill {
                    id,
                    learned: EnemySkillSet::from_raw(*ap),
                }
            } else {
                MateriaInstance::Unmastered { id, ap: *ap }
            };
            ensure!(
                turn_memory.add_materia(instance.clone()),
                "materia stock is full"
            );
            let stock = (0..PARTY_MATERIA_SLOT_COUNT)
                .filter_map(MateriaStockIndex::new)
                .find(|index| turn_memory.party_materia(index) == Some(&instance))
                .context("installed materia is absent from stock")?;
            // Inspection installs ignore the weapon's socket layout.
            let capacity =
                EquipmentMateriaCapacity::from_slots(&[const { MateriaSlotType::Unlinked }; 8]);
            ensure!(
                turn_memory.swap_character_materia_with_stock(&slot, &capacity, &stock),
                "materia install was rejected"
            );
        }
        for character in turn_memory.party_members() {
            let Ok(state) = CharacterState::read(&turn_memory, catalog, &character) else {
                continue;
            };
            info!(
                "Party {character:?} stats {:?} effects {:?}",
                state.stats, state.effects
            );
            let all: Vec<_> = state
                .abilities
                .iter()
                .map(|ability| (ability.id.clone(), ability.all_uses))
                .collect();
            info!("Party {character:?} abilities with All uses {all:?}");
        }
        Some(party::prepare(&turn_memory, catalog, &id, &view)?)
    };
    let actors = if options.actors {
        let mut setups = match &party {
            Some(party) => party.actors.clone(),
            None => Vec::new(),
        };
        setups.extend(view.enemies.iter().cloned());
        Some(actor::prepare(vfs, &setups, options.motion)?)
    } else {
        options
            .model
            .map(|number| actor::preview(vfs, number, options.motion, options.weapon))
            .transpose()?
    };
    turn_memory.settings_mut().battle_speed = options.timers.battle_speed;
    if options.camera.camera_fixed {
        turn_memory
            .settings_mut()
            .set_camera_mode(CameraMode::Fixed);
    }
    turn_memory
        .settings_mut()
        .set_atb_mode((&options.timers.atb_mode).into());
    if options.menu.cursor_memory {
        turn_memory
            .settings_mut()
            .set_cursor_mode(CursorMode::Memory);
    }
    let turns = if options.actors {
        Some(turn::prepare(
            &turn_memory,
            party.as_ref().map(|party| &party.party),
            &view.layout,
            &id,
            view.escape_counter,
            options.seed,
        )?)
    } else {
        None
    };
    let mut stage = arena::prepare(vfs, &view)?;
    let camera_view = match options.camera_view.as_slice() {
        [eye_x, eye_y, eye_z, focus_x, focus_y, focus_z] => Some((
            Vec3::new(*eye_x, *eye_y, *eye_z),
            Vec3::new(*focus_x, *focus_y, *focus_z),
        )),
        _ if options.close_up => Some((Vec3::new(18.0, 12.0, -18.0), Vec3::new(0.0, 4.0, 0.0))),
        _ => None,
    };
    if let Some((eye, focus)) = camera_view {
        stage.camera.initial.eye = eye;
        stage.camera.initial.focus = focus;
        if let Some(pose) = stage.camera.catalog.poses.first_mut() {
            *pose = stage.camera.initial.clone();
        }
    }

    let effects = actors.as_ref().map(|_| effect::prepare(vfs)).transpose()?;
    Ok(SceneAssets {
        effects,
        memory: GameMemory::new(turn_memory),
        catalog,
        text,
        growth,
        stage,
        actors,
        party: party.map(|party| party.party),
        turns,
        ai: if options.ai {
            Some(ai::catalog::prepare(&battle, &id, &view.layout)?)
        } else {
            None
        },
        enemies: if options.actors {
            Some(view.combat)
        } else {
            None
        },
        // Moves last, because the AI preparation above borrows it.
        battle,
    })
}
