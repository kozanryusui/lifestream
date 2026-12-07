//! Executes effect-owned camera programs and publishes fixed view endpoints.
//!
//! Effect births retain converted commands and a world origin. Existing
//! controllers advance after fixed model-point publication and before new
//! effect births; followed origins refresh after the advance. Presentation
//! interpolates their endpoints over the scene camera, then adds camera offset
//! tracks. A yielding lane leaves its endpoint to the scene camera. Focal commands latch a
//! projection focal length for presentation. Scope removal, exhaustion and
//! faults remove the contribution and release visual drainage. A program that
//! finishes writes its last view to the scene rig.
//!
//! # Lane attachments
//!
//! An attached lane follows a point of an auxiliary model in the effect
//! invocation that owns the controller. Its coordinate stays in the program's
//! axes: publication rotates it by the frame rotation and adds the live point,
//! so offsets turn with the effect frame. Decoding and publication read the
//! points published on the same fixed update. A model born on the update before
//! the attachment has published points; a missing model or point removes the
//! controller.

mod definition;
mod motion;

/// Supplies static camera definitions and playback recipes.
pub use definition::{CameraDrift, CameraProgramRecipe, CameraProgramSource};
/// Supplies effect-local camera operations and their lane motion inputs.
pub use motion::{CameraAttachment, Command as CameraCommand, Motion as CameraMotion};

use self::motion::{Command, Lane, Motion};
use super::scene::{CameraPose, CameraRig};
use crate::effect::runtime::result::LastSample;
use crate::{
    actor::ModelPoints,
    effect::{position::PositionBinding, runtime::invocation::CapturedAnchors},
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::CameraLane;
use log::error;

/// Resolves a lane attachment to its world position in Bevy world units.
pub(crate) type AttachmentPoints<'a> = dyn Fn(&CameraAttachment) -> Result<Vec3> + 'a;

/// Retains an effect's absolute camera view until motion finishes or its scope ends.
#[derive(Component)]
pub(crate) struct WordCamera {
    /// Birth-owned scene root supplying pause and camera ownership.
    pub root: Entity,
    /// Fixed-owned preceding world-space view consumed by render interpolation.
    pub previous: CameraPose,
    /// Fixed-owned current world-space view consumed until the next tick.
    ///
    /// A yielding lane's coordinate is not a published view and can coincide with the other lane.
    pub current: CameraPose,
    /// Fixed-owned flag set while the scene camera supplies the eye for the current tick.
    pub eye_yields: bool,
    /// Fixed-owned flag set while the scene camera supplies the focus for the current tick.
    pub focus_yields: bool,
    /// Fixed-owned focal length in pixels at the 240-pixel viewport height.
    ///
    /// Absence leaves the projection to focal tracks and the battle default.
    /// The value latches from the latest nonzero focal command until removal.
    pub focal: Option<f32>,
    /// Program-owned commands and maximum lifetime retained during playback.
    recipe: CameraProgramRecipe,
    /// Birth-captured rigid transform from effect-local coordinates to Bevy world axes and units.
    frame: Transform,
    /// Birth-bound position source refreshed after fixed model-point publication; absence freezes placement.
    binding: Option<PositionBinding>,
    /// Fixed-owned eye coordinate and motion clock.
    eye: Lane,
    /// Fixed-owned focus coordinate and motion clock.
    focus: Lane,
    /// Fixed-owned eye attachment; absence publishes the eye through the frame.
    eye_target: Option<CameraAttachment>,
    /// Fixed-owned focus attachment; absence publishes the focus through the frame.
    focus_target: Option<CameraAttachment>,
    /// Birth-owned recipient branch that selects recipient-local model slots.
    recipient: Option<usize>,
    /// Fixed-owned next command index in execution order.
    next: usize,
    /// Fixed-owned display age in battle frames, starting at zero.
    age: u16,
}

impl WordCamera {
    /// Returns the preceding and current fixed view transforms of this program over a scene rig.
    ///
    /// A yielding lane takes the rig's eye or its focus at the rig's eye-to-focus
    /// distance, as presentation does at the fixed endpoints. Camera offset,
    /// rotation and pan tracks are presentation contributions and stay out of
    /// these views.
    pub(crate) fn fixed_views(&self, rig: &CameraRig) -> Result<[Transform; 2]> {
        let endpoint = |pose: &CameraPose, scene: &Transform, distance: f32| {
            CameraPose {
                eye: if self.eye_yields {
                    scene.translation
                } else {
                    pose.eye
                },
                focus: if self.focus_yields {
                    scene.translation + scene.rotation * Vec3::NEG_Z * distance
                } else {
                    pose.focus
                },
            }
            .transform()
        };
        Ok([
            endpoint(&self.previous, &rig.samples.previous, rig.previous_distance)?,
            endpoint(
                &self.current,
                &rig.samples.current,
                rig.pose.eye.distance(rig.pose.focus),
            )?,
        ])
    }

    /// Executes the birth update and retains a finite world-space camera view.
    ///
    /// Lane coordinates begin at zero. The program must establish a valid view
    /// before its first publication. Opening yields keep the scene view until then. Native coordinates have already been
    /// declared in effect-local Bevy axes and world units.
    /// `frame` must be a finite rigid transform; it maps those local coordinates
    /// into world space without changing lane motion calculations.
    /// `binding` follows its published world position after each lane update;
    /// absence retains the birth frame through retirement. `recipient` selects
    /// recipient-local model slots for lane attachments, which `points` resolves
    /// during the birth update.
    pub fn new(
        root: Entity,
        frame: Transform,
        binding: Option<PositionBinding>,
        recipe: CameraProgramRecipe,
        recipient: Option<usize>,
        points: &AttachmentPoints,
    ) -> Result<Self> {
        let pose = CameraPose {
            eye: Vec3::ZERO,
            focus: Vec3::ZERO,
        };
        let mut camera = Self {
            root,
            previous: pose.clone(),
            current: pose,
            eye_yields: false,
            focus_yields: false,
            focal: None,
            recipe,
            frame,
            binding,
            eye: Lane::new(Vec3::ZERO),
            focus: Lane::new(Vec3::ZERO),
            eye_target: None,
            focus_target: None,
            recipient,
            next: 0,
            age: 0,
        };
        if !camera.step(points)? {
            bail!("camera word program ends before its first view");
        }
        camera.previous = camera.current.clone();
        Ok(camera)
    }

    /// Decodes until both lanes have clocks, then advances eye before focus.
    ///
    /// A lane leaving a yield snaps its previous endpoint, so presentation does
    /// not interpolate from the unpublished coordinate. A set command that moves
    /// a lane is a hard cut and snaps it as well, because the original draws
    /// each battle frame without interpolation. The end of a drift is a hard
    /// cut for the same reason.
    fn step(&mut self, points: &AttachmentPoints) -> Result<bool> {
        self.previous = self.current.clone();
        let yielded = self.eye_yields || self.focus_yields;
        let mut cut = false;
        for _ in 0..4096 {
            if self.eye.remaining != 0 && self.focus.remaining != 0 {
                self.eye.advance(&self.focus)?;
                self.focus.advance(&self.eye)?;
                self.current = self.pose(points)?;
                self.eye_yields = self.eye.yields();
                self.focus_yields = self.focus.yields();
                if let Some(drift) =
                    self.recipe.drift.as_ref().filter(|drift| {
                        (drift.start..drift.start + drift.ticks).contains(&self.age)
                    })
                {
                    // The drift replaces both lanes; the previous view holds the preceding eye.
                    let eye = self.previous.eye;
                    self.current = CameraPose {
                        eye: eye + self.frame.rotation * drift.eye,
                        focus: eye + self.frame.rotation * drift.focus,
                    };
                    self.eye_yields = false;
                    self.focus_yields = false;
                }
                // The program view returns as a hard cut on the first age after the drift.
                let drift_ended = self
                    .recipe
                    .drift
                    .as_ref()
                    .is_some_and(|drift| self.age == drift.start + drift.ticks);
                if yielded || cut || drift_ended {
                    self.previous = self.current.clone();
                }
                // Presentation validates mixed views against the scene endpoint.
                if !self.eye_yields && !self.focus_yields {
                    self.current.transform()?;
                }
                return Ok(true);
            }
            let command = self
                .recipe
                .commands
                .get(self.next)
                .context("camera command is absent")?;
            self.next += 1;
            match command {
                Command::End => return Ok(false),
                // Zero keeps the current projection.
                Command::Focal(0) => {}
                Command::Focal(length) => self.focal = Some(f32::from(*length)),
                Command::Lane { lane, motion } => {
                    let (lane, other) = match lane {
                        CameraLane::Eye => (&mut self.eye, &self.focus),
                        CameraLane::Focus => (&mut self.focus, &self.eye),
                    };
                    if let Motion::Set(position) = motion {
                        cut |= *position != lane.position;
                    }
                    lane.set(motion, other)?;
                }
                Command::Attach { lane, target } => {
                    // Subtracting the point's frame-local offset keeps the published position.
                    let offset = self.offset(points(target)?);
                    let (lane, attachment) = match lane {
                        CameraLane::Eye => (&mut self.eye, &mut self.eye_target),
                        CameraLane::Focus => (&mut self.focus, &mut self.focus_target),
                    };
                    lane.position -= offset;
                    *attachment = Some(target.clone());
                }
                Command::Detach(lane) => {
                    let (lane, attachment) = match lane {
                        CameraLane::Eye => (&mut self.eye, &mut self.eye_target),
                        CameraLane::Focus => (&mut self.focus, &mut self.focus_target),
                    };
                    if let Some(target) = attachment.take() {
                        let point = points(&target)?;
                        let offset =
                            self.frame.rotation.inverse() * (point - self.frame.translation);
                        lane.position += offset;
                    }
                }
            }
        }
        bail!("camera word update exceeds its command budget")
    }

    /// Converts a world point to its offset from the frame origin in frame axes.
    fn offset(&self, point: Vec3) -> Vec3 {
        self.frame.rotation.inverse() * (point - self.frame.translation)
    }

    /// Publishes both lanes in world space, adding live points for attached lanes.
    fn pose(&self, points: &AttachmentPoints) -> Result<CameraPose> {
        let place = |local: Vec3, target: &Option<CameraAttachment>| -> Result<Vec3> {
            Ok(match target {
                Some(target) => self.frame.rotation * local + points(target)?,
                None => self.frame.transform_point(local),
            })
        };
        Ok(CameraPose {
            eye: place(self.eye.position, &self.eye_target)?,
            focus: place(self.focus.position, &self.focus_target)?,
        })
    }
}

/// Resolves an attachment through the owning invocation's model slots and fixed model points.
fn attachment_point(
    anchors: Option<&CapturedAnchors>,
    recipient: Option<usize>,
    actors: &Query<&ModelPoints>,
    target: &CameraAttachment,
) -> Result<Vec3> {
    let entity = anchors
        .context("camera attachment owner is absent")?
        .live_model(recipient, &target.model)?;
    let pose = actors
        .get(entity)
        .context("camera attachment model is absent")?
        .fixed_pose(&target.point)
        .context("camera attachment point is not published")?;
    let point = pose.translation();
    ensure!(point.is_finite(), "camera attachment point is non-finite");
    Ok(point)
}

/// Refreshes followed camera origins and attached lanes after [`advance`] and before effect births.
///
/// Lane motion remains in its birth-captured axes. A followed origin moves the
/// frame to the source position in world units; attached lanes take their
/// points from this publication. Pause holds lane clocks while model
/// publication continues to supply positions. Missing sources remove the controller.
pub(crate) fn follow(
    mut commands: Commands,
    actors: Query<&ModelPoints>,
    owners: Query<&CapturedAnchors>,
    roots: Query<Option<&TimerHolds>, With<CameraRig>>,
    mut cameras: Query<(Entity, &mut WordCamera, &ChildOf)>,
) {
    for (entity, mut camera, owner) in &mut cameras {
        if camera.binding.is_none() && camera.eye_target.is_none() && camera.focus_target.is_none()
        {
            continue;
        }
        let mut displacement = Vec3::ZERO;
        if let Some(binding) = &camera.binding {
            match binding.sample(usize::from(camera.age), &actors) {
                Ok(position) => {
                    displacement = position - camera.frame.translation;
                    camera.frame.translation = position;
                }
                Err(failure) => {
                    error!("Battle camera attachment aborted: {failure:#}");
                    commands.entity(entity).despawn();
                    continue;
                }
            }
        }
        if roots
            .get(camera.root)
            .is_ok_and(|holds| holds.is_some_and(|holds| holds.paused))
        {
            camera.previous = camera.current.clone();
        }
        let recipient = camera.recipient;
        let anchors = owners.get(owner.parent()).ok();
        let points =
            |target: &CameraAttachment| attachment_point(anchors, recipient, &actors, target);
        let pose = match camera.pose(&points) {
            Ok(pose) => pose,
            Err(failure) => {
                error!("Battle camera attachment aborted: {failure:#}");
                commands.entity(entity).despawn();
                continue;
            }
        };
        // Unattached endpoints move by the origin displacement; attached
        // endpoints take the points of this publication.
        camera.current.eye = match camera.eye_target {
            Some(_) => pose.eye,
            None => camera.current.eye + displacement,
        };
        camera.current.focus = match camera.focus_target {
            Some(_) => pose.focus,
            None => camera.current.focus + displacement,
        };
        if camera.eye_yields || camera.focus_yields {
            continue;
        }
        if let Err(failure) = camera.current.transform() {
            error!("Battle camera attachment aborted: {failure:#}");
            commands.entity(entity).despawn();
        }
    }
}

/// Advances existing word cameras after fixed model-point publication and before effect births in [`FixedUpdate`].
///
/// Pause holds endpoints and clocks. Missing scene ownership, playback faults,
/// invalid motion and lifetime exhaustion remove the controller. Its owning
/// effect can drain after deferred removal. A program that reaches its
/// terminator or its last update writes its last view to the scene rig, so the
/// rig's next blend toward the formation pose starts from that view.
pub(crate) fn advance(
    mut commands: Commands,
    actors: Query<&ModelPoints>,
    owners: Query<&CapturedAnchors>,
    mut roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>, &mut CameraRig)>,
    mut cameras: Query<(Entity, &mut WordCamera, &ChildOf)>,
) {
    for (entity, mut camera, owner) in &mut cameras {
        let Ok((holds, fault, mut rig)) = roots.get_mut(camera.root) else {
            error!("Battle word camera aborted: scene camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() {
            commands.entity(entity).despawn();
            continue;
        }
        if holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        if camera.age + 1 >= camera.recipe.ticks {
            hand_over(&camera, &mut rig);
            commands.entity(entity).despawn();
            continue;
        }
        camera.age += 1;
        let recipient = camera.recipient;
        let anchors = owners.get(owner.parent()).ok();
        let points =
            |target: &CameraAttachment| attachment_point(anchors, recipient, &actors, target);
        match camera.step(&points) {
            Ok(true) => {}
            Ok(false) => {
                // The terminator leaves the view of the preceding update in place.
                hand_over(&camera, &mut rig);
                commands.entity(entity).despawn();
            }
            Err(failure) => {
                error!("Battle word camera aborted: {failure:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

/// Writes the last presented view of a finished program to `rig`; a program whose lanes both yield leaves the rig unchanged.
fn hand_over(camera: &WordCamera, rig: &mut CameraRig) {
    let pose = CameraPose {
        eye: if camera.eye_yields {
            rig.pose.eye
        } else {
            camera.current.eye
        },
        focus: if camera.focus_yields {
            rig.pose.focus
        } else {
            camera.current.focus
        },
    };
    if let Ok(transform) = pose.transform() {
        rig.pose = pose;
        // The rig takes over from the presented view without blending from the
        // view it held before the program.
        rig.samples.previous = transform;
        rig.previous_distance = rig.pose.eye.distance(rig.pose.focus);
        rig.samples.current = transform;
    }
}

impl LastSample for WordCamera {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.recipe.ticks
    }
}
