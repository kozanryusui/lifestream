//! Selects formation resources and converts their camera coordinates.
//!
//! [`BattleCatalog`] holds the parsed scene archive and the compiled party AI
//! from boot onward. Formation selection reads it before battle takes scene
//! ownership; it owns no entities, and arena and actor loaders consume the
//! selected resource identities.

pub(crate) mod assets;
mod enemy;
pub(crate) mod party;

use super::combatant::{
    enemy::PreparedEnemies, script_stats::ScriptStats, state::CombatBundle, ActorSource,
};
use crate::camera::scene::{self, CameraSetup};
use crate::checks::{EnemyStatParameters, LevelScaling, ScalingExemption};
use crate::outcome::reward::EnemyRewards;
use lifestream_app::game::PartyAiArena;
use lifestream_app::vfs::VFS;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{AiArenaLayout, AiScriptArena};
use lifestream_formats::{BattleLayout, Scene};
use lifestream_vm_battle::BattleProgram;
use std::{f32::consts::PI, sync::Arc};

/// Holds the battle data that every encounter reads.
///
/// [`battle_catalog_load`] inserts it at boot during
/// [`AppLoadSystems::DerivedResources`](lifestream_app::state::AppLoadSystems::DerivedResources).
/// It stays unchanged for the lifetime of the app.
#[derive(Resource)]
pub(crate) struct BattleCatalog {
    /// Parsed `scene.bin` with every formation collection.
    pub scene: Scene,
    /// Compiled kernel party AI programs.
    pub party_ai: Arc<BattleProgram>,
}

impl BattleCatalog {
    /// Builds the catalog from the parsed scene archive and the kernel party AI arena.
    pub(crate) fn new(scene: Scene, party_ai: &[u8; 2048]) -> Result<Self> {
        let party_ai =
            BattleProgram::compile(AiScriptArena::from_bytes(party_ai, &AiArenaLayout::Party)?)?;
        Ok(Self {
            scene,
            party_ai: Arc::new(party_ai),
        })
    }
}

/// Parses the scene archive and compiles the party AI once at boot.
///
/// Consumes the [`PartyAiArena`] that game-data loading inserts.
pub(crate) fn battle_catalog_load(
    mut commands: Commands,
    vfs: Res<VFS>,
    party_ai: Res<PartyAiArena>,
) -> bevy::ecs::error::Result {
    let scene: Scene = vfs.get_parsed("ff7/data/lang/battle/scene.bin")?;
    commands.insert_resource(BattleCatalog::new(scene, &party_ai.bytes)?);
    commands.remove_resource::<PartyAiArena>();
    Ok(())
}

/// Selects a formation by its logical scene identifier.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FormationId {
    /// Logical identifier supplied by entry; four consecutive IDs share a collection.
    pub value: u16,
}

/// Supplies stage, camera and enemy placement for formation presentation.
pub(crate) struct FormationView {
    /// Stage selector supplied by the formation configuration.
    pub stage: u16,
    /// Formation-owned camera bank, poses and initial view in Bevy battle world units.
    pub camera: CameraSetup,
    /// Occupied enemy slots with Bevy world placement and startup visibility.
    pub enemies: Vec<ActorSetup>,
    /// Combat values awaiting occupied enemy actor registration.
    pub combat: PreparedEnemies,
    /// Layout supplied by the formation after the preemptive request, retained for party home placement.
    pub layout: BattleLayout,
    /// Formation flag `0x04`: the party can escape this battle.
    pub escapable: bool,
    /// Held escape intervals needed before a manual escape succeeds.
    pub escape_counter: u16,
    /// Formation flag `0x08`: a victory plays the party poses, fanfare and result camera.
    pub victory_pose: bool,
}

/// Supplies presentation inputs for a formation actor.
#[derive(Clone)]
pub(crate) struct ActorSetup {
    /// Formation or development origin supplied by the caller.
    pub source: ActorSource,
    /// Split model package selector supplied by the actor definition.
    pub model: u16,
    /// Weapon member index: the equipped weapon of a party member, member 0 of an enemy.
    ///
    /// The weapon displays only when the model's flags request it; absence displays the body alone.
    pub weapon: Option<u8>,
    /// Home pose in Bevy battle world units, including displayed facing.
    pub home: Transform,
    /// Formation-owned base facing around Bevy Y, retained separately from startup display.
    pub base_facing: Quat,
    /// Startup visibility supplied by the formation slot.
    pub visible: bool,
    /// Startup display eligibility supplied by the formation slot; party and preview actors are eligible.
    pub eligible: bool,
    /// Limit effect identities whose actor motion banks load with the model; empty outside the party.
    pub limit_effects: Vec<u8>,
    /// Packages that a model replacement can select, in selector order; Vincent's four forms.
    pub replacements: Vec<u16>,
}

/// Selects how setup mode bits change a formation's configuration and enemies.
pub(crate) enum FormationMode {
    /// Uses the formation as the scene defines it.
    Ordinary,
    /// Applies Battle Square mode bit `0x40`.
    ///
    /// The formation uses stage `0x25` and initial camera `camera`, is escapable
    /// with escape counter 1 and doubles enemy HP. Without level scaling,
    /// Strength and Magic increase by 25% up to 255.
    BattleSquare {
        /// Initial camera id; the original selects `0x60 + random(4)`.
        camera: u8,
    },
    /// Uses the formation on another battle stage; cameras, layout, flags and
    /// enemies stay as the scene defines them.
    Stage {
        /// Battle stage id, from 0 through 89.
        stage: u16,
    },
}

/// Defines the Battle Square stage that replaces the formation's location.
const BATTLE_SQUARE_STAGE: u16 = 0x25;

/// Bevy battle world units per native battle world unit.
pub const BATTLE_SCALE: f32 = 0.01;

/// Battle frames per second.
///
/// Native per-frame rates multiply by it to become per-second recipe rates:
/// a velocity of `v` native units per frame is `v * BATTLE_SCALE * BATTLE_RATE`
/// Bevy units per second.
pub const BATTLE_RATE: f32 = 30.0;

/// Defense growth per level when strengthening: the least-squares slope of
/// Defense over level of the enemies of the scene data.
const DEFENSE_PER_LEVEL: f32 = 1.07;
/// Magic Defense growth per level when strengthening, as [`DEFENSE_PER_LEVEL`].
const MAGIC_DEFENSE_PER_LEVEL: f32 = 1.49;
/// Magic growth per level when strengthening, as [`DEFENSE_PER_LEVEL`].
const MAGIC_PER_LEVEL: f32 = 1.79;
/// Strength growth per level when strengthening, as [`DEFENSE_PER_LEVEL`].
const STRENGTH_PER_LEVEL: f32 = 2.13;

/// Enemies whose level in the scene data is far below their strength, with the
/// level that the level scaling takes as their own: Ruby Weapon (level 59), its
/// tentacles (level 37) and the Eyes of Emerald Weapon (level 50).
///
/// From their scene levels, a scaling toward level 99 would give Ruby Weapon
/// about 3.5 million HP. At level 99 they keep the stats of the scene data.
const RATED_LEVELS: [(u16, u8); 3] = [(11, 99), (12, 99), (15, 99)];

/// Enemies whose HP stand for another level than their other stats, with that
/// level: Safer Sephiroth (level 87) takes the level of Jenova SYNTHESIS and
/// Bizarro Sephiroth.
///
/// From level 87, a scaling would give Safer Sephiroth the least HP of the last
/// bosses. From level 61, the three keep the ratio of their HP.
const HP_LEVELS: [(u16, u8); 1] = [(331, 61)];

/// Returns the typical magic attack power of an enemy of `level` as a factor.
///
/// Magic damage grows with level plus Magic only, and the enemies of the scene
/// data make up for it with stronger spells at higher levels. The slope makes
/// the magic damage of scaled enemies match that of the enemies of their target
/// level.
fn typical_magic_power(level: f32) -> f32 {
    1.0 + 0.05 * level
}

/// Returns the typical HP of an enemy of `level`: `35 + 0.1 * level^2.85`,
/// fitted to the enemies of the scene data with levels 1 to 70. The offset 35
/// is the HP of the enemies of levels 1 to 4, so their scaling factors stay
/// near the HP growth of the enemies.
fn typical_hp(level: f32) -> f32 {
    35.0 + 0.1 * level.powf(2.85)
}

/// Returns the typical MP of an enemy of `level` with MP:
/// `40 + 0.16 * level^1.95`, fitted as [`typical_hp`].
fn typical_mp(level: f32) -> f32 {
    40.0 + 0.16 * level.powf(1.95)
}

/// Estimates EXP from early encounters and character growth above level 50.
fn typical_exp(level: f32) -> f32 {
    // Few ordinary enemies reach level 60. Use the level 50 reward as the
    // anchor so WEAPON and final boss rewards do not set the late slope.
    // Level costs grow with level squared. The extra 0.2 lets the party
    // gain about 15% more of a level per fight at level 99 than at 50.
    let early = 12.0 + 0.048 * level.powf(2.72);
    let late = (12.0 + 0.048 * 50_f32.powf(2.72)) * (level / 50.0).powf(2.2);
    let blend = ((level - 50.0) / 15.0).clamp(0.0, 1.0);
    early + blend * (late - early)
}

/// Estimates AP from ordinary encounters up to level 50 and quadratic growth above it.
fn typical_ap(level: f32) -> f32 {
    (1.5 + 0.009 * level.min(50.0).powf(2.48)) * (level.max(50.0) / 50.0).powi(2)
}

/// Returns the typical gil of an enemy of `level`: `9 + 0.49 * level^2.06`,
/// fitted as [`typical_hp`].
fn typical_gil(level: f32) -> f32 {
    9.0 + 0.49 * level.powf(2.06)
}

/// Moves an enemy toward the anchor level of [`LevelScaling`] and scales its
/// stats, and with [`LevelScaling::rewards`] its EXP, AP and gil.
///
/// `level` is the level that the stats of the enemy stand for: its own level
/// or that of [`RATED_LEVELS`]. `hp_level` is the same for its HP, which move
/// toward the anchor on their own; see [`HP_LEVELS`]. `exemption` keeps the
/// enemy out of the directions it names.
fn scale_to_level(
    level: u8,
    hp_level: u8,
    combat: &mut CombatBundle,
    rewards: &mut EnemyRewards,
    scaling: &LevelScaling,
    exemption: Option<&ScalingExemption>,
) {
    if level == 0 {
        return;
    }
    let anchor = scaling.anchor.clamp(1, 99);
    // The level itself when the enemy does not move.
    let toward_anchor = |level: u8| {
        let share = if anchor > level && !exemption.is_some_and(|exempt| exempt.strengthen) {
            scaling.strengthen_percent
        } else if anchor <= level && !exemption.is_some_and(|exempt| exempt.weaken) {
            scaling.weaken_percent
        } else {
            0
        };
        let gap = f32::from(anchor) - f32::from(level);
        let share = f32::from(share.min(100)) / 100.0;
        (f32::from(level) + gap * share).round().clamp(1.0, 99.0)
    };
    let target = toward_anchor(level);
    let ratio = target / f32::from(level);
    let strengthens = target > f32::from(level);
    let levels = target - f32::from(level);
    // A value above 0 stays at least 1; the cap keeps each value in its type.
    let multiply = |value: u32, factor: f32, cap: u32| {
        if value == 0 {
            return 0;
        }
        ((value as f32 * factor).round() as u32).clamp(1, cap)
    };
    let scale = |value: u32, exponent: f32, cap: u32| multiply(value, ratio.powf(exponent), cap);
    // HP and MP follow the typical values of the two levels, so an enemy
    // keeps its distance to the enemies of its level.
    let typical = |curve: fn(f32) -> f32| curve(target) / curve(f32::from(level));
    let byte = |value: u16, exponent: f32| {
        u16::try_from(scale(u32::from(value), exponent, 255)).unwrap_or(255)
    };
    // Strengthening adds the growth per level; weakening scales down.
    let grown = |value: u16, exponent: f32, per_level: f32| {
        if !strengthens || value == 0 {
            return byte(value, exponent);
        }
        (f32::from(value) + levels * per_level)
            .round()
            .clamp(1.0, 255.0) as u16
    };
    let vitals = &mut combat.vitals.0;
    let hp_factor = typical_hp(toward_anchor(hp_level)) / typical_hp(f32::from(hp_level));
    vitals.hp_max = multiply(vitals.hp_max, hp_factor, u32::MAX);
    vitals.hp = vitals.hp_max;
    if target == f32::from(level) {
        return;
    }
    // The target lies between 1 and 99, so the cast keeps it.
    combat.stats.level = target as u8;
    vitals.mp_max = u16::try_from(multiply(
        u32::from(vitals.mp_max),
        typical(typical_mp),
        u32::from(u16::MAX),
    ))
    .unwrap_or(u16::MAX);
    vitals.mp = vitals.mp_max;
    let stats = &mut combat.stats;
    stats.attack = grown(stats.attack, 1.0, STRENGTH_PER_LEVEL);
    // An enemy keeps its spells, so level plus Magic also takes over the
    // growth of the attack power. Magic can leave its byte range.
    let magic = f32::from(grown(stats.magic, 1.3, MAGIC_PER_LEVEL));
    stats.magic = ((magic + target) * typical(typical_magic_power) - target)
        .round()
        .clamp(1.0, f32::from(u16::MAX)) as u16;
    stats.dexterity = byte(stats.dexterity, 0.25);
    // Construction doubles the Defense bytes; the byte scales first.
    stats.defense = grown(stats.defense / 2, 1.0, DEFENSE_PER_LEVEL) * 2;
    stats.magic_defense = grown(stats.magic_defense / 2, 0.9, MAGIC_DEFENSE_PER_LEVEL) * 2;
    if scaling.rewards {
        rewards.experience = multiply(rewards.experience, typical(typical_exp), u32::MAX);
        rewards.gil = multiply(rewards.gil, typical(typical_gil), u32::MAX);
        rewards.ap = u16::try_from(multiply(
            u32::from(rewards.ap),
            typical(typical_ap),
            u32::from(u16::MAX),
        ))
        .unwrap_or(u16::MAX);
    }
}

/// Selects a formation and converts its idle eye and focus to Bevy coordinates.
///
/// `preemptive` is the source's preemptive strike request. It turns a normal
/// layout into [`BattleLayout::Preemptive`] when formation flag `0x10` permits
/// it, before the camera and the enemy facings read the layout.
/// `enemy_stats` scales the enemy levels and stats as [`EnemyStatParameters`]
/// describes; the default keeps them.
pub(crate) fn formation_view(
    vfs: &VFS,
    battle: &BattleCatalog,
    id: &FormationId,
    mode: &FormationMode,
    preemptive: bool,
    enemy_stats: &EnemyStatParameters,
) -> Result<FormationView> {
    let collection = battle
        .scene
        .battle_collections
        .get(usize::from(id.value / 4))
        .with_context(|| format!("missing collection for formation {}", id.value))?;
    let slot = usize::from(id.value % 4);
    let config = collection
        .battle_configs
        .get(slot)
        .context("missing formation configuration")?;
    let location = config
        .location_id
        .with_context(|| format!("formation {} is a placeholder", id.value))?;
    let layout =
        if preemptive && config.preemptive_allowed && matches!(config.layout, BattleLayout::Normal)
        {
            BattleLayout::Preemptive
        } else {
            config.layout
        };
    let (stage, initial_camera) = match mode {
        FormationMode::Ordinary => (location, config.camera_id_pre_battle),
        FormationMode::BattleSquare { camera } => (BATTLE_SQUARE_STAGE, *camera),
        FormationMode::Stage { stage } => (*stage, config.camera_id_pre_battle),
    };
    let camera = collection
        .camera_data
        .get(slot)
        .map(|data| scene::prepare(vfs, &layout, data, stage, initial_camera))
        .context("missing formation idle camera")?;
    let camera = camera?;
    let formation = collection
        .formations
        .get(slot)
        .context("missing formation actor slots")?;
    let mut enemies = Vec::new();
    let mut combat = PreparedEnemies {
        members: Vec::new(),
        next: config.next_battle_id.map(|value| FormationId { value }),
        arena: config
            .next_battle_arena_ids
            .iter()
            .map(|id| FormationId { value: *id })
            .collect(),
    };
    for (index, actor) in formation.iter().enumerate() {
        let Some(enemy_id) = actor.enemy_id else {
            continue;
        };
        let group = collection
            .enemy_ids
            .iter()
            .position(|enemy| *enemy == enemy_id)
            .with_context(|| format!("formation enemy {enemy_id} has no definition"))?;
        let definition = collection
            .enemy_data
            .get(group)
            .context("missing enemy definition")?;
        let mut member = enemy::prepare(
            u8::try_from(index)?,
            u8::try_from(group)?,
            actor,
            definition,
        )?;
        if matches!(mode, FormationMode::BattleSquare { .. }) {
            let combat = &mut member.combat;
            combat.vitals.0.hp = combat.vitals.0.hp.saturating_mul(2);
            combat.vitals.0.hp_max = combat.vitals.0.hp_max.saturating_mul(2);
            // In scaled rounds the level curve sets attack power. The arena
            // bonus would increase damage again for a solo participant.
            if enemy_stats.level.is_none() {
                combat.stats.attack = (combat.stats.attack * 125 / 100).min(255);
                combat.stats.magic = (combat.stats.magic * 125 / 100).min(255);
            }
        }
        let scene_vitals = member.combat.vitals.0;
        let scene_stats = member.combat.stats.clone();
        if let Some(scaling) = &enemy_stats.level {
            let exemption = enemy_stats
                .exemptions
                .iter()
                .find(|exemption| exemption.formation == id.value);
            let level = RATED_LEVELS
                .iter()
                .find(|(enemy, _)| *enemy == enemy_id)
                .map_or(member.combat.stats.level, |(_, level)| *level);
            // Special Battle starts with Sea Worm. Its 9000 HP before the
            // arena bonus correspond to level 55 on the HP curve.
            let hp_level = if matches!(mode, FormationMode::BattleSquare { .. })
                && id.value == 960
                && enemy_id == 280
            {
                55
            } else {
                HP_LEVELS
                    .iter()
                    .find(|(enemy, _)| *enemy == enemy_id)
                    .map_or(level, |(_, level)| *level)
            };
            scale_to_level(
                level,
                hp_level,
                &mut member.combat,
                &mut member.rewards,
                scaling,
                exemption,
            );
        }
        let stat_percent = if enemy_stats.bosses.contains(&id.value) {
            enemy_stats.boss_percent
        } else {
            enemy_stats.percent
        };
        if stat_percent != 100 {
            // A value above 0 stays at least 1, so no enemy starts dead or
            // without the stat; the cap keeps each value in its type.
            let scale = |value: u32, cap: u32| {
                if value == 0 {
                    return 0;
                }
                let scaled = u64::from(value) * u64::from(stat_percent) / 100;
                u32::try_from(scaled.clamp(1, u64::from(cap))).unwrap_or(cap)
            };
            // Strength, Dexterity and Luck are scene bytes; the level scaling
            // can raise Magic above the byte range.
            let byte = |value: u16| u16::try_from(scale(u32::from(value), 255)).unwrap_or(255);
            let combat = &mut member.combat;
            let vitals = &mut combat.vitals.0;
            vitals.hp_max = scale(vitals.hp_max, u32::MAX);
            vitals.hp = vitals.hp_max;
            vitals.mp_max = u16::try_from(scale(u32::from(vitals.mp_max), u32::from(u16::MAX)))
                .unwrap_or(u16::MAX);
            vitals.mp = vitals.mp_max;
            let stats = &mut combat.stats;
            stats.attack = byte(stats.attack);
            stats.magic = u16::try_from(scale(u32::from(stats.magic), u32::from(u16::MAX)))
                .unwrap_or(u16::MAX);
            stats.dexterity = byte(stats.dexterity);
            stats.luck = byte(stats.luck);
            // Construction doubles the Defense bytes; the byte scales first.
            stats.defense = byte(stats.defense / 2) * 2;
            stats.magic_defense = byte(stats.magic_defense / 2) * 2;
        }
        if !enemy_stats.skill_costs.is_empty() {
            // L4 Suicide must still trigger Chocobuckle on the level 16 and
            // level 36 Chocobos after the party changes level.
            if matches!(enemy_id, 340 | 350) && enemy_stats.skill_costs.contains_key(&0x5a) {
                member.combat.stats.level = scene_stats.level;
            }
            // Leave enough MP for each pending skill. Dragon Zombie can
            // use Shadow Flare before it casts Pandora's Box on death.
            let needed = definition
                .attack_ids
                .iter()
                .flatten()
                .filter_map(|attack| enemy_stats.skill_costs.get(attack))
                .copied()
                .fold(0u16, u16::saturating_add);
            let vitals = &mut member.combat.vitals.0;
            vitals.mp_max = vitals.mp_max.max(needed);
            vitals.mp = vitals.mp_max;
        }
        if enemy_stats.level.is_some() || stat_percent != 100 {
            member.script_stats = Some(ScriptStats::new(
                (&scene_vitals, &scene_stats),
                (&member.combat.vitals.0, &member.combat.stats),
            ));
        }
        combat.members.push(member);
        let reversed = match layout {
            BattleLayout::Preemptive => false,
            BattleLayout::SideAttack
            | BattleLayout::PincerAttack2
            | BattleLayout::SideAttack2
            | BattleLayout::SideAttack3 => actor.position.z >= 0,
            _ => actor.position.z < 0,
        };
        let position = Vec3::new(
            f32::from(actor.position.x),
            -f32::from(actor.position.y),
            -f32::from(actor.position.z),
        ) * BATTLE_SCALE;
        // Native facing 0x800 is half a turn; negative Bevy Y reverses its rotation axis.
        let rotation = Quat::from_rotation_y(if reversed { -PI } else { 0.0 });
        enemies.push(ActorSetup {
            limit_effects: Vec::new(),
            replacements: Vec::new(),
            source: ActorSource::Enemy {
                slot: u8::try_from(index)?,
                enemy: enemy_id,
            },
            model: enemy_id,
            // Enemies show weapon member 0 when their model flags request a weapon.
            weapon: Some(0),
            home: Transform {
                translation: position,
                rotation,
                ..default()
            },
            base_facing: rotation,
            visible: actor.visible,
            eligible: actor.display_eligible,
        });
    }
    let square = matches!(mode, FormationMode::BattleSquare { .. });
    Ok(FormationView {
        stage,
        camera,
        enemies,
        combat,
        layout,
        escapable: square || config.escapable,
        escape_counter: if square { 1 } else { config.escape_counter },
        victory_pose: config.victory_pose,
    })
}
