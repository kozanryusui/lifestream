//! Runtime animation ownership state for spawned field models.
//!
//! The animation systems attach [`FieldAnimationState`] after model loading.
//! Playback requests update the selected raw animation id after resolving
//! semantic idle, walk, and run requests through the character animation map.
//! This component is the authority for which clip is active and which frame
//! it shows. The frame advances on the fixed tick; Bevy's [`AnimationPlayer`]
//! stays paused and samples the selected clip at the interpolated frame.

use crate::model::FieldModel;

use lifestream_app::interpolation::Interpolated;

use bevy::prelude::*;
use lifestream_vm_field::{AnimationCompletionMode, AnimationFrameSelection};

/// A normalized frame window used for runtime animation playback.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FieldAnimationFrameWindow {
    /// Play the full clip.
    #[default]
    Full,
    /// Play an inclusive frame range.
    Range {
        /// First authored frame in model frames.
        first_frame: u8,
        /// Last authored frame in model frames.
        last_frame: u8,
    },
}

impl FieldAnimationFrameWindow {
    /// Builds a runtime frame window from a VM-authored selection.
    pub fn from_selection(selection: &AnimationFrameSelection) -> Self {
        match selection {
            AnimationFrameSelection::Full => Self::Full,
            AnimationFrameSelection::Range { first, last } => Self::Range {
                first_frame: *first,
                last_frame: *last,
            },
        }
    }

    /// Returns the first frame of this window in model frames.
    ///
    /// Ranges whose first frame is at or beyond the last frame start at the
    /// last frame, so out-of-range starts such as `0xff` become endpoint holds.
    pub fn first_frame(&self) -> f32 {
        match self {
            Self::Full => 0.0,
            Self::Range {
                first_frame,
                last_frame,
            } => f32::from((*first_frame).min(*last_frame)),
        }
    }

    /// Returns the inclusive last frame of this window for a clip whose last
    /// frame is `clip_last_frame`, in model frames.
    pub fn last_frame(&self, clip_last_frame: u16) -> f32 {
        match self {
            Self::Full => f32::from(clip_last_frame),
            Self::Range { last_frame, .. } => f32::from(*last_frame),
        }
    }
}

/// Runtime playback mode that currently owns a field model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FieldAnimationPlaybackState {
    /// Local gameplay systems may request looped animations freely.
    #[default]
    Loop,
    /// A VM-owned animation is running until it completes.
    OneShot {
        /// Desired state after the one-shot clip has finished.
        completion: AnimationCompletionMode,
        /// Inclusive frame window to play for this one-shot.
        frames: FieldAnimationFrameWindow,
    },
    /// A return-to-loop one-shot completed and is waiting for script handoff.
    ///
    /// This state holds the completed pose for at least one fixed field frame
    /// so [`lifestream_vm_field::FieldVM`] can end an animation wait and select a new
    /// default animation before the saved loop becomes visible. After a
    /// blocking one-shot it holds until the waiting script runs again.
    ReturnToLoopPending,
    /// The current clip is intentionally held on its last sampled pose.
    Hold,
}

/// Runtime animation state attached to one spawned field model.
#[derive(Component, Debug, Clone)]
pub struct FieldAnimationState {
    /// Current playback ownership mode for this entity.
    ///
    /// Source is the latest accepted play request or one-shot completion.
    pub playback: FieldAnimationPlaybackState,
    /// Animation id selected for the field model.
    ///
    /// This field is authoritative for gameplay and VM decisions. The matching
    /// Bevy animation node is looked up only when mutating [`AnimationPlayer`].
    /// `None` means the model has not started a clip yet or the entity has
    /// not received an animation request.
    pub active_animation_id: Option<u8>,
    /// Raw animation id for the loop restored after temporary playback.
    ///
    /// VM loop requests update this value. Local movement walk/run requests
    /// only replace active playback, so completion can restore the script-owned
    /// loop. `None` means no loop has been selected for the entity.
    pub loop_animation_id: Option<u8>,
    /// Playback speed for the loop restored after temporary playback.
    /// `1.0` is a model frame per 30 Hz field frame.
    pub loop_animation_speed: f32,
    /// Speed used by the current main animation.
    /// `1.0` is a model frame per 30 Hz field frame.
    pub current_speed: f32,
    /// Frame of the active clip after the last two fixed ticks, in model frames.
    pub frame: Interpolated<f32>,
    /// Last frame of the active clip or one-shot range, in model frames.
    pub last_frame: f32,
}

impl Default for FieldAnimationState {
    fn default() -> Self {
        Self {
            playback: FieldAnimationPlaybackState::Loop,
            active_animation_id: None,
            loop_animation_id: None,
            loop_animation_speed: 1.0,
            current_speed: 1.0,
            frame: Interpolated::new(0.0),
            last_frame: 0.0,
        }
    }
}

/// Adds [`FieldAnimationState`] to every spawned field model once animations are ready.
pub(super) fn field_animation_add_component(
    mut commands: Commands,
    field_models: Query<Entity, With<FieldModel>>,
) {
    for entity in field_models.iter() {
        commands
            .entity(entity)
            .insert(FieldAnimationState::default());
    }
}
