//! Defines physical mutations and spatial expression queries.
//!
//! Native values retain their world units and narrowing rules. Hosts apply changes
//! synchronously and own physical state; the VM stores no competing position copy.

use crate::entity::EntityRef;
use crate::model::WorldModel;

/// Describes a selected entity's physical change.
#[derive(Debug, Clone)]
pub enum EntityCommand {
    /// Sets byte speed and whether displacement is multiplied by sixteen.
    Speed {
        /// Native displacement magnitude per scripted step.
        value: u8,
        /// Enables the native 0x40 speed flag.
        times_sixteen: bool,
    },
    /// Sets target and movement headings, updating camera target when player.
    Facing(
        /// Native heading units in 0..0x1000.
        u16,
    ),
    /// Replaces coarse X/Z coordinates while preserving the low thirteen bits.
    Mesh {
        /// Native X mesh coordinate before shift by 13.
        x: i32,
        /// Native Z mesh coordinate before shift by 13.
        z: i32,
    },
    /// Replaces low thirteen X/Z coordinate bits while preserving mesh coordinates.
    Local {
        /// Native X units masked to 0x1fff.
        x: u16,
        /// Native Z units masked to 0x1fff.
        z: u16,
    },
    /// Sets the signed vertical-render-offset decrease per scripted movement step.
    OffsetStep(
        /// Native world units per scripted step.
        i8,
    ),
    /// Sets the signed vertical rendering offset without moving terrain position.
    Offset(
        /// Native world units relative to the entity's position.
        i16,
    ),
    /// Restores the previous position using the entity's native movement flags.
    RestorePosition,
    /// Restores the controlled actor to its remembered vehicle return position.
    ReturnPosition,
    /// Selects a forced clip, resets its frame, and chooses hold-last behavior.
    Animation {
        /// Signed native clip selector; zero enables automatic selection.
        clip: i8,
        /// Nonzero repeat permits looping rather than holding the last frame.
        repeat: bool,
    },
    /// Sets movement heading without changing the target facing.
    Direction(
        /// Native heading units in 0..0x1000.
        u16,
    ),
    /// Sets or clears hidden/persistence-suppression flag 0x08.
    Hidden(
        /// Whether selected presentation and ordinary persistence are suppressed.
        bool,
    ),
    /// Sets altitude increase per scripted step and enables native altitude flag 0x80.
    AltitudeStep(
        /// Native vertical world units per scripted step.
        i8,
    ),
    /// Sets native height and enables altitude flag 0x80.
    Altitude(
        /// Native Y coordinate in world units.
        i32,
    ),
    /// Faces an existing model with an additional heading offset.
    FaceModel {
        /// Target entity from active logical-model lookup.
        target: EntityRef,
        /// Signed wrapping heading offset in native turn units.
        offset: i16,
    },
    /// Copies current and previous positions and sets the movement flag.
    CopyPosition(
        /// Source entity whose host state remains authoritative.
        EntityRef,
    ),
    /// Changes the resource identity without resetting physical or animation state.
    Model(
        /// Logical model identity retained by the VM registry.
        WorldModel,
    ),
    /// Selects the player and updates camera facing from its target heading.
    MakePlayer,
    /// Links a retained rider and enables the replacement's visible flag.
    Attach(
        /// Allocated rider removed from active script traversal.
        EntityRef,
    ),
    /// Restores rider position and headings from its former vehicle.
    RestoreRider(
        /// Former vehicle used as the physical source and contact target.
        EntityRef,
    ),
    /// Saves current position with zero height in a point slot.
    SavePoint(
        /// Valid point slot in 0 through 2.
        u8,
    ),
    /// Faces a saved point and updates movement direction.
    FacePoint(
        /// Valid point slot in 0 through 2.
        u8,
    ),
    /// Faces a selected environmental zone and clears extra rotation.
    FaceZone(
        /// Native zone selector; host validates its range.
        i32,
    ),
    /// Puts the player back on its previous position while it stands on triangle special 7.
    ///
    /// The host restores the previous X and Z, and the previous Y of a grounded
    /// player, and clears pending movement. Town faces use special 7, so this
    /// keeps vehicles from crossing towns.
    ResetSpecialMotion,
}

/// Describes the integer result required by a spatial expression.
#[derive(Debug, Clone)]
pub enum SpatialQuery {
    /// Computes wrapped X/Y/Z Manhattan distance to a zone divided by 32.
    ZoneDistance(
        /// Native zone selector, validated by the host.
        i32,
    ),
    /// Computes wrapped X/Y/Z Manhattan distance to an existing model divided by 16.
    ModelDistance(
        /// Existing logical entity; missing-model requests fail before querying.
        EntityRef,
    ),
    /// Computes wrapped X/Z Manhattan distance to a saved point divided by 16.
    PointDistance(
        /// Valid point slot in 0 through 2.
        u8,
    ),
    /// Computes raw-difference heading to a zone in 256 units per turn.
    ZoneHeading(
        /// Native zone selector, validated by the host.
        i32,
    ),
}
