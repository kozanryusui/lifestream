//! Defines effect operations and their numeric checks.
//!
//! Behaviors construct these operations from recipes and start them through
//! branch handles, which check the operands before queueing them. Invocation
//! execution binds scene inputs and creates finite presentation controllers in
//! start order.

use super::{
    ActorFadeRecipe, ActorGrowth, ActorHeight, ActorLease, ActorLeaseKind, ActorPlacement,
    ActorSuppression, ActorVisibility, ActorVisual, AnchorSlot, ArenaFadeRecipe, ArenaMeshes,
    ArenaTarget, CameraProgramRecipe, CameraRecipe, CaptureRecipe, EffectAnchor, FadeActors,
    FieldRecipe, FieldSlot, FocalRecipe, FragmentRecipe, FrameRecipe, LightningRecipe, LineRecipe,
    MarkerRecipe, MeshRecipe, ModelRecipe, ModelSlot, OverlayRamp, PanRecipe, ParticleRecipe,
    PointRecipe, PolygonRecipe, QuadTrailRecipe, ResultSlot, ScreenLayerRecipe, ShardRecipe,
    SharedSlot, SoundPlacement, SoundRecipe, SoundVoice, SpriteBasis, SpriteOrientation,
    SpriteRecipe, StageRecipe, TrailRecipe,
};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use std::{borrow::Cow, num::NonZeroU8, sync::Arc};

/// Selects when a [`EffectOperation::LockBattle`] lease releases.
#[derive(Clone, Copy, Debug)]
pub enum LockRelease {
    /// Releases after a definition-owned number of battle frames, in `1..=4096`.
    Ticks(u16),
    /// Releases a number of battle frames after the effect's root and holding parts end.
    ///
    /// The original releases these locks when the global count of primary
    /// effect workers falls to the owner's own guard; Lifestream reads the
    /// effect owner's root and the parts that hold its action, so other running
    /// effects, detached parts and sounds do not extend it. A wait above 3600
    /// battle frames starts the tail anyway.
    Drained {
        /// Definition-owned battle frames after the drainage, in `0..=4096`.
        tail: u16,
    },
}

/// Selects an operation started by an effect behavior.
#[derive(Clone, Debug)]
pub enum EffectOperation {
    /// Captures a coordinate frame before its dependent births.
    CaptureFrame(
        /// Definition-owned anchor projection, facing and slot.
        FrameRecipe,
    ),
    /// Starts finite actor placement around a hinge plane.
    StageActors(
        /// Definition-owned actor selection, frame and motion phases.
        StageRecipe,
    ),
    /// Starts a typed camera motion program.
    WordCamera(
        /// Definition-owned converted commands, placement and lifetime.
        CameraProgramRecipe,
    ),
    /// Emits a shape snapshot split into finite moving faces.
    Fragments(
        /// Definition-owned geometry and breakup inputs.
        FragmentRecipe,
    ),
    /// Renders a frozen arena member into an image slot.
    CaptureImage(
        /// Definition-owned source member, dimensions and rendering cap.
        CaptureRecipe,
    ),
    /// Starts Kujata's lightning graph in a captured frame.
    Lightning(
        /// Definition-owned frame and ribbon controls.
        LightningRecipe,
    ),
    /// Changes the arena toward a color over a finite curve under an arena fade lease.
    ///
    /// [`ArenaTarget`] selects a mix, a modulation, a backdrop or hidden stage
    /// meshes. Expiry and cancellation restore the arena.
    ArenaFade {
        /// Definition-owned weights for each battle frame and the color.
        recipe: ArenaFadeRecipe,
        /// Definition-owned stage change.
        target: ArenaTarget,
    },
    /// Sets the battle lock until its release.
    ///
    /// This is the original's effect lock. While it lives, ATB gauges and
    /// status clocks stop, the menu refuses recipient confirmation, recipient
    /// hands blink at a fixed anchor and recipient help is empty. The hold
    /// starts on the battle frame after the start. [`LockRelease`] selects the
    /// release; cancellation also releases it. The effect owner stays until
    /// the lock releases, but the lock does not hold the action.
    LockBattle(LockRelease),
    /// Holds the recipient selection for a number of battle frames.
    ///
    /// This is the menu and camera part of [`Self::LockBattle`]: the menu
    /// refuses recipient confirmation and the selection does not move the
    /// camera, but ATB gauges and status clocks run on. An effect uses it when
    /// the original holds no lock but its picture depends on the camera.
    LockSelection {
        /// Definition-owned battle frames until release, in `1..=4096`.
        ticks: u16,
    },
    /// Mixes birth-selected actors toward a color through fade word writes.
    ///
    /// While it lives, the fade replaces the actors' appearance and status tints
    /// and sets their shadow alpha to `1 - weight`. A pulsing status still steps
    /// each actor's fade word by `0x80` per frame. Its end restores the tints and
    /// the status pulse state of its birth.
    ActorFade {
        /// Definition-owned actor selection, captured at birth.
        actors: FadeActors,
        /// Definition-owned fade word writes for each battle frame and the mix color.
        fade: ActorFadeRecipe,
    },
    /// Draws a fixed-size texture region beside a followed actor point.
    ///
    /// The quad keeps its logical viewport size at every camera distance and
    /// draws over scene geometry.
    ScreenMarker(
        /// Definition-owned anchor, texture region, screen geometry and lifetime.
        MarkerRecipe,
    ),
    /// Raises or fades the scene's white screen overlay.
    ScreenOverlay(
        /// Definition-owned ramp direction and duration.
        OverlayRamp,
    ),
    /// Raises an additive white screen overlay that holds until scene teardown.
    ///
    /// On its battle frame `a` it draws display gray
    /// `trunc(a * 0x1000 / updates) * 255 >> 12` for `a < updates` and 255
    /// afterwards. Its age holds on paused frames. It outlives the effect, also
    /// a canceled one, as battle state does; a later whiteout restarts it.
    ScreenWhiteout {
        /// Definition-owned rise duration in battle frames.
        updates: NonZeroU8,
    },
    /// Hides the stage behind a black backdrop until scene teardown.
    ///
    /// The backdrop sits behind every actor and effect, like
    /// [`EffectOperation::hidden_stage`]. It outlives the effect, also a
    /// canceled one, as the original's stage draw flags do.
    StageBlackout,
    /// Adds a color to the screen on each battle frame from a finite list.
    ///
    /// Battle frame `a` of the operation adds `colors[a]` to every viewport
    /// pixel after effect submission. Paused frames add the held color and keep
    /// the age. The colors end after the last entry and with the effect,
    /// including its cancellation.
    ScreenColors(
        /// Definition-owned normalized display RGB in `0..=1`, one per battle frame, with 1..=4096 entries.
        Arc<[Vec3]>,
    ),
    /// Changes the music volume over a duration.
    ///
    /// The change persists after the effect and after its cancellation, as
    /// the music state does.
    MusicVolume {
        /// Definition-owned duration in 60 Hz sound driver ticks.
        ticks: u16,
        /// Definition-owned target volume in sound driver units, `0..=127`.
        target: u16,
    },
    /// Hides, holds the motion of or freezes the status pulse of selected actors for a finite duration.
    LeaseActors {
        /// Definition-owned lease effect.
        kind: ActorLeaseKind,
        /// Definition-owned selection and eligible update cap.
        lease: ActorLease,
    },
    /// Changes the model scale of selected actors persistently over a finite number of frames.
    GrowActors(
        /// Definition-owned selection, step and step count.
        ActorGrowth,
    ),
    /// Fades selected actors out or in persistently, optionally under a vanish lease.
    ActorVisibility(
        /// Definition-owned direction, selection, duration and lease.
        ActorVisibility,
    ),
    /// Moves the base placement of selected actors until the actor stream changes it.
    PlaceActors(
        /// Definition-owned selection and world pose.
        ActorPlacement,
    ),
    /// Selects the formation camera pose that the scene camera uses after the effect.
    ///
    /// The selection persists until a camera instruction or a later write
    /// changes it, as the camera stream's pose selector does.
    FormationPose {
        /// Definition-owned zero-based pose index, in `0..=3`.
        index: usize,
    },
    /// Moves the base height of selected actors until the actor stream changes it.
    LiftActors(
        /// Definition-owned selection and world height.
        ActorHeight,
    ),
    /// Suppresses or permits the meshes of selected actors until an actor stream instruction changes it.
    SuppressActors(
        /// Definition-owned selection and suppression.
        ActorSuppression,
    ),
    /// Starts a finite auxiliary model.
    Model(
        /// Definition-owned package, instance slot and playback inputs.
        ModelRecipe,
    ),
    /// Cancels the current auxiliary model in a slot.
    RemoveModel(
        /// Definition-owned slot within the current recipient branch.
        ModelSlot,
    ),
    /// Starts a finite particle force field.
    Field(
        /// Definition-owned source, lifetime and force phases.
        FieldRecipe,
    ),
    /// Rebinds an existing field's source while preserving its clock and followers.
    FieldSource {
        /// Definition-owned field slot within the current recipient branch, with global fallback.
        slot: FieldSlot,
        /// Definition-owned actor-point source sampled on this fixed update.
        anchor: EffectAnchor,
    },
    /// Creates a finite trail whose history drains after emission.
    Trail(
        /// Definition-owned sources, duration and display profile.
        TrailRecipe,
    ),
    /// Starts a finite trail whose quads a definition builder rebuilds on every battle frame.
    QuadTrail(
        /// Definition-owned anchors, lifetime, texture and builder.
        QuadTrailRecipe,
    ),
    /// Starts a finite pool of pixel-width line segments.
    Lines(
        /// Behavior-owned endpoint samples, space and blend.
        LineRecipe,
    ),
    /// Starts a finite pool of untextured triangles and quads.
    Polygons(
        /// Behavior-owned corner samples, space and blend.
        PolygonRecipe,
    ),
    /// Starts a shard pool from an actor's posed joint meshes.
    Shards(
        /// Definition-owned geometry, actor, draw count and face path.
        ShardRecipe,
    ),
    /// Starts a finite layer of screen quads behind the stage and every model.
    ScreenLayer(
        /// Behavior-owned quads per battle frame, texture, depth and placement.
        ScreenLayerRecipe,
    ),
    /// Starts a finite pool of constant-size screen points under particle motion.
    Points(
        /// Behavior-owned births and colors, shape, blend, motion and retirement.
        PointRecipe,
    ),
    /// Starts a finite additive camera offset and view rotation track.
    Camera(
        /// Definition-owned world-space offsets, rotations and fixed duration.
        CameraRecipe,
    ),
    /// Starts a finite focal-length track for the scene projection.
    Focal(
        /// Definition-owned focal endpoints and fixed duration.
        FocalRecipe,
    ),
    /// Starts a finite view pan that turns the scene about the eye in camera axes.
    Pan(
        /// Definition-owned scene rotations, one per battle frame.
        PanRecipe,
    ),
    /// Starts a common actor visual owned by the invocation.
    ActorVisual(
        /// Definition-owned visual kind, placement and scale.
        ActorVisual,
    ),
    /// Requests presentation of the current recipient occurrence.
    RevealRecipient,
    /// Commits the current recipient occurrence without presentation and removes the recipient from display.
    ///
    /// The recipient shows no number, reaction or disappearance; its display
    /// eligibility clears when the occurrence is delivered.
    RetireRecipient,
    /// Commits the current recipient occurrence without presentation and releases the recipient.
    ///
    /// The recipient shows no number, reaction or disappearance. A recipient that
    /// the action removes from the battle leaves the display when the occurrence
    /// is delivered; other recipients stay displayed.
    ReleaseRecipient,
    /// Saves placement for subsequent operations.
    CaptureAnchor {
        /// Definition-owned destination retained until owner teardown.
        slot: AnchorSlot,
        /// Definition-owned source sampled on the capture update.
        anchor: EffectAnchor,
    },
    /// Saves placement on the battle scene for this and later invocations.
    ///
    /// The value replaces the slot's earlier value after the batch binds and
    /// stays until the next write or until the battle scene ends. A canceled
    /// batch writes nothing.
    ShareAnchor {
        /// Definition-owned battle-scoped destination.
        slot: SharedSlot,
        /// Definition-owned source sampled on the share update.
        anchor: EffectAnchor,
    },
    /// Sets and clears bits of the battle-scoped effect control word.
    ///
    /// This is the original's control word that the invocations of a
    /// multi-action effect share, such as a sequence that outlives its first
    /// action and a follow-up that waits for its signals. The batch clears
    /// `clear`, then sets `set`; later operations of the batch and later ticks
    /// of every invocation read the result through
    /// [`EffectContext::shared_flags`](crate::effect::behavior::EffectContext::shared_flags).
    /// The word starts at zero and stays until the battle scene ends. A
    /// canceled batch writes nothing.
    ShareFlags {
        /// Definition-owned bits that the write sets.
        set: u32,
        /// Definition-owned bits that the write clears before it sets `set`.
        clear: u32,
    },
    /// Saves a world path for subsequent path anchors.
    CapturePath {
        /// Definition-owned destination retained until owner teardown.
        slot: AnchorSlot,
        /// Definition-owned path origin sampled on the capture update.
        origin: EffectAnchor,
        /// Behavior-owned world-axis offsets from the origin in Bevy units, with 1..=4096 entries in battle-frame order.
        offsets: Arc<[Vec3]>,
    },
    /// Saves the position of a lightning tip sprite as a still path for subsequent path anchors.
    ///
    /// The point is the tip sprite that the branch births in the graph's
    /// pass of this battle frame. A missing graph or a branch without a tip
    /// sprite in that pass faults the invocation.
    CaptureLightning {
        /// Definition-owned destination retained until owner teardown.
        slot: AnchorSlot,
        /// Definition-owned zero-based branch index in creation order.
        branch: usize,
        /// Definition-owned path length in battle frames, in `1..=4096`.
        ticks: u16,
    },
    /// Creates a finite sprite sequence.
    Sprite(
        /// Definition-owned birth parameters consumed by the sprite adapter.
        SpriteRecipe,
    ),
    /// Creates a finite mesh clip.
    Mesh(
        /// Definition-owned mesh birth and fixed transform/color samples.
        MeshRecipe,
    ),
    /// Creates a bounded burst of finite sprite particles.
    ParticleBurst(
        /// Definition-owned sprite birth and world-space motion inputs.
        ParticleRecipe,
    ),
    /// Requests presentation of a resolved occurrence.
    RevealResult(
        /// Definition-owned result slot consumed by the action adapter.
        ResultSlot,
    ),
    /// Starts a finite sound voice.
    ///
    /// [`SoundVoice`] selects a channel voice, a group voice or a loop.
    /// [`EffectOperation::sound`] plays on channel 1, the original's default
    /// effect sound.
    Sound {
        /// Definition-owned voice selection.
        voice: SoundVoice,
        /// Definition-owned cue consumed by the scoped audio adapter.
        recipe: SoundRecipe,
    },
    /// Ends the playback of a sound channel and resets the channel volume to full.
    ///
    /// This is the original's sound zero on a channel. It ends the channel's
    /// sound whichever owner started it, including requests issued earlier in
    /// the same tick. Sounds started later in the tick play.
    StopSound(
        /// Definition-owned sound channel, [`SoundChannel::Channel1`] through [`SoundChannel::Channel4`].
        SoundChannel,
    ),
    /// Starts an operation whose parts do not hold action continuation.
    ///
    /// Use it for the parts of the original's actor-pool workers: the next
    /// action waits only for the primary pool. Cancellation and drainage treat
    /// detached parts as other parts. The common actor visuals are detached
    /// without this wrapper.
    Detached(
        /// Definition-owned operation started as detached.
        Box<EffectOperation>,
    ),
}

impl EffectOperation {
    /// Wraps an operation as [`EffectOperation::Detached`].
    pub fn detached(operation: EffectOperation) -> Self {
        Self::Detached(Box::new(operation))
    }

    /// Plays a sound on channel 1, the original's default effect sound.
    pub const fn sound(recipe: SoundRecipe) -> Self {
        Self::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel1),
            recipe,
        }
    }

    /// Hides the stage for `ticks` battle frames behind a black backdrop over the battle viewport.
    ///
    /// Weight zero shows black, so a concurrent colored backdrop with a
    /// positive weight takes precedence.
    pub fn hidden_stage(ticks: usize) -> Self {
        Self::ArenaFade {
            recipe: ArenaFadeRecipe {
                samples: Cow::Owned(vec![0.0; ticks]),
                color: Vec3::ZERO,
            },
            target: ArenaTarget::Backdrop {
                extent: ArenaTarget::VIEWPORT,
                depth: None,
            },
        }
    }

    /// Hides selected arena meshes for `ticks` battle frames, from 1 through 4096.
    pub fn hide_arena_meshes(ticks: u16, meshes: ArenaMeshes) -> Self {
        // Mesh-hiding leases keep a full weight on every frame; the color has no effect.
        Self::ArenaFade {
            recipe: ArenaFadeRecipe {
                samples: Cow::Owned(vec![1.0; usize::from(ticks)]),
                color: Vec3::ZERO,
            },
            target: ArenaTarget::HideMeshes(meshes),
        }
    }

    /// Checks numeric inputs and returns the operation's expanded work count.
    ///
    /// Particle bursts and lightning count each particle or growth step; line
    /// pools count each 64 segments.
    pub(in crate::effect) fn check(&self) -> Result<usize> {
        match self {
            Self::Detached(operation) => return operation.check(),
            Self::CaptureFrame(recipe) => recipe.check()?,
            Self::StageActors(recipe) => recipe.check()?,
            Self::WordCamera(recipe) => {
                recipe.anchor.check()?;
                ensure!(
                    (1..=4096).contains(&recipe.ticks),
                    "camera program lifetime is invalid"
                );
            }
            Self::CaptureImage(recipe) => recipe.check()?,
            Self::ArenaFade { recipe, target } => {
                recipe.check()?;
                target.check()?;
            }
            Self::LockBattle(LockRelease::Ticks(ticks)) | Self::LockSelection { ticks } => {
                ensure!(
                    (1..=4096).contains(ticks),
                    "battle lock lifetime is invalid"
                )
            }
            Self::LockBattle(LockRelease::Drained { tail }) => {
                ensure!(*tail <= 4096, "battle lock tail is invalid")
            }
            Self::ActorFade { fade, .. } => fade.check()?,
            Self::ScreenMarker(recipe) => recipe.check()?,
            Self::LeaseActors { lease, .. } => lease.check()?,
            Self::PlaceActors(recipe) => recipe.check()?,
            Self::FormationPose { index } => {
                ensure!(*index <= 3, "formation camera pose index exceeds 3")
            }
            Self::LiftActors(recipe) => recipe.check()?,
            Self::SuppressActors(recipe) => recipe.check()?,
            Self::GrowActors(recipe) => recipe.check()?,
            Self::ActorVisibility(visibility) => visibility.check()?,
            Self::Lightning(recipe) => {
                recipe.check()?;
                // The pool holds 150 records.
                return Ok(150);
            }
            Self::Model(recipe) => recipe.check()?,
            Self::Field(recipe) => recipe.check()?,
            Self::Trail(recipe) => recipe.check()?,
            Self::QuadTrail(recipe) => recipe.check()?,
            Self::Lines(recipe) => {
                recipe.check()?;
                // Each 64 segments count as an operation of work.
                return Ok(1 + recipe.segments.len() / 64);
            }
            Self::Polygons(recipe) => {
                recipe.check()?;
                // Each 64 polygons count as an operation of work.
                return Ok(1 + recipe.polygons.len() / 64);
            }
            Self::ScreenLayer(recipe) => recipe.check()?,
            Self::ScreenColors(colors) => {
                ensure!(
                    (1..=4096).contains(&colors.len()),
                    "screen colors require 1..=4096 entries"
                );
                ensure!(
                    colors.iter().all(|color| color.is_finite()
                        && color.min_element() >= 0.0
                        && color.max_element() <= 1.0),
                    "screen colors must be finite and within 0..=1"
                );
            }
            Self::Shards(recipe) => recipe.check()?,
            Self::MusicVolume { target, .. } => {
                ensure!(*target <= 127, "music volume target exceeds 127")
            }
            Self::Points(recipe) => {
                recipe.check()?;
                // Each 64 points count as an operation of work.
                return Ok(1 + recipe.points.len() / 64);
            }
            Self::Camera(recipe) => recipe.check()?,
            Self::Focal(recipe) => recipe.check()?,
            Self::Pan(recipe) => recipe.check()?,
            Self::ActorVisual(visual) => visual.check()?,
            Self::FieldSource { anchor, .. }
            | Self::CaptureAnchor { anchor, .. }
            | Self::ShareAnchor { anchor, .. } => anchor.check()?,
            Self::CapturePath {
                origin, offsets, ..
            } => {
                origin.check()?;
                ensure!(
                    (1..=4096).contains(&offsets.len())
                        && offsets.iter().all(|offset| offset.is_finite()),
                    "effect path requires 1..=4096 finite offsets"
                );
            }
            Self::CaptureLightning { ticks, .. } => ensure!(
                (1..=4096).contains(ticks),
                "lightning tip capture requires 1..=4096 ticks"
            ),
            Self::Sprite(recipe) => {
                recipe.check()?;
                ensure!(
                    !matches!(
                        &recipe.orientation,
                        SpriteOrientation::Euler {
                            basis: SpriteBasis::Velocity,
                            ..
                        } | SpriteOrientation::Track {
                            basis: SpriteBasis::Velocity,
                            ..
                        }
                    ),
                    "sprite velocity basis requires a particle birth"
                );
            }
            Self::Fragments(recipe) => recipe.check()?,
            Self::Mesh(recipe) => recipe.check()?,
            Self::ParticleBurst(recipe) => {
                recipe.check()?;
                return Ok(usize::from(recipe.count) + 1);
            }
            Self::StopSound(channel) => ensure!(
                !matches!(channel, SoundChannel::System | SoundChannel::Menu),
                "effect sound stop addresses a menu channel"
            ),
            Self::Sound { voice, recipe } => {
                if let SoundVoice::Channel(channel) = voice {
                    ensure!(
                        !matches!(channel, SoundChannel::System | SoundChannel::Menu),
                        "effect sound addresses a menu channel"
                    );
                }
                ensure!(recipe.sound != 0, "effect sound identifier is zero");
                match &recipe.placement {
                    SoundPlacement::Center | SoundPlacement::Recipients => {}
                    SoundPlacement::Anchor { anchor } => anchor.check()?,
                    SoundPlacement::Fixed { pan } => ensure!(
                        pan.is_finite() && (-1.0..=1.0).contains(pan),
                        "effect sound pan exceeds -1..=1"
                    ),
                    SoundPlacement::Actors { actors } => ensure!(
                        !actors.is_empty() && actors.len() <= 10,
                        "effect sound requires 1..=10 actor slots"
                    ),
                }
            }
            Self::RemoveModel(_)
            | Self::RevealRecipient
            | Self::RetireRecipient
            | Self::ReleaseRecipient
            | Self::RevealResult(_)
            | Self::ScreenOverlay(_)
            | Self::ShareFlags { .. }
            | Self::ScreenWhiteout { .. }
            | Self::StageBlackout => {}
        }
        Ok(1)
    }
}
