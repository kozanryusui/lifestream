//! Defines effect anchor sampling and camera-ray placement.
//!
//! Definitions select invocation positions, live model points or captured slots.
//! Fixed execution owns sampling and retained placement. Ground projection and
//! radial policies apply after source selection; rendering resolves the ray
//! against the current camera.

use super::{ActorSlot, FrameSlot, ModelSlot};

use anyhow::{ensure, Result};
use bevy::prelude::*;

/// Links per-tick draws of an invocation's recipient branch into one moving object.
///
/// A keyed [`super::ParticleRecipe`] or [`super::MeshRecipe`] born on the
/// battle frame after the last shown frame of an earlier draw with the same key
/// starts its interpolation from that draw's last pose. Effects that redraw a
/// moving object on every frame use it, so the object moves smoothly between
/// battle frames. A sprite pose is its anchor, camera-local offset, radial
/// offset, roll and scale. A keyed particle burst must have at most one
/// particle that shows for one battle frame and does not move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContinuityKey(
    /// Definition-owned identity shared by the draws of one moving object.
    pub u16,
);

/// Identifies a visual pose published within an invocation's recipient branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct VisualSlot(
    /// Definition-owned identity replaced when another visual publishes this slot.
    pub usize,
);

/// Selects an actor model point when an anchor samples.
#[derive(Clone, Debug)]
pub enum PointSelection {
    /// Selects a model-catalog point by its zero-based index.
    Index(
        /// Definition-owned model point index, including implicit motion root at zero.
        usize,
    ),
    /// Selects the point named by an actor's package-defined attachment selector.
    Attachment(
        /// Definition-owned zero-based selector index in `0..16`; zero selects the first attachment.
        usize,
    ),
    /// Selects the point whose index the acting actor's attachment selector names.
    ///
    /// The anchored actor supplies the model points and the acting actor
    /// supplies the selector, so a recipient anchor can use the source's point
    /// index. An index outside the anchored actor's points selects the motion
    /// root at index zero.
    SourceAttachment(
        /// Definition-owned zero-based selector index of the acting actor in `0..16`.
        usize,
    ),
    /// Selects a point uniformly from the actor's published model points.
    Random,
    /// Selects the root of the actor's weapon, which follows the weapon motion beneath placement.
    ///
    /// The weapon frame uses Bevy axes: native local `(x, y, z)` converts to `(x, -y, -z)`
    /// at the battle scale. Actors without weapon geometry fault the operation.
    Weapon,
    /// Selects the actor placement, whose world position is the actor's base position.
    ///
    /// Its world Y is the actor's base height, which formation placement can raise above the ground.
    Placement,
}

/// Identifies an invocation-owned captured placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AnchorSlot(
    /// Definition-owned identity written by capture operations before use.
    pub usize,
);

/// Identifies a battle-scoped placement that outlives the invocation that saves it.
///
/// [`EffectOperation::ShareAnchor`](super::EffectOperation::ShareAnchor) writes
/// the slot on the battle scene; [`AnchorSource::Shared`] reads it in this or a
/// later invocation. A write replaces the earlier value. The value stays until
/// the next write or until the battle scene ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SharedSlot(
    /// Definition-owned identity that the writing and the reading effects agree on.
    pub usize,
);

/// Selects a position source for an effect operation.
#[derive(Clone, Debug, Default)]
pub enum AnchorSource {
    /// Uses the invocation's captured world position and radial offset.
    #[default]
    Invocation,
    /// Captures a point and placement orientation from a saved coordinate frame.
    Frame {
        /// Definition-owned slot; recipient-local frames take precedence over global frames.
        slot: FrameSlot,
        /// Definition-owned frame-local point in Bevy world units.
        point: Vec3,
    },
    /// Captures a point on an invocation-owned auxiliary model.
    ///
    /// Recipient-local slots take precedence over global slots. The model must
    /// pass fixed point publication before sampling; births require a later tick.
    ModelPoint {
        /// Definition-owned instance slot created before this operation's fixed update.
        model: ModelSlot,
        /// Definition-owned selection from the model's published point list.
        point: PointSelection,
        /// Definition-owned offset in the point's local frame, in Bevy units that scale with the point.
        ///
        /// Joint frames use Bevy-converted axes, so a native local offset `(x, y, z)` converts to `(x, -y, -z) * 0.01`.
        local: Vec3,
    },
    /// Captures an actor model point at birth; sprite placement also retains its negative radial extent.
    ActorPoint {
        /// Definition-owned actor slot resolved by the invocation's caller.
        actor: ActorSlot,
        /// Definition-owned selection from the actor's fixed model-point list.
        point: PointSelection,
        /// Definition-owned offset in the point's frame, in Bevy units that scale with the point.
        ///
        /// Joint frames use Bevy-converted axes, so a native local offset `(x, y, z)` converts to `(x, -y, -z) * 0.01`.
        local: Vec3,
    },
    /// Captures a model point on the current recipient branch's actor.
    RecipientPoint {
        /// Definition-owned selection resolved when the operation executes.
        point: PointSelection,
    },
    /// Captures a model point on a living target bound when the effect started.
    LivingPoint {
        /// Definition-owned index into the living targets in ascending identity order.
        index: usize,
        /// Definition-owned selection resolved when the operation executes.
        point: PointSelection,
    },
    /// Captures a model point on the action's source actor.
    SourcePoint {
        /// Definition-owned selection resolved when the operation executes.
        point: PointSelection,
    },
    /// Captures an offset in the frame of a model point on the action's source actor.
    ///
    /// Followed positions track the point's live frame.
    SourceLocal {
        /// Definition-owned selection resolved when the operation executes.
        point: PointSelection,
        /// Definition-owned offset in the point's frame, in Bevy units; joint frames use
        /// Bevy-converted axes, so a native offset `(x, y, z)` converts to `(x, -y, -z) * 0.01`.
        local: Vec3,
    },
    /// Captures a point on a visual's current fixed pose.
    Visual {
        /// Definition-owned slot published earlier in the invocation's recipient branch.
        slot: VisualSlot,
        /// Definition-owned mesh-local point in Bevy world units before the visual's scale and rotation.
        point: Vec3,
    },
    /// Locks a sprite to a camera-local position resolved against the rendered camera.
    ///
    /// The sprite keeps its screen position while the camera moves.
    View {
        /// Definition-owned camera-local position in Bevy world units: X right, Y up, negative Z forward.
        point: Vec3,
    },
    /// Stretches a camera-local sprite horizontally for views wider than 4:3.
    ViewWide {
        /// Camera-local position in Bevy units, with Y up and negative Z forward.
        point: Vec3,
    },
    /// Places a sprite like [`AnchorSource::View`] and zooms it to cover the visible area.
    ///
    /// An image that fills the 320 by 240 view keeps filling the window. In a
    /// visible area of `w` by `h` logical pixels, the camera-local X and Y and
    /// the sprite size zoom about the view center by
    /// `max(1, w / 320, (h - 120) / 120)`.
    ViewCover {
        /// Definition-owned camera-local position in Bevy world units: X right, Y up, negative Z forward.
        point: Vec3,
    },
    /// Captures a camera-local point as a world position when the operation executes.
    ///
    /// The point uses the battle camera's eye and focus of the current fixed
    /// tick; effect camera offsets, pans and focal changes do not move it.
    /// Unlike [`AnchorSource::View`], the result is a fixed world position.
    Eye {
        /// Definition-owned camera-local point in Bevy world units: X right, Y up, negative Z forward.
        point: Vec3,
    },
    /// Interpolates between two placements retained by earlier operations.
    ///
    /// The world position and the camera-ray offset both blend linearly.
    Between {
        /// Definition-owned slot sampled at fraction zero.
        from: AnchorSlot,
        /// Definition-owned slot sampled at fraction one.
        to: AnchorSlot,
        /// Definition-owned blend weight; values outside `0..=1` extrapolate.
        fraction: f32,
    },
    /// Combines the world X/Z of a retained placement with the world Y of another.
    ///
    /// The horizontal slot supplies the camera-ray offset and the sampled actor.
    Split {
        /// Definition-owned slot supplying world X/Z; captured before this operation executes.
        horizontal: AnchorSlot,
        /// Definition-owned slot supplying world Y; captured before this operation executes.
        height: AnchorSlot,
    },
    /// Combines the world X/Z of a retained placement with the lower world Y of two placements.
    ///
    /// The horizontal slot supplies the camera-ray offset and the sampled actor.
    Lower {
        /// Definition-owned slot supplying world X/Z and one height; captured before this operation executes.
        horizontal: AnchorSlot,
        /// Definition-owned slot supplying the other height; captured before this operation executes.
        floor: AnchorSlot,
    },
    /// Selects battle-scoped placement that an earlier invocation shared.
    ///
    /// The slot must be written before this operation executes; an absent slot
    /// faults the operation.
    Shared(
        /// Definition-owned slot written by a share operation of this or an earlier invocation.
        SharedSlot,
    ),
    /// Selects placement retained by an earlier operation.
    Captured(
        /// Definition-owned slot that must be captured before this operation executes.
        AnchorSlot,
    ),
    /// Follows a world path captured by an earlier operation.
    ///
    /// Births use the first position. Followed positions advance one position per
    /// battle frame and must not outlast the path.
    Path(
        /// Definition-owned path slot that must be captured before this operation executes.
        AnchorSlot,
    ),
}

/// Supplies a position source and ground projection for an effect operation.
#[derive(Clone, Debug, Default)]
pub struct EffectAnchor {
    /// Definition-owned source sampled when the operation executes.
    pub source: AnchorSource,
    /// Definition-owned choice to replace world Y with ground height zero after sampling.
    pub ground: bool,
    /// Definition-owned camera-ray offset policy applied after source sampling, in Bevy world units.
    pub radial: AnchorRadial,
}

/// Selects the offset along the camera-to-anchor ray for a visual birth.
#[derive(Clone, Copy, Debug, Default)]
pub enum AnchorRadial {
    /// Retains invocation placement, the actor's negative extent or the saved slot's offset.
    /// Models without extent metadata use zero camera-ray distance.
    #[default]
    Source,
    /// Replaces the source offset with an authored distance.
    Fixed {
        /// Definition-owned finite signed Bevy world distance; negative moves toward the camera.
        distance: f32,
    },
}

impl EffectAnchor {
    /// Selects invocation placement with source radial offset.
    pub const INVOCATION: Self = Self::from_source(AnchorSource::Invocation);

    /// Selects a source with source radial offset and no ground projection.
    const fn from_source(source: AnchorSource) -> Self {
        Self {
            source,
            ground: false,
            radial: AnchorRadial::Source,
        }
    }

    /// Selects a frame-local point in Bevy world units, transformed by a captured frame slot.
    pub const fn frame(slot: usize, point: Vec3) -> Self {
        Self::from_source(AnchorSource::Frame {
            slot: FrameSlot(slot),
            point,
        })
    }

    /// Selects a model point of the auxiliary instance in a model slot.
    pub const fn model(slot: usize, point: PointSelection) -> Self {
        Self::model_local(slot, point, Vec3::ZERO)
    }

    /// Selects a point-local offset from a model point of the auxiliary instance in a model slot.
    ///
    /// `local` uses the point's frame in Bevy units that scale with the point.
    pub const fn model_local(slot: usize, point: PointSelection, local: Vec3) -> Self {
        Self::from_source(AnchorSource::ModelPoint {
            model: ModelSlot(slot),
            point,
            local,
        })
    }

    /// Selects a model point of a caller-bound actor slot.
    pub const fn actor(slot: usize, point: PointSelection) -> Self {
        Self::actor_local(slot, point, Vec3::ZERO)
    }

    /// Selects an offset in the frame of a caller-bound actor model point, in Bevy units.
    pub const fn actor_local(slot: usize, point: PointSelection, local: Vec3) -> Self {
        Self::from_source(AnchorSource::ActorPoint {
            actor: ActorSlot(slot),
            point,
            local,
        })
    }

    /// Selects a model point of the action source.
    pub const fn source(point: PointSelection) -> Self {
        Self::from_source(AnchorSource::SourcePoint { point })
    }

    /// Selects an offset in the frame of a source actor model point, in Bevy units.
    pub const fn source_local(point: PointSelection, local: Vec3) -> Self {
        Self::from_source(AnchorSource::SourceLocal { point, local })
    }

    /// Selects a model point of the branch's result recipient.
    pub const fn recipient(point: PointSelection) -> Self {
        Self::from_source(AnchorSource::RecipientPoint { point })
    }

    /// Selects a model point of the living target at `index` in ascending identity order.
    pub const fn living(index: usize, point: PointSelection) -> Self {
        Self::from_source(AnchorSource::LivingPoint { index, point })
    }

    /// Selects a camera-local sprite position in Bevy world units.
    pub const fn view(point: Vec3) -> Self {
        Self::from_source(AnchorSource::View { point })
    }

    /// Locks the sprite to the camera and extends its width above a 4:3 aspect ratio.
    pub const fn view_wide(point: Vec3) -> Self {
        Self::from_source(AnchorSource::ViewWide { point })
    }

    /// Selects a camera-local sprite position that zooms to cover the visible area, in Bevy world units.
    pub const fn view_cover(point: Vec3) -> Self {
        Self::from_source(AnchorSource::ViewCover { point })
    }

    /// Selects the world position of a camera-local point at sampling, in Bevy world units.
    pub const fn eye(point: Vec3) -> Self {
        Self::from_source(AnchorSource::Eye { point })
    }

    /// Selects a blend of saved slots `from` and `to` at `fraction`, with source radial offset.
    pub const fn between(from: usize, to: usize, fraction: f32) -> Self {
        Self::from_source(AnchorSource::Between {
            from: AnchorSlot(from),
            to: AnchorSlot(to),
            fraction,
        })
    }

    /// Selects world X/Z from saved slot `horizontal` and world Y from saved slot `height`.
    pub const fn split(horizontal: usize, height: usize) -> Self {
        Self::from_source(AnchorSource::Split {
            horizontal: AnchorSlot(horizontal),
            height: AnchorSlot(height),
        })
    }

    /// Selects world X/Z from saved slot `horizontal` and the lower world Y of slots `horizontal` and `floor`.
    pub const fn lower(horizontal: usize, floor: usize) -> Self {
        Self::from_source(AnchorSource::Lower {
            horizontal: AnchorSlot(horizontal),
            floor: AnchorSlot(floor),
        })
    }

    /// Selects a placement saved earlier in the branch.
    pub const fn saved(slot: usize) -> Self {
        Self::from_source(AnchorSource::Captured(AnchorSlot(slot)))
    }

    /// Selects battle-scoped placement shared by this or an earlier invocation.
    pub const fn shared(slot: usize) -> Self {
        Self::from_source(AnchorSource::Shared(SharedSlot(slot)))
    }

    /// Selects a mesh-local point in world units, transformed by a visual slot's current pose.
    pub const fn visual(slot: usize, point: Vec3) -> Self {
        Self::from_source(AnchorSource::Visual {
            slot: VisualSlot(slot),
            point,
        })
    }

    /// Replaces world Y with ground height zero after sampling.
    pub const fn ground(mut self) -> Self {
        self.ground = true;
        self
    }

    /// Replaces the camera-ray offset with zero distance, for births that ignore the actor's extent.
    pub const fn unshifted(mut self) -> Self {
        self.radial = AnchorRadial::Fixed { distance: 0.0 };
        self
    }

    /// Checks authored radial placement before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        if let AnchorSource::Visual { point, .. }
        | AnchorSource::Frame { point, .. }
        | AnchorSource::ModelPoint { local: point, .. }
        | AnchorSource::ActorPoint { local: point, .. }
        | AnchorSource::SourceLocal { local: point, .. } = &self.source
        {
            ensure!(point.is_finite(), "effect local anchor point is non-finite");
        }
        if let AnchorRadial::Fixed { distance } = &self.radial {
            ensure!(
                distance.is_finite(),
                "effect anchor radial distance is non-finite"
            );
        }
        Ok(())
    }
}
