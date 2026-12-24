//! Translates script status access to actor-owned combat components.
//!
//! Each access projects live fields into temporary bytes. Writes check field
//! coverage before committing changed values. Unmapped accesses report errors
//! until their gameplay owner defines their meaning.

use super::history::{AiHistory, ElementResponse};
use crate::actor::pose::{HurtAction, IdlePose, ScriptIdle};
use crate::combatant::{
    affinities::{Affinities, ElementSet},
    enemy::EnemyMember,
    party::PartyMember,
    script_stats::{ScriptStats, StatRange},
    state::{ActorFlags, CombatStats, LiveVitals, TargetProperties},
    status::{StatusSet, StatusState},
};
use crate::outcome::reward::EnemyRewards;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_battle::memory::MemoryAccess;

/// Model size of every actor at battle start, in sixteenths of the ordinary size.
pub(crate) const MODEL_SIZE_ORDINARY: u8 = 0x10;

/// Holds actor status fields that battle scripts read and write without a live owner.
///
/// The component appears on the first script write and lasts until scene teardown;
/// before that, reads see the defaults of [`ScriptScratch::initial`].
#[derive(Component)]
pub(crate) struct ScriptScratch {
    /// Field `0x13` (AI address `0x4098`): the model size in sixteenths of the ordinary
    /// size; starts at [`MODEL_SIZE_ORDINARY`]. A change after a script returns queues a
    /// [`crate::actor::appearance::status::ModelResize`], such as Bomb's growth by 8 at
    /// three quarters and one quarter of its HP.
    pub model_size: u8,
    /// Field `0x34` (AI address `0x41a0`): a script flag, such as Carry Armor's arm
    /// holding a party member; starts at zero.
    pub flag: u32,
    /// Field `0x38` (AI address `0x41c0`): a script value, such as Warning Board's
    /// flag or Sample:H0512's element mask; starts at zero.
    pub value: u32,
    /// Field `0x3c` (AI address `0x41e0`): a script value, such as the Chocobo enemy's
    /// counter mode; starts at zero.
    pub mode: u32,
    /// Field `0x40` (AI address `0x4200`): a script value, such as Soul Fire's links
    /// or Bizarro Sephiroth's counter; starts at zero.
    pub counter: u32,
    /// Field `0x4f` (AI address `0x4278`): the enemy model-point override; `None`
    /// (byte `0xff`) keeps the model's own point. Combat start applies it once to the
    /// first attachment selector.
    pub model_point: Option<u8>,
    /// Field `0x56` (AI address `0x42b0`): the reaction stream a recipient plays on a
    /// miss or a hit without a hurt response; party members start with 8 and enemies
    /// with 2.
    pub miss_reaction: u8,
    /// Field `0x60` (AI address `0x4300`): a stored target mask, used by Carry Armor;
    /// starts at zero.
    pub mask: u16,
    /// Fields `0x58` and `0x5c` (gil and EXP) of a party member, which no engine code
    /// uses for the party; they start at zero.
    pub rewards: [u32; 2],
}

impl ScriptScratch {
    /// Returns the values before the first script write for an enemy or a party member.
    pub(crate) fn initial(enemy: bool) -> Self {
        Self {
            model_size: MODEL_SIZE_ORDINARY,
            flag: 0,
            value: 0,
            mode: 0,
            counter: 0,
            model_point: None,
            miss_reaction: if enemy { 2 } else { 8 },
            mask: 0,
            rewards: [0; 2],
        }
    }
}

/// Projects script-visible fields with a byte-level coverage mask.
struct StatusImage {
    /// Temporary little-endian field values supplied by actor components.
    bytes: [u8; 0x68],
    /// Coverage of fields with an implemented live-state owner.
    known: [bool; 0x68],
}

impl StatusImage {
    /// Writes a projected field and records its supported byte interval.
    fn insert(&mut self, offset: usize, width: usize, value: u32) -> Result<()> {
        let access = match width {
            1 => MemoryAccess::Byte { byte: offset },
            2 => MemoryAccess::Word { byte: offset },
            4 => MemoryAccess::Dword { byte: offset },
            _ => bail!("unsupported AI field width {width}"),
        };
        access.write(&mut self.bytes, value)?;
        self.known
            .get_mut(offset..offset + width)
            .context("AI field exceeds status representation")?
            .fill(true);
        Ok(())
    }

    /// Checks that every byte touched by an access has a gameplay owner.
    fn check(&self, access: &MemoryAccess) -> Result<()> {
        access.read(&self.bytes)?;
        let (byte, width) = match access {
            MemoryAccess::Bit { byte, .. } | MemoryAccess::Byte { byte } => (*byte, 1),
            MemoryAccess::Word { byte } => (*byte, 2),
            MemoryAccess::Dword { byte } => (*byte, 4),
        };
        ensure!(
            self.known
                .get(byte..byte + width)
                .is_some_and(|bytes| bytes.iter().all(|known| *known)),
            "AI status access {access:?} has no gameplay owner"
        );
        Ok(())
    }
}

/// Projects supported live actor fields for a synchronous status access.
fn project(world: &World, entity: Entity) -> Result<StatusImage> {
    let statuses = world
        .get::<StatusState>(entity)
        .context("AI actor has no statuses")?;
    let flags = world
        .get::<ActorFlags>(entity)
        .context("AI actor has no flags")?;
    let stats = world
        .get::<CombatStats>(entity)
        .context("AI actor has no combat stats")?;
    let vitals = world
        .get::<LiveVitals>(entity)
        .context("AI actor has no vitals")?;
    let ranges = world.get::<ScriptStats>(entity);
    let script = |value: u32, range: fn(&ScriptStats) -> &StatRange| {
        ranges.map_or(value, |ranges| range(ranges).script(value))
    };
    let properties = world
        .get::<TargetProperties>(entity)
        .context("AI actor has no target properties")?;
    let mut image = StatusImage {
        bytes: [0; 0x68],
        known: [false; 0x68],
    };
    for (offset, width, value) in [
        (0, 4, u32::from(&statuses.current)),
        (4, 4, u32::from(flags)),
        (9, 1, u32::from(stats.level)),
        (
            0xd,
            1,
            script(u32::from(stats.attack), |ranges| &ranges.attack),
        ),
        (
            0xe,
            1,
            script(u32::from(stats.magic), |ranges| &ranges.magic),
        ),
        (0xf, 1, u32::from(stats.evasion)),
        (0x12, 1, u32::from(properties.back_multiplier)),
        (
            0x14,
            1,
            script(u32::from(stats.dexterity), |ranges| &ranges.dexterity),
        ),
        (0x15, 1, u32::from(stats.luck)),
        (
            0x20,
            2,
            script(u32::from(stats.defense), |ranges| &ranges.defense),
        ),
        (
            0x22,
            2,
            script(u32::from(stats.magic_defense), |ranges| {
                &ranges.magic_defense
            }),
        ),
        (0x28, 2, u32::from(vitals.0.mp)),
        (0x2a, 2, u32::from(vitals.0.mp_max)),
        (0x2c, 4, script(vitals.0.hp, |ranges| &ranges.hp)),
        (0x30, 4, script(vitals.0.hp_max, |ranges| &ranges.hp)),
        (0x44, 4, u32::from(&statuses.previous)),
        (0x4e, 1, u32::from(properties.row)),
    ] {
        image.insert(offset, width, value)?;
    }
    if let Some(enemy) = world.get::<EnemyMember>(entity) {
        image.insert(8, 1, u32::from(enemy.group))?;
        image.insert(0xc, 1, u32::from(enemy.ordinal))?;
        image.insert(0x24, 2, u32::from(enemy.enemy))?;
    }
    if let Some(rewards) = world.get::<EnemyRewards>(entity) {
        image.insert(0x58, 4, rewards.gil)?;
        image.insert(0x5c, 4, rewards.experience)?;
    } else if let Some(scratch) = world.get::<ScriptScratch>(entity) {
        image.insert(0x58, 4, scratch.rewards[0])?;
        image.insert(0x5c, 4, scratch.rewards[1])?;
    } else {
        image.insert(0x58, 4, 0)?;
        image.insert(0x5c, 4, 0)?;
    }
    if let Some(party) = world.get::<PartyMember>(entity) {
        image.insert(8, 1, u32::from(party.initial.character_id.to_raw()))?;
        image.insert(
            0xc,
            1,
            u32::from(party.initial.character_id.to_raw()) + 0x10,
        )?;
        image.insert(0x24, 2, 0)?;
    }
    if let Some(history) = world.get::<AiHistory>(entity) {
        for (offset, value) in [
            (0x18, history.targets),
            (0x1a, history.successful),
            (0x1c, history.flag_clear),
            (0x1e, history.flag_set),
        ] {
            image.insert(offset, 2, u32::from(value))?;
        }
    }
    if let Some(hurt) = world.get::<HurtAction>(entity) {
        image.insert(0x11, 1, u32::from(hurt.selector))?;
    }
    // Enemy scripts read their own idle request, which the model shows later.
    if let Some(script) = world.get::<ScriptIdle>(entity) {
        image.insert(0x10, 1, u32::from(script.selector))?;
    } else if let Some(pose) = world.get::<IdlePose>(entity) {
        image.insert(0x10, 1, u32::from(pose.selector))?;
    }
    if let Some(response) = world.get::<ElementResponse>(entity) {
        image.insert(0xb, 1, u32::from(response.category))?;
    }
    let enemy = world.get::<EnemyMember>(entity).is_some();
    let initial = ScriptScratch::initial(enemy);
    let scratch = world.get::<ScriptScratch>(entity).unwrap_or(&initial);
    image.insert(0x13, 1, u32::from(scratch.model_size))?;
    image.insert(0x34, 4, scratch.flag)?;
    image.insert(0x38, 4, scratch.value)?;
    image.insert(0x3c, 4, scratch.mode)?;
    image.insert(0x40, 4, scratch.counter)?;
    if let Some(affinities) = world.get::<Affinities>(entity) {
        image.insert(0x26, 2, u32::from(u16::from(&affinities.extra_absorb)))?;
    }
    image.insert(0x4f, 1, u32::from(scratch.model_point.unwrap_or(0xff)))?;
    image.insert(0x56, 1, u32::from(scratch.miss_reaction))?;
    image.insert(0x60, 2, u32::from(scratch.mask))?;
    Ok(image)
}

/// Reads supported status fields from their live actor components.
pub(crate) fn read(world: &World, entity: Entity, access: &MemoryAccess) -> Result<u32> {
    let image = project(world, entity)?;
    image.check(access)?;
    access.read(&image.bytes)
}

/// Commits a supported status write before subsequent script operations.
///
/// Resource writes preserve script values, including values above current maxima.
/// Character/group selectors and party identity bytes remain read-only until
/// their presentation owner accepts changes.
pub(crate) fn write(
    world: &mut World,
    entity: Entity,
    access: &MemoryAccess,
    value: u32,
) -> Result<()> {
    let mut image = project(world, entity)?;
    image.check(access)?;
    let before = image.bytes;
    access.write(&mut image.bytes, value)?;
    ensure!(
        image.bytes.get(8) == before.get(8),
        "AI actor identity writes require their presentation owner"
    );
    if world.get::<EnemyMember>(entity).is_none() {
        ensure!(
            image.bytes.get(0xc) == before.get(0xc)
                && image.bytes.get(0x24..0x26) == before.get(0x24..0x26),
            "AI party identity writes require their presentation owner"
        );
    }
    let fields = [
        (0, 4),
        (4, 4),
        (8, 1),
        (9, 1),
        (0xb, 1),
        (0xc, 1),
        (0xd, 1),
        (0xe, 1),
        (0xf, 1),
        (0x10, 1),
        (0x11, 1),
        (0x12, 1),
        (0x13, 1),
        (0x14, 1),
        (0x15, 1),
        (0x18, 2),
        (0x1a, 2),
        (0x1c, 2),
        (0x1e, 2),
        (0x20, 2),
        (0x22, 2),
        (0x24, 2),
        (0x26, 2),
        (0x28, 2),
        (0x2a, 2),
        (0x2c, 4),
        (0x30, 4),
        (0x34, 4),
        (0x38, 4),
        (0x3c, 4),
        (0x40, 4),
        (0x44, 4),
        (0x4e, 1),
        (0x4f, 1),
        (0x56, 1),
        (0x58, 4),
        (0x5c, 4),
        (0x60, 2),
    ];
    for (offset, width) in fields {
        let range = offset..offset + width;
        if image.bytes.get(range.clone()) == before.get(range) {
            continue;
        }
        let field = match width {
            1 => MemoryAccess::Byte { byte: offset },
            2 => MemoryAccess::Word { byte: offset },
            _ => MemoryAccess::Dword { byte: offset },
        };
        let value = field.read(&image.bytes)?;
        let value = world
            .get::<ScriptStats>(entity)
            .and_then(|ranges| match offset {
                0xd => Some(&ranges.attack),
                0xe => Some(&ranges.magic),
                0x14 => Some(&ranges.dexterity),
                0x20 => Some(&ranges.defense),
                0x22 => Some(&ranges.magic_defense),
                0x2c | 0x30 => Some(&ranges.hp),
                _ => None,
            })
            .map_or(value, |range| range.live(value));
        match offset {
            0x26 => {
                world
                    .get_mut::<Affinities>(entity)
                    .context("AI affinities disappeared")?
                    .extra_absorb = ElementSet::from(value as u16);
            }
            0x13 | 0x34 | 0x38 | 0x3c | 0x40 | 0x4f | 0x56 | 0x60 => {
                let enemy = world.get::<EnemyMember>(entity).is_some();
                let mut entry = world.entity_mut(entity);
                let mut scratch = entry
                    .entry::<ScriptScratch>()
                    .or_insert_with(|| ScriptScratch::initial(enemy))
                    .into_mut();
                match offset {
                    0x13 => scratch.model_size = value as u8,
                    0x34 => scratch.flag = value,
                    0x38 => scratch.value = value,
                    0x3c => scratch.mode = value,
                    0x40 => scratch.counter = value,
                    0x4f => scratch.model_point = Some(value as u8).filter(|point| *point != 0xff),
                    0x56 => scratch.miss_reaction = value as u8,
                    _ => scratch.mask = value as u16,
                }
            }
            0x58 | 0x5c => {
                let index = usize::from(offset == 0x5c);
                if let Some(mut rewards) = world.get_mut::<EnemyRewards>(entity) {
                    if index == 0 {
                        rewards.gil = value;
                    } else {
                        rewards.experience = value;
                    }
                } else {
                    let mut entry = world.entity_mut(entity);
                    let mut scratch = entry
                        .entry::<ScriptScratch>()
                        .or_insert_with(|| ScriptScratch::initial(false))
                        .into_mut();
                    if let Some(field) = scratch.rewards.get_mut(index) {
                        *field = value;
                    }
                }
            }
            0 | 0x44 => {
                let mut statuses = world
                    .get_mut::<StatusState>(entity)
                    .context("AI statuses disappeared")?;
                if offset == 0 {
                    statuses.current = StatusSet::from(value);
                } else {
                    statuses.previous = StatusSet::from(value);
                }
            }
            4 => {
                *world
                    .get_mut::<ActorFlags>(entity)
                    .context("AI flags disappeared")? = ActorFlags::from(value);
            }
            0x11 => {
                world
                    .get_mut::<HurtAction>(entity)
                    .context("AI hurt action disappeared")?
                    .selector = value as u8;
            }
            0x10 => {
                if let Some(mut script) = world.get_mut::<ScriptIdle>(entity) {
                    script.selector = value as u8;
                } else {
                    world
                        .get_mut::<IdlePose>(entity)
                        .context("AI idle pose disappeared")?
                        .selector = value as u8;
                }
            }
            0xc | 0x24 => {
                let mut enemy = world
                    .get_mut::<EnemyMember>(entity)
                    .context("AI enemy identity disappeared")?;
                if offset == 0xc {
                    enemy.ordinal = value as u8;
                } else {
                    enemy.enemy = value as u16;
                }
            }
            0xb => {
                world
                    .get_mut::<ElementResponse>(entity)
                    .context("AI response disappeared")?
                    .category = value as u8
            }
            9 | 0xd | 0xe | 0xf | 0x14 | 0x15 | 0x20 | 0x22 => {
                let mut stats = world
                    .get_mut::<CombatStats>(entity)
                    .context("AI stats disappeared")?;
                match offset {
                    9 => stats.level = value as u8,
                    0xd => stats.attack = value as u16,
                    0xe => stats.magic = value as u16,
                    0xf => stats.evasion = value as u16,
                    0x14 => stats.dexterity = value as u16,
                    0x15 => stats.luck = value as u16,
                    0x20 => stats.defense = value as u16,
                    _ => stats.magic_defense = value as u16,
                }
            }
            0x12 | 0x4e => {
                let mut properties = world
                    .get_mut::<TargetProperties>(entity)
                    .context("AI target properties disappeared")?;
                if offset == 0x12 {
                    properties.back_multiplier = value as u8;
                } else {
                    properties.row = value as u16;
                }
            }
            0x18 | 0x1a | 0x1c | 0x1e => {
                let mut history = world
                    .get_mut::<AiHistory>(entity)
                    .context("AI history disappeared")?;
                match offset {
                    0x18 => history.targets = value as u16,
                    0x1a => history.successful = value as u16,
                    0x1c => history.flag_clear = value as u16,
                    _ => history.flag_set = value as u16,
                }
            }
            0x28 | 0x2a | 0x2c | 0x30 => {
                let mut vitals = world
                    .get_mut::<LiveVitals>(entity)
                    .context("AI vitals disappeared")?;
                match offset {
                    0x28 => vitals.0.mp = value as u16,
                    0x2a => vitals.0.mp_max = value as u16,
                    0x2c => vitals.0.hp = value,
                    _ => vitals.0.hp_max = value,
                }
            }
            _ => bail!("AI field has no write owner"),
        }
    }
    Ok(())
}
