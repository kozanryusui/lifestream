//! Defines finite mesh clips authored on the battle clock.
//!
//! Definitions own samples or tween endpoints. The executor captures an anchor at birth;
//! mesh presentation interpolates transform and vertex-color inputs between
//! adjacent 15 Hz samples. Material blend and depth belong to asset bindings.

mod scatter;
/// Supplies mesh birth distributions.
pub use scatter::{MeshBirthPosition, MeshScatter};

mod check;

use super::{
    AimRecipe, CaptureSlot, ContinuityKey, EffectAnchor, MotionFacing, MotionPath,
    ParticleResponse, RotationPath, ScreenPoint, SpanRecipe, TextureAssetId, VectorSpread,
    VisualSlot,
};

use bevy::prelude::*;
use std::{borrow::Cow, ops::Range, sync::Arc};

/// Identifies a static mesh within a definition's asset bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MeshAssetId(
    /// Definition-owned zero-based mesh identity resolved before invocation.
    pub usize,
);

/// Supplies transform, color and shape inputs for a mesh's fixed age.
#[derive(Clone, Debug)]
pub struct MeshSample {
    /// Definition-owned displacement in Bevy units, unit-quaternion rotation and dimensionless scale.
    ///
    /// Captured placement and travel use world axes; spans use mesh-local axes;
    /// camera-facing placement uses camera axes; screen placement uses logical pixels
    /// with local X right, Y up and Z toward the viewer.
    pub transform: Transform,
    /// Definition-owned normalized target RGB and interpolation weight in `0..=1`, applied before texture modulation.
    pub display_mix: Vec4,
    /// Definition-owned finite displacement in normalized texture coordinates, positive U right and V down.
    pub texture_offset: Vec2,
    /// Definition-owned signed camera-ray displacement in Bevy world units for camera-facing and span placement.
    ///
    /// Negative values move toward the camera. A span moves as a whole along the ray through its source.
    pub radial: f32,
    /// Definition-owned dimensionless shape weight, with zero preserving source vertices.
    pub shape: f32,
    /// Definition-owned strip-wave phase in radians; other shapes ignore it.
    pub phase: f32,
    /// Definition-owned opacity multiplier in `0..=1`, applied to the birth material's alpha.
    pub opacity: f32,
    /// Definition-owned linear map of mesh-local Bevy axes, applied before [`MeshSample::transform`].
    ///
    /// Its columns are the images of the local axes, so it expresses shear and
    /// scale along any axes that a rotation and an axis scale cannot. Identity
    /// keeps the local geometry; a singular map collapses the sample, which
    /// then does not draw.
    pub linear: Mat3,
}

impl MeshSample {
    /// Supplies identity pose with zero color weight and normalized UV displacement.
    pub const IDENTITY: Self = Self {
        transform: Transform::IDENTITY,
        display_mix: Vec4::ZERO,
        texture_offset: Vec2::ZERO,
        radial: 0.0,
        shape: 0.0,
        phase: 0.0,
        opacity: 1.0,
        linear: Mat3::IDENTITY,
    };

    /// Supplies an identity sample with a dimensionless uniform scale.
    pub const fn scaled(scale: f32) -> Self {
        Self {
            transform: Transform::from_scale(Vec3::splat(scale)),
            ..Self::IDENTITY
        }
    }

    /// Interpolates transform, color, UV displacement, shape weight, phase and linear map between samples.
    ///
    /// The fraction is dimensionless in `0..=1`; rotations must be unit quaternions.
    pub(crate) fn interpolate(&self, next: &Self, fraction: f32) -> Self {
        Self {
            transform: Transform {
                translation: self
                    .transform
                    .translation
                    .lerp(next.transform.translation, fraction),
                rotation: self
                    .transform
                    .rotation
                    .slerp(next.transform.rotation, fraction),
                scale: self.transform.scale.lerp(next.transform.scale, fraction),
            },
            display_mix: self.display_mix.lerp(next.display_mix, fraction),
            texture_offset: self.texture_offset.lerp(next.texture_offset, fraction),
            radial: self.radial * (1.0 - fraction) + next.radial * fraction,
            shape: self.shape * (1.0 - fraction) + next.shape * fraction,
            phase: self.phase * (1.0 - fraction) + next.phase * fraction,
            opacity: self.opacity * (1.0 - fraction) + next.opacity * fraction,
            linear: self.linear * (1.0 - fraction) + next.linear * fraction,
        }
    }
}

/// Defines a mesh birth whose last sample remains visible for a fixed tick.
#[derive(Clone, Debug)]
pub struct MeshRecipe {
    /// Definition-owned image source selected at birth and retained by the clip.
    pub texture: MeshTexture,
    /// Definition-owned mesh identity resolved by the entry's asset owner.
    pub mesh: MeshAssetId,
    /// Definition-owned position source; travel captures it at birth, while span and camera placement follow it.
    ///
    /// Anchor radial offsets are ignored; camera-facing curves use [`MeshSample::radial`].
    /// [`super::AnchorSource::Frame`] orients local animation through the captured frame.
    /// Camera-facing curves retain camera-local axes.
    /// Screen placement ignores this anchor and uses logical pixel axes.
    pub anchor: EffectAnchor,
    /// Definition-owned clip lasting 1..=4096 ticks at 15 Hz.
    pub animation: MeshAnimation,
    /// Definition-owned travel or endpoint placement; absence preserves anchor-axis animation.
    pub motion: Option<MeshMotion>,
    /// Definition-owned slot publishing this clip's fixed poses; absence exposes no visual anchor.
    pub visual: Option<VisualSlot>,
    /// Definition-owned local-axis angular velocity in radians per second, applied before path facing.
    pub spin: Vec3,
    /// Definition-owned scale source applied after animation sampling.
    pub sizing: MeshSizing,
    /// Definition-owned birth distribution; absence preserves the declared pose.
    pub scatter: Option<MeshScatter>,
    /// Definition-owned alternate material for a range of clip ages; absence keeps the birth material on every age.
    pub alternate: Option<MeshAlternate>,
    /// Definition-owned draw order among [`ModelDepth::Overlay`](lifestream_render::model::ModelDepth::Overlay) meshes; higher orders draw later.
    ///
    /// Overlay meshes ignore depth, so the original's submission order decides
    /// which one covers the other. Other depth policies ignore it.
    pub overlay_order: u8,
    /// Definition-owned link to the previous frame's draw of the same object; absence starts at rest.
    ///
    /// Only clips without [`MeshRecipe::motion`] placement and camera-placed
    /// clips continue a draw; a camera-placed clip also continues its source.
    pub continuity: Option<ContinuityKey>,
}

/// Replaces a mesh clip's texture and shading on a range of clip ages.
///
/// This is the original's alternate mesh material: on the listed ages every
/// part samples the alternate image instead of its birth texture, and each
/// triangle takes the color of its first corner (flat shading) instead of
/// interpolating its corner colors. Other ages draw the birth material. The
/// alternate keeps the birth blend, depth and UV displacement.
#[derive(Clone, Debug)]
pub struct MeshAlternate {
    /// Definition-owned image asset loaded before invocation startup.
    pub texture: TextureAssetId,
    /// Definition-owned nonempty clip ages in battle frames that draw the alternate, ending within the clip.
    pub ages: Range<u16>,
}

/// Selects the image bound to a mesh birth's material templates.
#[derive(Clone, Debug)]
pub enum MeshTexture {
    /// Preserves textures loaded alongside source geometry.
    Source,
    /// Uses a declared standalone image.
    Image(
        /// Definition-owned image asset loaded before invocation startup.
        TextureAssetId,
    ),
    /// Uses the current frozen image in the recipient branch's slot.
    Capture(
        /// Definition-owned slot published in an earlier fixed operation batch.
        CaptureSlot,
    ),
}

/// Selects placement applied before a mesh clip's local pose.
#[derive(Clone, Debug)]
pub enum MeshMotion {
    /// Integrates finite displacement and plane contact into clip samples at birth.
    Ballistic {
        /// Definition-owned initial anchor-axis velocity distribution in world units per second.
        velocity: VectorSpread,
        /// Definition-owned alignment of the mesh's local negative Z axis in anchor axes.
        facing: MotionFacing,
        /// Definition-owned anchor-axis acceleration in world units per second squared.
        acceleration: Vec3,
        /// Definition-owned anchor-axis Y contact plane and dimensionless restitution.
        response: ParticleResponse,
    },
    /// Samples local-axis rotation through finite angle phases.
    Rotation(
        /// Definition-owned phases whose duration equals the clip duration.
        RotationPath,
    ),
    /// Places the clip's local pose in the current camera basis at its bound source.
    Camera,
    /// Places the clip's local pose in the current camera basis at the camera position.
    ///
    /// Local translations are camera-local offsets in Bevy world units: X right,
    /// Y up and negative Z forward. The anchor is ignored.
    Eye,
    /// Places the clip like [`MeshMotion::Eye`] with its local X measured from the left edge of the visible area.
    ///
    /// In a window wider than 4:3 the clip moves left by the columns that the
    /// window adds at the left at the clip's depth, so a clip placed just past
    /// the original view's left edge stays just past the window's left edge.
    /// At 4:3 it matches [`MeshMotion::Eye`].
    EyeLeft,
    /// Places the clip's local pose at its bound source in a basis that follows the camera ray through the source.
    ///
    /// Local Z points from the source toward the camera along the ray. Local X
    /// is perpendicular to the ray in the camera's horizontal X/Z plane and local
    /// Y completes a right-handed basis. A ray along the camera's vertical axis
    /// has no such basis, so the clip does not present on that frame. Local
    /// translations use these axes in Bevy world units.
    Ray,
    /// Places the clip at a camera-local offset from the camera position in the anchor's axes.
    ///
    /// Local translations are camera-local offsets in Bevy world units: X right,
    /// Y up and negative Z forward. Local rotations and scales apply in the
    /// birth-captured axes of the anchor, so the clip keeps its world orientation
    /// while it follows the camera. The anchor position is ignored.
    EyeFrame,
    /// Places the clip's local pose in camera axes at the camera position and draws it behind the stage and every model.
    ///
    /// Local translations are camera-local offsets in Bevy world units, as for
    /// [`MeshMotion::Eye`]. The clip draws in the battle background pass, ordered
    /// with screen layers by its raw screen depth.
    Backdrop(
        /// Definition-owned raw screen depth and optional projection.
        MeshBackdrop,
    ),
    /// Places the clip's local pose in the current camera basis on the camera ray through its bound source.
    ///
    /// The clip sits at a fixed forward view depth, so camera-local offsets and
    /// sizes keep their screen size at any source distance.
    ViewDepth(
        /// Definition-owned positive forward view depth in Bevy world units.
        f32,
    ),
    /// Fits mesh-local logical pixels into the current battle camera viewport.
    Screen(
        /// Definition-owned source for the clip's logical viewport origin.
        ScreenOrigin,
    ),
    /// Samples a finite path between birth-captured positions.
    Travel(
        /// Definition-owned phases whose duration equals the clip duration.
        MotionPath,
    ),
    /// Follows bound endpoints and stretches a mesh between them.
    Span(
        /// Definition-owned reference geometry and destination binding.
        SpanRecipe,
    ),
    /// Follows the anchor and turns a local axis toward a destination at the clip's own scale.
    ///
    /// Local translation, rotation and scale apply in the turned axes.
    Aim(
        /// Definition-owned destination binding, local axis and placement offset.
        AimRecipe,
    ),
    /// Places the clip's local pose in the frame of its anchor's model point.
    ///
    /// The anchor must select an actor or auxiliary model point. Local
    /// translation, rotation and scale apply in the point's axes and scale, so
    /// mesh-local geometry keeps its pose relative to the joint.
    Point(
        /// Definition-owned choice between the live point frame and the birth frame.
        PointTracking,
    ),
}

/// Selects when a point-placed mesh samples its model point frame.
#[derive(Clone, Copy, Debug)]
pub enum PointTracking {
    /// Samples the point frame on every unpaused fixed update after actor publication.
    Live,
    /// Keeps the point frame sampled at birth, so the clip stays where the point was.
    Birth,
}

/// Selects the raw screen depth and the projection of a backdrop mesh.
#[derive(Clone, Copy, Debug)]
pub struct MeshBackdrop {
    /// Definition-owned raw screen depth in `0..1`; a larger depth draws behind a smaller one.
    pub depth: f32,
    /// Definition-owned projection that replaces the battle camera's center and focal length; absence keeps the battle projection.
    pub projection: Option<ViewProjection>,
    /// Definition-owned choice to cover windows wider or taller than 4:3.
    ///
    /// A covering clip is geometry that fills the 320 by 240 view. In a larger
    /// visible area it zooms about the view center until it fills that area
    /// ([`MeshMotion::Screen`] with [`ScreenOrigin::Cover`] describes the factor).
    pub cover: bool,
}

/// Defines a projection center and focal length for camera-local geometry.
///
/// A camera-local point at native view `v` (X right, Y down, Z forward)
/// projects to `center + focal * v.xy / v.z` logical viewport pixels.
#[derive(Clone, Copy, Debug)]
pub struct ViewProjection {
    /// Definition-owned projection center in logical viewport pixels, X right and Y down.
    pub center: Vec2,
    /// Definition-owned positive focal length in pixels at the 240-pixel view height.
    pub focal: f32,
}

/// Selects a mesh clip's logical viewport origin.
#[derive(Clone, Debug)]
pub enum ScreenOrigin {
    /// Uses an explicit logical viewport position.
    Fixed(
        /// Definition-owned logical pixel position, X right and Y down.
        Vec2,
    ),
    /// Uses the center of an earlier viewport or history capture.
    Capture(
        /// Definition-owned image slot with a birth-frozen logical viewport center.
        CaptureSlot,
    ),
    /// Follows a projected point on every rendered frame.
    ///
    /// The origin is `c + (p - c) * follow`, with the viewport center
    /// `c = (160, 120)` and the clamped projected point `p`, in logical viewport pixels.
    Projected {
        /// Definition-owned world point and clamp range.
        point: ScreenPoint,
        /// Definition-owned finite fraction of the point's offset from the viewport center; 1 places the origin at the point.
        follow: f32,
    },
    /// Centers the clip at logical pixel `(160, 120)` and zooms it to cover the visible area.
    ///
    /// Geometry that fills the 320 by 240 view keeps filling the window: in a
    /// visible area of `w` by `h` logical pixels the clip zooms about the view
    /// center by `max(1, w / 320, (h - 120) / 120)`. Wider windows add columns
    /// at both sides and taller windows add rows below the view.
    Cover,
}

impl ScreenOrigin {
    /// Centers a clip on the 320 by 240 logical viewport, at logical pixel `(160, 120)`.
    pub const CENTER: Self = Self::Fixed(Vec2::new(160.0, 120.0));
}

/// Defines transform, texture, color and shape progression on the fixed battle clock.
#[derive(Clone, Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "definitions declare mesh animations in static tables"
)]
pub enum MeshAnimation {
    /// Interpolates between ordered control samples on the fixed clock.
    Keyframes {
        /// Definition-owned duration in battle frames, in `2..=4096`, including endpoints.
        ticks: u16,
        /// Definition-owned strictly increasing samples, covering tick zero through `ticks - 1`.
        frames: Cow<'static, [MeshKeyframe]>,
    },
    /// Plays authored samples in fixed update order.
    Samples(
        /// Definition-owned samples lasting 1..=4096 ticks at 15 Hz.
        Arc<[MeshSample]>,
    ),
    /// Interpolates between endpoints over a finite duration.
    Tween {
        /// Definition-owned duration in battle frames, in 2..=4096 and including both endpoints.
        ticks: u16,
        /// Definition-owned transform, UV and color at birth.
        from: MeshSample,
        /// Definition-owned transform, UV and color on the last update.
        to: MeshSample,
        /// Definition-owned ticks before color interpolation begins; leaves at least two color samples.
        color_delay: u16,
    },
}

/// Supplies a mesh curve's control sample at a fixed display age.
#[derive(Clone, Debug)]
pub struct MeshKeyframe {
    /// Definition-owned age in battle frames from clip birth.
    pub tick: u16,
    /// Definition-owned transform, display color and UV displacement at this age.
    pub sample: MeshSample,
}

/// Selects the dimensions applied to a mesh animation.
#[derive(Clone, Copy, Debug)]
pub enum MeshSizing {
    /// Uses authored dimensionless scale.
    Authored,
    /// Multiplies scale by the current recipient's extent and uniform actor scale.
    ActorExtent {
        /// Definition-owned positive maximum dimensionless scale after sizing.
        limit: f32,
    },
    /// Uses authored scale and zooms the screen image about the view center to
    /// fill windows wider or taller than 4:3.
    ///
    /// It is for geometry that fills the 320 by 240 view, as with
    /// [`ScreenOrigin::Cover`]. The original shows only that view, so the zoom
    /// is a widescreen difference that hides the geometry's edges.
    Cover,
    /// Uses authored scale and stretches the screen image horizontally about
    /// the view center by the visible width over the 320-column view width.
    ///
    /// It is for geometry sized to the 320 by 240 view that must keep its
    /// vertical placement. The stretch is a widescreen difference that moves
    /// the geometry's side edges to the window edges.
    Widen,
}

impl MeshRecipe {
    /// Supplies a two-tick identity clip of mesh zero at invocation placement.
    ///
    /// Definitions override the mesh, animation and selected birth properties.
    /// The value is a plain literal so constant recipes can use it as their
    /// update base. The default uses source textures and authored sizing and has no motion,
    /// visual slot, spin, birth distribution or alternate material.
    pub const DEFAULT: Self = Self {
        texture: MeshTexture::Source,
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::INVOCATION,
        animation: MeshAnimation::Tween {
            ticks: 2,
            from: MeshSample::IDENTITY,
            to: MeshSample::IDENTITY,
            color_delay: 0,
        },
        motion: None,
        visual: None,
        spin: Vec3::ZERO,
        sizing: MeshSizing::Authored,
        scatter: None,
        alternate: None,
        overlay_order: 0,
        continuity: None,
    };
}

impl MeshAnimation {
    /// Holds the identity sample for a duration of 2..=4096 ticks at 15 Hz.
    pub const fn hold(ticks: u16) -> Self {
        Self::Tween {
            ticks,
            from: MeshSample::IDENTITY,
            to: MeshSample::IDENTITY,
            color_delay: 0,
        }
    }

    /// Returns the clip duration in battle frames: the number of samples that [`Self::sample`] expands.
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Samples(samples) => samples.len(),
            Self::Keyframes { ticks, .. } | Self::Tween { ticks, .. } => usize::from(*ticks),
        }
    }

    /// Expands a clip into fixed samples used by interpolated presentation.
    ///
    /// Callers use operands accepted by [`super::EffectOperation::check`].
    pub(crate) fn sample(&self) -> Arc<[MeshSample]> {
        match self {
            Self::Samples(samples) => samples.clone(),
            Self::Keyframes { ticks, frames } => {
                let mut samples = Vec::with_capacity(usize::from(*ticks));
                let mut segment = 0;
                for age in 0..*ticks {
                    while frames.get(segment + 1).is_some_and(|next| next.tick < age) {
                        segment += 1;
                    }
                    let Some(from) = frames.get(segment) else {
                        break;
                    };
                    let sample = match frames.get(segment + 1) {
                        Some(to) => {
                            let fraction =
                                f32::from(age - from.tick) / f32::from(to.tick - from.tick);
                            from.sample.interpolate(&to.sample, fraction)
                        }
                        None => from.sample.clone(),
                    };
                    samples.push(sample);
                }
                samples.into()
            }
            Self::Tween {
                ticks,
                from,
                to,
                color_delay,
            } => (0..*ticks)
                .map(|age| {
                    let amount = if *ticks > 1 {
                        f32::from(age) / f32::from(ticks - 1)
                    } else {
                        0.0
                    };
                    let color_ticks = ticks.saturating_sub(1).saturating_sub(*color_delay);
                    let color_amount = if color_ticks == 0 {
                        0.0
                    } else {
                        f32::from(age.saturating_sub(*color_delay)) / f32::from(color_ticks)
                    };
                    let mut sample = from.interpolate(to, amount);
                    sample.display_mix = from.display_mix.lerp(to.display_mix, color_amount);
                    sample
                })
                .collect::<Vec<_>>()
                .into(),
        }
    }
}
