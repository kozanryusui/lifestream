//! Supplies deterministic byte-backed combat state for console AI inspection.
//!
//! The console owns this fixture state and prints accepted side effects. Status
//! copies preserve the fields copied by scripts; visual actor records and ATB
//! scheduling remain outside the console. Random draws use a seeded xorshift stream.

use lifestream_vm_battle::{
    actor::{ActorMask, ActorSlot},
    host::{ActionRequest, BattleHost, TextRequest},
    memory::MemoryAccess,
};

use anyhow::{ensure, Context, Result};
use std::collections::BTreeMap;

/// Owns console memory independently of the engine's combat components.
pub(super) struct MemoryImage {
    /// Sixty global bytes retained across invocations.
    pub globals: [u8; 0x3c],
    /// Ten actor representations, each containing 0x68 script-visible bytes.
    pub statuses: [[u8; 0x68]; 10],
    /// Five persistent field banks, each containing 0x100 bytes.
    pub persistent: [u8; 0x500],
}

/// Supplies console memory, MP lookup and deterministic random draws.
pub(super) struct ConsoleHost {
    /// Fixture values retained until the console exits.
    pub memory: MemoryImage,
    /// Nonzero xorshift state selected by the command-line seed.
    pub random: u32,
    /// Kernel and current collection attack costs, keyed by source identifier.
    pub costs: BTreeMap<u16, u16>,
}

impl ConsoleHost {
    /// Advances the xorshift stream and returns an unsigned draw.
    fn draw(&mut self) -> u32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random
    }
}

impl BattleHost for ConsoleHost {
    /// Reads global fixture bytes synchronously.
    fn read_global(&mut self, access: &MemoryAccess) -> Result<u32> {
        access.read(&self.memory.globals)
    }

    /// Updates global fixture bytes and prints the accepted write.
    fn write_global(&mut self, access: &MemoryAccess, value: u32) -> Result<()> {
        access.write(&mut self.memory.globals, value)?;
        println!("global {access:?} <- {value:#x}");
        Ok(())
    }

    /// Reads the selected actor's fixture combat values.
    fn read_status(&mut self, actor: &ActorSlot, access: &MemoryAccess) -> Result<u32> {
        access.read(
            self.memory
                .statuses
                .get(usize::from(actor))
                .context("console actor is absent")?,
        )
    }

    /// Updates actor fixture values and prints the accepted write.
    fn write_status(&mut self, actor: &ActorSlot, access: &MemoryAccess, value: u32) -> Result<()> {
        access.write(
            self.memory
                .statuses
                .get_mut(usize::from(actor))
                .context("console actor is absent")?,
            value,
        )?;
        println!("actor {} {access:?} <- {value:#x}", usize::from(actor));
        Ok(())
    }

    /// Draws sixteen bits from the console stream.
    fn random_word(&mut self) -> Result<u16> {
        let value = self.draw() as u16;
        println!("random word {value:#06x}");
        Ok(value)
    }

    /// Draws eight bits from the console stream.
    fn random_byte(&mut self) -> Result<u8> {
        let value = self.draw() as u8;
        println!("random byte {value:#04x}");
        Ok(value)
    }

    /// Resolves source MP costs and rejects the unchecked kernel interval.
    fn attack_mp_cost(&mut self, attack: u16) -> Result<u16> {
        ensure!(
            !(128..256).contains(&attack),
            "attack {attack:#x} exceeds kernel attack table"
        );
        Ok(match self.costs.get(&attack) {
            Some(cost) => *cost,
            None => 0,
        })
    }

    /// Prints the action's latched source, targets, command and attack.
    fn queue_action(&mut self, request: ActionRequest) -> Result<()> {
        println!("action {request:?}");
        Ok(())
    }

    /// Prints text with its placeholder values already substituted.
    fn display_text(&mut self, request: TextRequest) -> Result<()> {
        println!(
            "text actor {}: {:02x?}",
            usize::from(&request.actor),
            request.bytes
        );
        Ok(())
    }

    /// Copies the script-visible fields transferred by an actor-state copy.
    fn copy_actor_state(&mut self, destination: &ActorSlot, source: &ActorSlot) -> Result<()> {
        let source_values = *self
            .memory
            .statuses
            .get(usize::from(source))
            .context("console source is absent")?;
        let destination_values = self
            .memory
            .statuses
            .get_mut(usize::from(destination))
            .context("console destination is absent")?;
        for access in [
            MemoryAccess::Dword { byte: 0 },
            MemoryAccess::Word { byte: 0x28 },
            MemoryAccess::Dword { byte: 0x2c },
            MemoryAccess::Dword { byte: 0x44 },
        ] {
            access.write(destination_values, access.read(&source_values)?)?;
        }
        println!(
            "copy actor {} <- {}",
            usize::from(destination),
            usize::from(source)
        );
        Ok(())
    }

    /// Reads a fixture persistent bank byte.
    fn read_persistent_byte(&mut self, index: usize) -> Result<u8> {
        self.memory
            .persistent
            .get(index)
            .cloned()
            .context("console persistent index exceeds banks")
    }

    /// Updates a fixture persistent byte and prints the accepted write.
    fn write_persistent_byte(&mut self, index: usize, value: u8) -> Result<()> {
        *self
            .memory
            .persistent
            .get_mut(index)
            .context("console persistent index exceeds banks")? = value;
        println!("persistent {index:#05x} <- {value:#04x}");
        Ok(())
    }

    /// Records normal elemental response for the console's neutral-affinity fixture.
    fn element_response(&mut self, actors: &ActorMask, elements: u16) -> Result<()> {
        for actor in actors.actors() {
            self.write_status(&actor, &MemoryAccess::Byte { byte: 0x0b }, 3)?;
        }
        self.write_global(&MemoryAccess::Word { byte: 0x0e }, 0)?;
        println!("elements {elements:#06x}: neutral fixture");
        Ok(())
    }
}
