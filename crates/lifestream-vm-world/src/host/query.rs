//! Names lazy world variables and resolved event inputs.
//!
//! Queries read host state at operand consumption. Event feedback retains the
//! previous resolved terrain/contact state until the owning world phase replaces it.

use crate::entity::EntityRef;
use lifestream_formats::world::terrain::attributes::TriangleSpecial;

/// Identifies host-owned system values and wait predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemVariable {
    /// Index 0: selected X mesh coordinate, arithmetic position shift by 13.
    MeshX,
    /// Index 1: selected Z mesh coordinate, arithmetic position shift by 13.
    MeshZ,
    /// Index 2: selected X coordinate masked to 0x1fff native units.
    LocalX,
    /// Index 3: selected Z coordinate masked to 0x1fff native units.
    LocalZ,
    /// Index 4: selected target heading in 256 units per turn.
    Facing,
    /// Index 5: incoming module context, 0 field, 1 battle, 2 other.
    ArrivalContext,
    /// Index 6: incoming destination, independent of battle argument.
    ArrivalDestination,
    /// Index 7: camera low two bits and minimap bits 2 through 3.
    CameraModes,
    /// Index 9: encounter-selected chocobo rating.
    ChocoboRating,
    /// Index 0x0a: persistent encounter flag bit 3 as zero or one.
    EncounterFlag,
    /// Index 0x0b: Midgar Zolom swamp-entry side, 1 when the last step from grass onto
    /// swamp happened east of world X `0x36000`.
    ZolomEnteredEast,
    /// Index 0x0c: signed choice result, negative while active.
    Choice,
    /// Index 0x0d: selected triangle attribute bits 5 through 7.
    TriangleSpecial,
    /// Index 0x0e: party leader model selector in 0 through 2.
    Leader,
    /// Index 0x10: consumes the next byte from the world RNG stream.
    RandomByte,
    /// Index 0x11: first newly added character ID plus 0x20, or zero.
    AddedFirst,
    /// Index 0x12: second newly added character ID plus 0x20, or zero.
    AddedSecond,
    /// Index 0x13: first removed character ID plus 0x20, or zero.
    RemovedFirst,
    /// Index 0x14: second removed character ID plus 0x20, or zero.
    RemovedSecond,
    /// Reports whether window 0 is active, including pending open/close work.
    DialogActive,
    /// Reports whether the chocobo sequence is in state 2 or 3.
    ChocoboReady,
    /// Reports whether any chocobo sequence actor remains active.
    ChocoboActorsActive,
}

/// Supplies a player's resolved mesh-trigger candidate.
#[derive(Debug, Clone)]
pub struct MeshContact {
    /// Row-major canonical mesh index in the 36 by 28 native grid.
    pub mesh: u16,
    /// Three-bit triangle classification, retained independently of mesh identity.
    pub special: TriangleSpecial,
    /// Whether hidden, airborne, and submarine-clearance gates allow dispatch.
    pub eligible: bool,
}

/// Supplies resolved event feedback for the VM scheduling phase.
#[derive(Debug, Clone, Default)]
pub struct EventFeedback {
    /// Player terrain contact from the previous terrain-resolution phase.
    pub mesh: Option<MeshContact>,
    /// Contact pairs from acting entity to contacted entity, valid for this session.
    pub contacts: Vec<(EntityRef, EntityRef)>,
    /// Whether native player-control gates permit contact event requests.
    pub control_enabled: bool,
    /// Whether Confirm (input bit 0x20) is held in the fixed input snapshot.
    ///
    /// A contact requests event 4 instead of event 3 while it is held; a new
    /// press is not required.
    pub confirm_held: bool,
}
