//! Defines the presentation operations that effect behaviors start.
//!
//! [`EffectOperation`] selects a visual, camera, staging, sound or result
//! operation; recipes own its operands and their numeric checks. Behaviors
//! construct operations from recipe constants and start them through branch
//! handles. Invocation execution binds scene inputs and creates finite
//! presentation controllers.

mod operation;
/// Supplies the operations that behaviors start.
pub use operation::{EffectOperation, LockRelease};

mod actor_visual;
/// Supplies common actor visual requests.
pub use actor_visual::ActorVisual;
mod anchor;
mod arena;
/// Supplies arena darkening curves and actor fade writes.
pub use arena::{ActorFadeRecipe, ArenaFadeRecipe, ArenaMeshes, ArenaTarget, FadeWrite};
mod marker;
/// Supplies screen marker requests.
pub use marker::MarkerRecipe;
mod overlay;
/// Supplies white screen overlay requests.
pub use overlay::OverlayRamp;
mod capture;
/// Supplies image slots and arena capture inputs.
pub use capture::{
    CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, HistoryOrigin, ScreenPoint,
    HISTORY_SIZE,
};

/// Supplies anchor slots, position sources and camera-ray placement.
pub use anchor::{
    AnchorRadial, AnchorSlot, AnchorSource, ContinuityKey, EffectAnchor, PointSelection,
    SharedSlot, VisualSlot,
};

mod field;
mod fragment;
mod frame;
/// Supplies mesh breakup, motion and release definitions.
pub use fragment::{
    FragmentBlend, FragmentDraw, FragmentFace, FragmentFaces, FragmentFade, FragmentFloor,
    FragmentLaunch, FragmentMotion, FragmentPath, FragmentPose, FragmentRecipe, FragmentRelease,
    FragmentSnapshot, FragmentSource, FragmentSources, SpinOrder,
};
/// Supplies horizontal facing and projected origin requests.
pub use frame::{FrameHeading, FrameReach, FrameRecipe, FrameSlot};
mod lightning;
mod line;
/// Supplies finite lightning graph definitions.
pub use lightning::LightningRecipe;
/// Supplies line segment pools, endpoint spaces and blend equations.
pub use line::{
    LineBlend, LinePath, LineRecipe, LineSeek, LineSegment, LineSpace, LineStep, LineVertex,
};
mod mesh;
mod model;
/// Supplies named model identities and playback inputs.
pub use model::{
    ModelAssetId, ModelGroups, ModelHide, ModelRecipe, ModelShade, ModelSlot, ModelTurn,
};
mod motion;
mod particle;
mod point;
/// Supplies screen point pools, their shapes, motion and retirement bounds.
pub use point::{
    PointBounds, PointImage, PointMotion, PointParticle, PointRecipe, PointShape, PointTexture,
};
mod polygon;
/// Supplies polygon pools, corner spaces and blend equations.
pub use polygon::{
    Polygon, PolygonBlend, PolygonRecipe, PolygonShape, PolygonSpace, PolygonVertex,
};
mod screen_layer;
/// Supplies screen layers, their quads and placement rules.
pub use screen_layer::{
    ScreenCorner, ScreenLayerRecipe, ScreenPlacement, ScreenQuad, ScreenScroll,
};
mod shard;
/// Supplies shard pools, their faces and paths.
pub use shard::{JointAssetId, Shard, ShardPath, ShardPose, ShardRecipe};
mod shake;
mod stage_ramp;
/// Supplies curve-driven camera shake definitions.
pub use shake::ShakeRecipe;
/// Supplies the stage fade levels of rise, hold and fall tasks.
pub use stage_ramp::{RampTop, StageRamp};
mod span;
mod sprite;
mod staging;
mod texture;
/// Supplies texture identities and ribbon UV pattern selections.
pub use texture::{TextureAssetId, TextureFrames};
mod quad_trail;
mod trail;
/// Supplies rebuilt quad trails, their sample history and quad helpers.
pub use quad_trail::{
    mix_raw, ramp_step, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe, TrailPoint, TrailQuad,
    TrailVertex, MAX_TRAIL_QUADS,
};
/// Supplies formation groups, fade selections and finite hiding requests.
pub use staging::{
    ActorGroup, ActorGrowth, ActorHeight, ActorLease, ActorLeaseKind, ActorPlacement,
    ActorSuppression, ActorVisibility, ActorVisibilityFade, FadeActors, FollowPhase, StageCenter,
    StageCoincident, StageFacing, StageFollow, StageHinge, StageLevel, StageOrigin, StagePhase,
    StageReach, StageRecipe, StageRelief, StageSelection, StageShadow, StageSpin, StageYaw,
};

/// Supplies scoped particle fields and force phase inputs.
pub use field::{FieldForce, FieldPhase, FieldRecipe, FieldSlot, FieldVector};
/// Supplies trail position sources and bounded history recipes.
pub use trail::{TrailProfile, TrailRecipe, TrailSource};

/// Supplies sprite recipes, quad orientation, finite property samples and path orientation.
pub use sprite::{
    BasisFrame, RadialSample, SpriteAngle, SpriteBasis, SpriteChoice, SpriteColor,
    SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteSample, SpriteScale,
    SpriteTrack, TrackPlane,
};

/// Supplies mesh births and fixed transform/color samples.
pub use mesh::{
    MeshAlternate, MeshAnimation, MeshAssetId, MeshBackdrop, MeshBirthPosition, MeshKeyframe,
    MeshMotion, MeshRecipe, MeshSample, MeshScatter, MeshSizing, MeshTexture, PointTracking,
    ScreenOrigin, ViewProjection,
};
/// Supplies mesh span geometry, aimed placement and camera-facing roll policies.
pub use span::{AimRecipe, SpanAxis, SpanRecipe, SpanRoll};

/// Supplies phased travel and facing definitions.
pub use motion::{MotionFacing, MotionPath, MotionPhase, RotationPath, RotationPhase, ScalarCurve};

/// Supplies finite particle births to authored operations.
pub use particle::{
    LineLaunch, LineSpeed, ParticleDistribution, ParticleFacing, ParticleIntegrator,
    ParticleRecipe, ParticleResponse, RadialBurst, VectorSpread,
};

/// Supplies finite focal-length tracks for the battle projection.
pub use crate::camera::modifier::focal::FocalRecipe;
/// Supplies finite view-space scene rotations about the eye.
pub use crate::camera::modifier::pan::PanRecipe;
/// Supplies finite camera offsets in Bevy battle world units.
pub use crate::camera::modifier::{CameraLift, CameraOffset, CameraRecipe};
/// Supplies typed camera motion declarations and playback recipes.
pub use crate::camera::words::{
    CameraAttachment, CameraCommand, CameraDrift, CameraMotion, CameraProgramRecipe,
    CameraProgramSource,
};

use bevy::prelude::*;
use lifestream_types::SoundChannel;

/// Identifies a sprite bank within its definition's asset bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpriteAssetId(
    /// Definition-owned zero-based bank identity, checked during asset preparation.
    pub usize,
);

/// Identifies an actor within its definition's invocation bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ActorSlot(
    /// Definition-owned zero-based actor binding resolved before invocation.
    pub usize,
);

/// Identifies a resolved occurrence within its invocation's result bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResultSlot(
    /// Definition-owned zero-based result binding resolved before invocation.
    pub usize,
);

/// Selects stereo placement for a sound cue.
#[derive(Clone, Debug)]
pub enum SoundPlacement {
    /// Uses the world position selected by an effect anchor.
    Anchor {
        /// Definition-owned source sampled when the sound operation executes.
        anchor: EffectAnchor,
    },
    /// Captures the average origin of distinct invocation recipients.
    Recipients,
    /// Uses the stereo center.
    Center,
    /// Uses an authored normalized stereo position.
    Fixed {
        /// Definition-owned dimensionless pan in `-1..=1`, positive toward the right.
        pan: f32,
    },
    /// Captures the average actor origin and projects it when the sound submits.
    Actors {
        /// Definition-owned actor slots, with 1..=10 contributors in authored order.
        actors: Vec<ActorSlot>,
    },
}

/// Defines a sound cue whose voice belongs to the effect owner.
#[derive(Clone, Debug)]
pub struct SoundRecipe {
    /// Definition-owned one-based sound-effect identifier resolved by the audio cache.
    pub sound: u16,
    /// Definition-owned stereo placement sampled when the cue executes or submits.
    pub placement: SoundPlacement,
}

impl SoundRecipe {
    /// Plays a sound at the stereo center.
    pub const fn center(sound: u16) -> Self {
        Self {
            sound,
            placement: SoundPlacement::Center,
        }
    }

    /// Plays a sound at the world position of an anchor sampled when the cue executes.
    pub const fn at(sound: u16, anchor: EffectAnchor) -> Self {
        Self {
            sound,
            placement: SoundPlacement::Anchor { anchor },
        }
    }
}

/// Selects the voice that an [`EffectOperation::Sound`] plays on.
#[derive(Clone, Debug)]
pub enum SoundVoice {
    /// Plays once on a sound channel and ends the channel's earlier sound.
    ///
    /// Channel 1 is the original's default effect sound channel. It is shared
    /// with result, actor and camera sounds, so the voice ends the earlier
    /// channel 1 sound and the next channel 1 sound ends it.
    Channel(
        /// Definition-owned sound channel, [`SoundChannel::Channel1`] through [`SoundChannel::Channel4`].
        SoundChannel,
    ),
    /// Plays a voice of a preloaded effect sound group.
    ///
    /// Group voices use no channel: they overlap with each other and with
    /// channel sounds. A later group voice of the same sound restarts it. A
    /// definition starts one operation per sound of the group.
    Group,
    /// Plays on sound channel 1 and repeats the sound's loop region.
    ///
    /// This is the original's channel playback of a sound with the sound atlas
    /// loop flag. The voice plays until the next channel 1 sound, a
    /// [`EffectOperation::StopSound`] of channel 1, the drainage of the
    /// effect's other visuals or cancellation. A repeated request for the
    /// playing loop keeps it. A sound without the loop flag plays once.
    Loop,
}
