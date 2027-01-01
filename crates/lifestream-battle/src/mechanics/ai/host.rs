//! Supplies synchronous ECS combat operations to battle AI execution.
//!
//! Invocations borrow the world and accepted scene root. Reads observe earlier
//! writes; output requests retain their invocation priority and operands. Gameplay
//! random draws use the scene stream. Persistent byte access uses the field banks.

use super::{
    catalog::SceneActions,
    globals::AiGlobals,
    history::{AiHistory, ElementResponse},
    output::{AiOutput, AiOutputs, ScheduledOutput},
    spawn::AiFormation,
    status,
};
use crate::checks::ExtraDrops;
use crate::combatant::affinities::{ElementSet, ResponseCategory};
use crate::{
    action::target::TargetRelations,
    combatant::{
        affinities::Affinities,
        modifiers::StatModifiers,
        state::{ActorFlags, AiActor, LiveVitals},
        status::StatusState,
        ActorIdentity,
    },
    presentation::resources::DisplayedActor,
    random::BattleRandom,
    status::StatusTimers,
    turn::command::{SchedulingClass, PENDING_CAPACITY},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_state::BankId;
use lifestream_vm_battle::{
    actor::{ActorMask, ActorSlot},
    host::{ActionRequest, BattleHost, TextRequest},
    memory::MemoryAccess,
};
use rand::RngExt;

/// Borrows live combat owners for an AI invocation.
pub(crate) struct CombatHost<'world> {
    /// World containing the accepted roster and persistent game memory.
    pub world: &'world mut World,
    /// Scene root owning globals, random draws and output requests.
    pub root: Entity,
    /// Invocation priority retained by every accepted output.
    pub class: SchedulingClass,
}

impl CombatHost<'_> {
    /// Resolves a live actor entity from its checked script lane.
    pub(super) fn actor(&mut self, lane: &ActorSlot) -> Option<Entity> {
        let mut actors = self.world.query::<(Entity, &AiActor)>();
        actors
            .iter(self.world)
            .find_map(|(entity, actor)| (&actor.slot == lane).then_some(entity))
    }

    /// Retains a side effect after checking the scene's pending-output capacity.
    fn push(&mut self, output: AiOutput) -> Result<()> {
        let mut outputs = self
            .world
            .get_mut::<AiOutputs>(self.root)
            .context("AI outputs are absent")?;
        ensure!(
            outputs.pending.len() < PENDING_CAPACITY,
            "AI output capacity is exhausted"
        );
        outputs.pending.push_back(ScheduledOutput {
            class: self.class.clone(),
            output,
        });
        Ok(())
    }
}

/// Maps a bounded linear persistent index into its field-bank owner.
fn persistent_address(index: usize) -> Result<(BankId, u8)> {
    let bank = match index / 0x100 {
        0 => BankId::Bank1U8,
        1 => BankId::Bank2U8,
        2 => BankId::Bank3U8,
        3 => BankId::Bank4U8,
        4 => BankId::Bank5U8,
        _ => bail!("AI persistent index {index:#x} exceeds five banks"),
    };
    Ok((bank, (index % 0x100) as u8))
}

impl BattleHost for CombatHost<'_> {
    /// Reads retained script globals synchronously.
    fn read_global(&mut self, access: &MemoryAccess) -> Result<u32> {
        access.read(
            &self
                .world
                .get::<AiGlobals>(self.root)
                .context("AI globals are absent")?
                .bytes,
        )
    }

    /// Writes globals before subsequent script instructions consume them.
    fn write_global(&mut self, access: &MemoryAccess, value: u32) -> Result<()> {
        access.write(
            &mut self
                .world
                .get_mut::<AiGlobals>(self.root)
                .context("AI globals are absent")?
                .bytes,
            value,
        )
    }

    /// Reads live combat fields or empty-lane sentinel values.
    fn read_status(&mut self, actor: &ActorSlot, access: &MemoryAccess) -> Result<u32> {
        if let Some(entity) = self.actor(actor) {
            return status::read(self.world, entity, access);
        }
        let mut empty = [0; 0x68];
        for (byte, value) in [(8, 0xff), (0x4f, 0xff)] {
            MemoryAccess::Byte { byte }.write(&mut empty, value)?;
        }
        for byte in [0x24, 0x52] {
            MemoryAccess::Word { byte }.write(&mut empty, u32::from(u16::MAX))?;
        }
        access.read(&empty)
    }

    /// Applies actor-owned writes before later instructions execute.
    fn write_status(&mut self, actor: &ActorSlot, access: &MemoryAccess, value: u32) -> Result<()> {
        let entity = self
            .actor(actor)
            .context("AI status write selects an absent actor")?;
        status::write(self.world, entity, access, value)
    }

    /// Advances the battle gameplay stream for a sixteen-bit draw.
    fn random_word(&mut self) -> Result<u16> {
        Ok(self
            .world
            .get_mut::<BattleRandom>(self.root)
            .context("AI random stream is absent")?
            .rng
            .random())
    }

    /// Advances the battle gameplay stream for an eight-bit draw.
    fn random_byte(&mut self) -> Result<u8> {
        Ok(self
            .world
            .get_mut::<BattleRandom>(self.root)
            .context("AI random stream is absent")?
            .rng
            .random())
    }

    /// Resolves bounded kernel or scene MP costs by actual attack identity.
    fn attack_mp_cost(&mut self, attack: u16) -> Result<u16> {
        if (0x80..0x100).contains(&attack) || attack == u16::MAX {
            return Ok(0);
        }
        let definition = if attack < 0x80 {
            self.world
                .get_resource::<ItemCatalog>()
                .and_then(|catalog| catalog.kernel_action(attack))
        } else {
            self.world
                .get::<SceneActions>(self.root)
                .and_then(|actions| actions.attacks.iter().find(|entry| entry.id == attack))
                .map(|entry| &entry.definition)
        };
        Ok(definition.map_or(0, |definition| definition.mp_cost))
    }

    /// Retains an action's invocation-time actor, targets and logical attack ID.
    fn queue_action(&mut self, request: ActionRequest) -> Result<()> {
        let entity = self
            .actor(&request.actor)
            .context("AI action selects an absent actor")?;
        let targets = u16::from(&request.targets);
        let defend = request.command == 0x13;
        self.push(AiOutput::Action(request))?;
        self.world
            .get_mut::<AiHistory>(entity)
            .context("AI actor history is absent")?
            .targets = targets;
        if usize::from(&self.class) >= 2 {
            let mut flags = self
                .world
                .get_mut::<ActorFlags>(entity)
                .context("AI actor flags are absent")?;
            flags.defending = defend;
        }
        Ok(())
    }

    /// Retains encoded text and substituted parameter words in invocation order.
    fn display_text(&mut self, request: TextRequest) -> Result<()> {
        let argument = self
            .world
            .get::<AiOutputs>(self.root)
            .context("AI outputs are absent")?
            .next_text_argument
            & 0x3f;
        self.push(AiOutput::Text { request, argument })?;
        self.world
            .get_mut::<AiOutputs>(self.root)
            .context("AI outputs disappeared")?
            .next_text_argument = argument.wrapping_add(1) & 0x3f;
        Ok(())
    }

    /// Copies combat state to the destination and links the source to it.
    ///
    /// The source keeps selections aimed at it through its replacement link and
    /// gains Death protection. The destination receives HP, MP, statuses, the
    /// Reflect count, stat percentages and timed-status durations, and its displayed
    /// values refresh. Timer rates and periodic HP follow from the copied statuses.
    fn copy_actor_state(&mut self, destination: &ActorSlot, source: &ActorSlot) -> Result<()> {
        let target = self
            .actor(destination)
            .context("AI state transfer destination is absent")?;
        let origin = self
            .actor(source)
            .context("AI state transfer source is absent")?;
        let target_id = self
            .world
            .get::<ActorIdentity>(target)
            .context("AI state transfer destination identity is absent")?
            .id;
        self.world
            .get_mut::<TargetRelations>(origin)
            .context("AI state transfer source relations are absent")?
            .replacement = Some(target_id);
        self.world
            .get_mut::<Affinities>(origin)
            .context("AI state transfer source affinities are absent")?
            .protection
            .insert(&StatusEffect::Death);
        let vitals = self
            .world
            .get::<LiveVitals>(origin)
            .context("AI state transfer source vitals are absent")?;
        let (hp, mp) = (vitals.0.hp, vitals.0.mp);
        let statuses = self
            .world
            .get::<StatusState>(origin)
            .context("AI state transfer source statuses are absent")?
            .clone();
        let modifiers = *self
            .world
            .get::<StatModifiers>(origin)
            .context("AI state transfer source percentages are absent")?;
        let durations = self
            .world
            .get::<StatusTimers>(origin)
            .context("AI state transfer source timers are absent")?
            .remaining;
        let mut vitals = self
            .world
            .get_mut::<LiveVitals>(target)
            .context("AI state transfer destination vitals are absent")?;
        vitals.0.hp = hp;
        vitals.0.mp = mp;
        let vitals = vitals.clone();
        self.world.entity_mut(target).insert(modifiers);
        self.world
            .get_mut::<StatusTimers>(target)
            .context("AI state transfer destination timers are absent")?
            .remaining = durations;
        let current = statuses.current;
        self.world.entity_mut(target).insert(statuses);
        if let Some(mut displayed) = self.world.get_mut::<DisplayedActor>(target) {
            displayed.snapshot.vitals = vitals.0;
            displayed.detail = current;
            displayed.snapshot.statuses = current;
            displayed.refreshes = displayed.refreshes.wrapping_add(1);
        }
        Ok(())
    }

    /// Reads the selected persistent field-bank byte.
    fn read_persistent_byte(&mut self, index: usize) -> Result<u8> {
        let (bank, address) = persistent_address(index)?;
        let value = self
            .world
            .get_resource::<GameMemory>()
            .context("AI persistent memory is absent")?
            .memory
            .read_u8(&bank, address);
        // Dragon Zombie tests bit 0 of byte 94 before it casts Pandora's
        // Box on death. Allow a retry until the party wins the reward.
        if index == 94
            && self
                .world
                .get::<AiFormation>(self.root)
                .is_some_and(|formation| matches!(formation.id.value, 881 | 901 | 903))
            && self
                .world
                .get_resource::<ExtraDrops>()
                .is_some_and(|drops| drops.skills.contains_key(&0x5f))
        {
            return Ok(value & !1);
        }
        Ok(value)
    }

    /// Writes the selected persistent byte before the next script operation.
    fn write_persistent_byte(&mut self, index: usize, value: u8) -> Result<()> {
        let (bank, address) = persistent_address(index)?;
        self.world
            .get_resource_mut::<GameMemory>()
            .context("AI persistent memory is absent")?
            .memory
            .write_u8(&bank, address, value);
        Ok(())
    }

    /// Stores selected actors' elemental categories and the nonnormal target mask.
    fn element_response(&mut self, actors: &ActorMask, elements: u16) -> Result<()> {
        let elements = ElementSet::from(elements);
        let mut nonnormal = 0u16;
        for lane in actors.actors() {
            let Some(entity) = self.actor(&lane) else {
                continue;
            };
            let category = self
                .world
                .get::<Affinities>(entity)
                .context("AI actor affinities are absent")?
                .element_response(&elements);
            self.world
                .get_mut::<ElementResponse>(entity)
                .context("AI element response is absent")?
                .category = category.index() as u8;
            if category != ResponseCategory::Normal {
                nonnormal |= 1u16 << usize::from(&lane);
            }
        }
        self.write_global(&MemoryAccess::Word { byte: 0xe }, u32::from(nonnormal))
    }
}
