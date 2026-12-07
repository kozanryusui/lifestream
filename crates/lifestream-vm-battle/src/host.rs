//! Defines synchronous combat and persistent-state operations requested by AI.
//!
//! Battle orchestration implements this interface over its combat state. Reads
//! observe prior writes in the invocation. Queued actions and text retain their
//! invocation-time targets and parameters when the host accepts them.

use crate::{
    actor::{ActorMask, ActorSlot},
    memory::MemoryAccess,
};

use anyhow::Result;

/// Supplies an AI-requested action with invocation-time actor and target selection.
#[derive(Debug, Clone)]
pub struct ActionRequest {
    /// Actor selected from the current actor mask at global address 0x2060.
    pub actor: ActorSlot,
    /// Target lanes latched from global address 0x2070.
    pub targets: ActorMask,
    /// Unsigned 16-bit source command identifier.
    pub command: u16,
    /// Unsigned 16-bit source attack identifier.
    pub attack: u16,
}

/// Supplies inline battle text with its invocation-time parameter words.
#[derive(Debug, Clone)]
pub struct TextRequest {
    /// Actor executing the text instruction, retained for action ordering.
    pub actor: ActorSlot,
    /// Encoded game text with placeholder words substituted and a terminating 0xff byte.
    pub bytes: Vec<u8>,
}

/// Supplies live state and side effects to battle AI execution.
///
/// Every method completes synchronously and returns errors for unsupported
/// accesses. Writes remain applied if a later instruction faults. Implementations
/// own random state, combat values, persistent bytes and output queues.
pub trait BattleHost {
    /// Reads an access within the sixty script-visible global bytes.
    fn read_global(&mut self, access: &MemoryAccess) -> Result<u32>;
    /// Writes global bits before subsequent instructions or requests consume them.
    fn write_global(&mut self, access: &MemoryAccess, value: u32) -> Result<()>;
    /// Reads an actor's script-visible combat representation.
    fn read_status(&mut self, actor: &ActorSlot, access: &MemoryAccess) -> Result<u32>;
    /// Updates combat fields through their script-visible representation.
    fn write_status(&mut self, actor: &ActorSlot, access: &MemoryAccess, value: u32) -> Result<()>;
    /// Advances the session random stream and returns sixteen random bits.
    fn random_word(&mut self) -> Result<u16>;
    /// Advances the session random stream and returns eight random bits.
    fn random_byte(&mut self) -> Result<u8>;
    /// Resolves a kernel or scene attack's MP cost, returning zero for absent IDs.
    fn attack_mp_cost(&mut self, attack: u16) -> Result<u16>;
    /// Queues an action whose actor, targets and operands are already latched.
    fn queue_action(&mut self, request: ActionRequest) -> Result<()>;
    /// Queues text whose inline bytes and parameter words are already latched.
    fn display_text(&mut self, request: TextRequest) -> Result<()>;
    /// Copies combat state and queues the destination actor's status presentation refresh.
    ///
    /// Execution visits sources and destinations in ascending lane order. The host
    /// links the source actor to its destination and enables the source's death resistance.
    fn copy_actor_state(&mut self, destination: &ActorSlot, source: &ActorSlot) -> Result<()>;
    /// Reads a byte from the five persistent field banks at linear index 0..0x500.
    fn read_persistent_byte(&mut self, index: usize) -> Result<u8>;
    /// Writes a byte to the five persistent field banks at linear index 0..0x500.
    fn write_persistent_byte(&mut self, index: usize, value: u8) -> Result<()>;
    /// Updates selected actors' element response and the global nonnormal target mask.
    ///
    /// The first overlapping response category wins; category 3 means normal.
    fn element_response(&mut self, actors: &ActorMask, elements: u16) -> Result<()>;
}
