//! Defines mesh breakup through shape snapshots and finite face motion.
//!
//! Definitions select geometry, images and release groups. Birth execution
//! snapshots triangles and samples motion from invocation randomness. Mesh clips
//! own playback, interpolation and cancellation after the split.
//!
//! # Face motion
//!
//! | Input | Behavior |
//! | --- | --- |
//! | [`FragmentLaunch`] | Birth velocity from the face normal or centroid. |
//! | [`FragmentMotion::spin_order`] | Euler order of the centroid spin. |
//! | [`FragmentFloor`] | Lands faces on a ground height or bounces them at a minimum displacement. |
//! | [`FragmentFade::Additive`] | Additive drawing with an intensity curve. |
//! | [`FragmentFade::Switched`] | Material blend before a recipe age, additive after it, with an intensity curve. |
//! | [`FragmentPath`] | A definition computes every pose of a face, for rules the fields above cannot express (keyed release delays, motion about the mesh center, group transforms). |
//! | [`FragmentPath::colors`] | A definition replaces each face's source RGB, such as colors that an original reads from per-face data. |
//! | [`FragmentPath::draws`] | A definition selects each face's [`FragmentBlend`] per battle frame, such as faces that change from opaque to additive packets when their own fade starts. |
//! | [`FragmentSources`] | The path also receives points sampled at birth from other visuals, such as lightning segment endpoints, behavior-computed world offsets, or behavior-computed values passed unchanged. |

use super::{AnchorRadial, AnchorSource, EffectAnchor, MeshAssetId, MeshTexture, VisualSlot};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::fmt::Debug;
use std::sync::Arc;

/// Defines a face split that retains source colors and texture coordinates.
#[derive(Clone, Debug)]
pub struct FragmentRecipe {
    /// Definition-owned geometry identity resolved before invocation.
    pub mesh: MeshAssetId,
    /// Definition-owned image binding captured when the split executes.
    pub texture: MeshTexture,
    /// Definition-owned grouping of adjacent source triangles into independently moving faces.
    pub faces: FragmentFaces,
    /// Definition-owned snapshot placement and shape source captured at birth.
    pub snapshot: FragmentSnapshot,
    /// Definition-owned positive uniform scale multiplied onto the snapshot's scale at birth.
    ///
    /// It scales the faces and their path poses about the snapshot origin.
    pub scale: f32,
    /// Definition-owned maximum lifetime in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned launch and spin inputs in world axes or screen-local pixel axes.
    pub motion: FragmentMotion,
    /// Definition-owned release grouping and terminal material fade.
    pub release: FragmentRelease,
    /// Definition-owned points passed to [`FragmentMotion::path`] at birth; absence passes none.
    ///
    /// Sources require a path.
    pub sources: Option<FragmentSources>,
    /// Definition-owned choice to zoom faces that fill the 320 by 240 view until they fill the visible area.
    ///
    /// The zoom factor is that of [`super::ScreenOrigin::Cover`].
    pub cover: bool,
}

/// Selects the points that a split samples at birth for its path.
#[derive(Clone, Debug)]
pub enum FragmentSources {
    /// Supplies the linked record points of the invocation's lightning graph.
    ///
    /// Points follow the pool order with their pattern; roots and the record
    /// linked to the first root supply no point. Points include the
    /// perturbation of the graph's last pass.
    Lightning,
    /// Supplies behavior-computed offsets from the snapshot origin in Bevy world units and world axes.
    ///
    /// The split converts each offset to mesh-local units before the
    /// snapshot transform, in list order, with pattern zero. A world unit
    /// offset along X tells a path how many mesh-local units one world unit
    /// spans, for faces that move by world distances that the recipe scale
    /// does not scale.
    Offsets(
        /// Definition-owned finite offsets, with 1..=256 entries.
        &'static [Vec3],
    ),
    /// Supplies behavior-computed values that the split passes to the path unchanged.
    ///
    /// Each value becomes a source position in list order, with pattern zero.
    /// Use it for invocation state that the path needs at birth, such as a
    /// displacement bank that several splits of a cast share.
    Values(
        /// Behavior-owned finite values, with 1..=4096 entries.
        Arc<[Vec3]>,
    ),
}

/// Supplies a point sampled at birth to a [`FragmentPath`].
#[derive(Clone, Debug)]
pub struct FragmentSource {
    /// Birth-sampled position in mesh-local Bevy units before the snapshot transform.
    pub position: Vec3,
    /// Zero-based UV pattern index of the segment within its graph's patterns.
    pub pattern: usize,
}

/// Selects the source triangles owned by each independently moving face.
#[derive(Clone, Copy, Debug)]
pub enum FragmentFaces {
    /// Splits each source triangle independently.
    Triangles,
    /// Keeps each adjacent triangle pair together; each pair must contain four distinct corners.
    Quads,
}

/// Selects world or screen geometry placement and a frozen shape for breakup.
#[derive(Clone, Debug)]
pub enum FragmentSnapshot {
    /// Applies explicit shape weight and anchor-axis placement to mesh geometry.
    Geometry {
        /// Definition-owned world origin sampled at birth; radial offsets are ignored.
        anchor: EffectAnchor,
        /// Definition-owned anchor-axis displacement in Bevy world units.
        offset: Vec3,
        /// Definition-owned finite dimensionless shape weight applied before splitting.
        shape: f32,
    },
    /// Captures the named visual's current or final pose until invocation removal.
    Visual {
        /// Definition-owned slot supplying world placement, shape and material controls.
        slot: VisualSlot,
    },
    /// Applies explicit shape weight in a logical viewport pixel basis.
    Screen {
        /// Definition-owned viewport origin in logical pixels, X right and Y down.
        origin: Vec2,
        /// Definition-owned mesh-local pixel displacement, X right, Y up and Z toward the viewer.
        offset: Vec3,
        /// Definition-owned finite dimensionless shape parameter frozen before splitting.
        shape: f32,
        /// Definition-owned positive native view units per logical pixel.
        ///
        /// The pixel plane lies `units` focal lengths in front of the camera, so
        /// faces that move along local Z change their projected size as camera-local
        /// geometry does.
        units: f32,
    },
}

/// Defines face motion integrated at 15 Hz after release.
#[derive(Clone, Debug)]
pub struct FragmentMotion {
    /// Definition-owned birth velocity selected from face geometry.
    pub launch: FragmentLaunch,
    /// Definition-owned acceleration in Bevy world units or logical pixels per second squared, selected by snapshot.
    pub acceleration: Vec3,
    /// Definition-owned nonnegative XYZ velocity multipliers applied after displacement on each battle frame.
    pub velocity_scale: Vec3,
    /// Definition-owned lower XYZ spin bounds in radians per second around the face centroid.
    pub spin_min: Vec3,
    /// Definition-owned upper XYZ spin bounds in radians per second, at least the lower bounds.
    pub spin_max: Vec3,
    /// Definition-owned order in which the spin angles turn a face.
    pub spin_order: SpinOrder,
    /// Definition-owned choice to integrate one battle frame of motion before the first pose.
    ///
    /// The first pose then shows the displacement and velocity changes of that
    /// frame; spin still starts at zero.
    pub advance_first: bool,
    /// Definition-owned contact with a minimum Y displacement; absence permits free motion.
    pub floor: Option<FragmentFloor>,
    /// Definition-owned pose rules that replace the launch, spin, floor and release delay.
    ///
    /// The release fade still applies from the face's first pose.
    pub path: Option<&'static dyn FragmentPath>,
}

/// Selects the order in which a face's spin angles turn it.
#[derive(Clone, Copy, Debug)]
pub enum SpinOrder {
    /// Turns about Z first, then Y, then X.
    ZFirst,
    /// Turns about X first, then Y, then Z, as the original's matrix helpers
    /// do when a callback applies them in that order.
    XFirst,
    /// Turns about Z first, then X, then Y, as the `Ry * Rx * Rz` effect builder does.
    ZThenX,
}

impl SpinOrder {
    /// Returns the rotation for XYZ angles in radians.
    pub(crate) fn rotation(&self, angles: Vec3) -> Quat {
        match self {
            Self::ZFirst => Quat::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z),
            Self::XFirst => Quat::from_euler(EulerRot::ZYX, angles.z, angles.y, angles.x),
            Self::ZThenX => Quat::from_euler(EulerRot::YXZ, angles.y, angles.x, angles.z),
        }
    }
}

/// Selects the contact response at a face's minimum Y displacement.
#[derive(Clone, Copy, Debug)]
pub enum FragmentFloor {
    /// Holds the face centroid at a height above the snapshot origin and stops X and Y velocity.
    ///
    /// Z velocity and spin continue, so landed faces slide along Z.
    Ground(
        /// Definition-owned nonpositive centroid Y relative to the snapshot
        /// origin, in Bevy world units or logical pixels, selected by snapshot.
        f32,
    ),
    /// Clamps the displacement and reflects downward vertical velocity.
    Bounce {
        /// Definition-owned nonpositive Y displacement from the face's birth
        /// position, in Bevy world units or logical pixels, selected by snapshot.
        height: f32,
        /// Definition-owned vertical speed fraction kept after contact, in `0..=1`.
        ///
        /// One reflects without loss, as the original's `velocity = -velocity`.
        restitution: f32,
    },
}

impl FragmentFloor {
    /// Returns the contact height.
    fn height(&self) -> f32 {
        match self {
            Self::Ground(height) | Self::Bounce { height, .. } => *height,
        }
    }
}

/// Supplies a face's birth geometry to a [`FragmentPath`].
#[derive(Clone, Debug)]
pub struct FragmentFace {
    /// Split-owned centroid in mesh-local Bevy units before the snapshot transform.
    pub centroid: Vec3,
    /// Split-owned corners in mesh-local Bevy units before the snapshot transform, in mesh vertex order.
    ///
    /// Triangles have three corners. Quads have six: the corners of their two
    /// triangles. Loose LMD triangles load with reversed source corner order,
    /// so source corner 0 is the last corner.
    pub corners: Vec<Vec3>,
}

/// Places a face for a battle frame relative to its centroid in mesh-local axes.
#[derive(Clone, Debug)]
pub struct FragmentPose {
    /// Path-owned centroid displacement in mesh-local Bevy units before the snapshot transform.
    pub translation: Vec3,
    /// Path-owned unit rotation of the face about its centroid in mesh-local axes.
    pub rotation: Quat,
    /// Path-owned face scale about its centroid; zero hides the face.
    pub scale: Vec3,
    /// Path-owned mix weight toward black in `0..=1`, applied with the release fade.
    pub darkness: f32,
    /// Path-owned displacement in normalized texture coordinates, positive U right and V down,
    /// added to the snapshot's displacement.
    pub texture_offset: Vec2,
}

/// Selects the blend that a face draws with on a battle frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FragmentBlend {
    /// Draws with the split's material blend, which the release fade mode can change.
    Material,
    /// Draws additively, as the original's semitransparent packets with additive texture pages.
    Additive,
}

/// Places a face for a battle frame and selects its blend on that frame.
#[derive(Clone, Debug)]
pub struct FragmentDraw {
    /// Path-owned pose of the frame.
    pub pose: FragmentPose,
    /// Path-owned blend of the frame; the change takes effect on the frame's sample.
    pub blend: FragmentBlend,
}

/// Computes the poses of each face for definitions whose rules the recipe fields cannot express.
///
/// The split calls [`FragmentPath::draws`] once at birth with every face in
/// render order. The snapshot transform applies after the poses and must use
/// a uniform scale.
pub trait FragmentPath: Debug + Send + Sync {
    /// Returns each face's pose for each battle frame from the split, in face order.
    ///
    /// Each face needs 1..=`ticks` poses and retires after its last pose.
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>>;

    /// Returns each face's poses from the split's faces and its sampled sources.
    ///
    /// The split calls this instead of [`FragmentPath::poses`] when the recipe
    /// selects [`FragmentSources`]; the default ignores the sources.
    fn poses_from(
        &self,
        faces: &[FragmentFace],
        sources: &[FragmentSource],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        let _ = sources;
        self.poses(faces, random)
    }

    /// Returns each face's poses and blends for each battle frame, in face order.
    ///
    /// The split calls this at birth with the sampled sources when the recipe
    /// selects [`FragmentSources`] and with `None` otherwise. The default draws
    /// the poses of [`FragmentPath::poses_from`] or [`FragmentPath::poses`]
    /// with [`FragmentBlend::Material`] on every frame. Paths that override it
    /// still implement [`FragmentPath::poses`] for the poses alone.
    fn draws(
        &self,
        faces: &[FragmentFace],
        sources: Option<&[FragmentSource]>,
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentDraw>>> {
        let poses = match sources {
            Some(sources) => self.poses_from(faces, sources, random)?,
            None => self.poses(faces, random)?,
        };
        Ok(poses
            .into_iter()
            .map(|face| {
                face.into_iter()
                    .map(|pose| FragmentDraw {
                        pose,
                        blend: FragmentBlend::Material,
                    })
                    .collect()
            })
            .collect())
    }

    /// Returns each face's source RGB, in face order, or `None` to keep the mesh's vertex colors.
    ///
    /// The split calls this once at birth with every face in render order.
    /// Each color replaces the RGB of all the face's vertices and keeps their
    /// alpha. Channels are normalized display bytes in `0..=1`; texture
    /// modulation and the release fade apply as for vertex colors.
    fn colors(&self, faces: &[FragmentFace]) -> Result<Option<Vec<Vec3>>> {
        let _ = faces;
        Ok(None)
    }
}

/// Selects initial face velocity from its normal or centroid placement.
#[derive(Clone, Debug)]
pub enum FragmentLaunch {
    /// Launches along the face's unit normal.
    Normal {
        /// Definition-owned signed speed in Bevy world units or logical pixels per second, selected by snapshot.
        speed: f32,
        /// Definition-owned finite shape weight for launch normals; absence uses the split snapshot.
        shape: Option<f32>,
    },
    /// Scales horizontal centroid displacement and samples world-Y velocity.
    Radial {
        /// Definition-owned signed horizontal multiplier in inverse seconds, relative to the mesh origin.
        rate: f32,
        /// Definition-owned lower and upper world-Y velocity bounds in world units per second.
        vertical: Vec2,
    },
    /// Scales XYZ centroid placement, including snapshot offset, and adds sampled velocity offsets.
    Centroid {
        /// Definition-owned XYZ centroid multipliers in inverse seconds.
        rate: Vec3,
        /// Definition-owned finite shape weight for launch centroids; absence uses the split snapshot.
        shape: Option<f32>,
        /// Definition-owned lower XYZ velocity offsets in Bevy world units or logical pixels per second, selected by snapshot.
        min: Vec3,
        /// Definition-owned upper XYZ velocity offsets in Bevy world units or logical pixels per second, at least the lower bounds.
        max: Vec3,
    },
}

/// Defines cyclic release delays and per-face fading after release.
#[derive(Clone, Debug)]
pub struct FragmentRelease {
    /// Definition-owned number of cyclic face groups, in `1..=256`, assigned in render order.
    pub groups: u16,
    /// Definition-owned delay between groups in battle frames.
    pub interval: u16,
    /// Definition-owned opacity fade duration after release in battle frames, in `1..=4096`.
    pub fade: u16,
    /// Definition-owned material channel changed over the fade duration.
    pub mode: FragmentFade,
}

/// Selects a face's material fade while its finite clock advances.
#[derive(Clone, Debug)]
pub enum FragmentFade {
    /// Holds the snapshot's color and opacity through its finite lifetime.
    Constant,
    /// Reduces source opacity linearly using alpha blending.
    Opacity,
    /// Draws with the material blend before a recipe age, then additively, and scales source RGB by an intensity for each battle frame after release.
    ///
    /// The switch age counts from the split for every group, so later release
    /// groups can turn additive before their own intensity drops. Intensities
    /// follow the rule of [`FragmentFade::Additive`].
    Switched {
        /// Definition-owned recipe age in battle frames from which every face draws additively.
        additive: u16,
        /// Definition-owned intensities with 1..=4096 entries.
        intensities: &'static [f32],
    },
    /// Draws additively and scales source RGB by an intensity for each battle frame after release.
    ///
    /// Intensities are in `0..=1`; frames past the curve hold its last value.
    /// The original's textured packet gray `g` maps to [`crate::color::modulation`]`(g)`.
    Additive(
        /// Definition-owned intensities with 1..=4096 entries.
        &'static [f32],
    ),
}

impl FragmentRecipe {
    /// Supplies stationary faces at unit scale with immediate release and a lifetime-long fade.
    pub const fn new(mesh: usize, ticks: u16) -> Self {
        Self {
            mesh: MeshAssetId(mesh),
            texture: MeshTexture::Source,
            faces: FragmentFaces::Triangles,
            snapshot: FragmentSnapshot::Geometry {
                anchor: EffectAnchor {
                    source: AnchorSource::Invocation,
                    ground: false,
                    radial: AnchorRadial::Source,
                },
                offset: Vec3::ZERO,
                shape: 0.0,
            },
            scale: 1.0,
            ticks,
            motion: FragmentMotion {
                launch: FragmentLaunch::Normal {
                    speed: 0.0,
                    shape: None,
                },
                acceleration: Vec3::ZERO,
                velocity_scale: Vec3::ONE,
                spin_min: Vec3::ZERO,
                spin_max: Vec3::ZERO,
                spin_order: SpinOrder::ZFirst,
                advance_first: false,
                floor: None,
                path: None,
            },
            release: FragmentRelease {
                groups: 1,
                interval: 1,
                fade: ticks,
                mode: FragmentFade::Opacity,
            },
            sources: None,
            cover: false,
        }
    }

    /// Checks numeric inputs and release ages before effect construction.
    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            self.scale.is_finite() && self.scale > 0.0,
            "effect fragment scale is invalid"
        );
        if let FragmentSnapshot::Geometry {
            anchor,
            offset,
            shape,
        } = &self.snapshot
        {
            anchor.check()?;
            ensure!(
                offset.is_finite() && shape.is_finite(),
                "effect fragment snapshot is invalid"
            );
        }
        if let FragmentSnapshot::Screen {
            origin,
            offset,
            shape,
            units,
        } = &self.snapshot
        {
            ensure!(
                origin.is_finite()
                    && offset.is_finite()
                    && shape.is_finite()
                    && units.is_finite()
                    && *units > 0.0,
                "effect screen fragment snapshot is invalid"
            );
        }
        match &self.motion.launch {
            FragmentLaunch::Normal { speed, shape } => ensure!(
                speed.is_finite() && shape.is_none_or(|weight| weight.is_finite()),
                "effect fragment normal launch is invalid"
            ),
            FragmentLaunch::Radial { rate, vertical } => ensure!(
                rate.is_finite()
                    && vertical.is_finite()
                    && vertical.x <= vertical.y
                    && (vertical.y - vertical.x).is_finite(),
                "effect fragment radial launch is invalid"
            ),
            FragmentLaunch::Centroid {
                rate,
                shape,
                min,
                max,
            } => ensure!(
                rate.is_finite()
                    && shape.is_none_or(|weight| weight.is_finite())
                    && min.is_finite()
                    && max.is_finite()
                    && max.cmpge(*min).all(),
                "effect fragment centroid launch is invalid"
            ),
        }
        if let FragmentFade::Additive(intensities) | FragmentFade::Switched { intensities, .. } =
            &self.release.mode
        {
            ensure!(
                (1..=4096).contains(&intensities.len())
                    && intensities
                        .iter()
                        .all(|value| value.is_finite() && (0.0..=1.0).contains(value)),
                "effect fragment intensity curve is invalid"
            );
        }
        if let Some(FragmentFloor::Bounce { restitution, .. }) = &self.motion.floor {
            ensure!(
                restitution.is_finite() && (0.0..=1.0).contains(restitution),
                "effect fragment restitution is invalid"
            );
        }
        ensure!(
            (1..=4096).contains(&self.ticks),
            "effect fragment duration is invalid"
        );
        ensure!(
            self.sources.is_none() || self.motion.path.is_some(),
            "effect fragment sources require a path"
        );
        if let Some(FragmentSources::Offsets(offsets)) = &self.sources {
            ensure!(
                (1..=256).contains(&offsets.len())
                    && offsets.iter().all(|offset| offset.is_finite()),
                "effect fragment offsets require 1..=256 finite entries"
            );
        }
        if let Some(FragmentSources::Values(values)) = &self.sources {
            ensure!(
                (1..=4096).contains(&values.len()) && values.iter().all(|value| value.is_finite()),
                "effect fragment values require 1..=4096 finite entries"
            );
        }
        ensure!(
            (1..=256).contains(&self.release.groups)
                && (1..=4096).contains(&self.release.fade)
                && u32::from(self.release.groups - 1) * u32::from(self.release.interval)
                    < u32::from(self.ticks),
            "effect fragment release bounds are invalid"
        );
        ensure!(
            self.motion.acceleration.is_finite()
                && self.motion.velocity_scale.is_finite()
                && self.motion.velocity_scale.cmpge(Vec3::ZERO).all()
                && self.motion.spin_min.is_finite()
                && self.motion.spin_max.is_finite()
                && self.motion.spin_min.cmple(self.motion.spin_max).all()
                && (self.motion.spin_max - self.motion.spin_min).is_finite()
                && self.motion.floor.as_ref().is_none_or(|floor| {
                    let height = floor.height();
                    height.is_finite() && height <= 0.0
                }),
            "effect fragment motion is invalid"
        );
        Ok(())
    }
}
