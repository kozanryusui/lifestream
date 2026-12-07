//! Defines Blizzaga, whose radial ice meshes close in and break apart as compiled triangles.
//!
//! [`Blizzaga`] chooses its branch on the first tick. A cast with one distinct
//! recipient plays the single-target branch at the recipient's first
//! attachment; other casts play the multiple-target branch at the recipients'
//! center. Grouped Magic casts play [`super::BRIZAG2`] instead; the Item
//! variant `0x21` always plays this tree.
//!
//! # Single-target timeline
//!
//! The center is the recipient's first attachment. With native recipient
//! size `s`, the radius is `R = min(s + 0x100, 0x66c)`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x79` at the recipients' center. |
//! | 1, 2, 3, 7, 9, 10 | Starts six `BRIZAG_1` ice meshes per age. |
//! | 24 | Raises the white screen overlay over one battle frame. |
//! | 26 | Lowers the overlay over four battle frames; starts the `BRIZAG_2` shell for 11 frames. |
//! | 37 | Starts the 256 compiled triangles for 23 frames. |
//! | 41 | Reveals every result. |
//! | 59 | Ends after the last triangle draw. |
//!
//! # Multiple-target timeline
//!
//! The center is the recipients' center at native height `-0x500`, with
//! radius `R = 0x700`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xa3` on channel 2 at the recipients' center. |
//! | 0..=3 | Starts the 18 rings at their birth ages. |
//! | 20 | Plays sound `0x79`. |
//! | 21, 22, 23, 27, 29, 30 | Starts six ice meshes per age. |
//! | 44 | Raises the white screen overlay over one battle frame. |
//! | 46 | Lowers the overlay over four battle frames; starts the shell for two frames. |
//! | 48 | Starts the compiled triangles for 33 frames. |
//! | 54 | Reveals every result. |
//! | 80 | Ends after the last triangle draw. |
//!
//! # Ice meshes
//!
//! Each ice mesh `c` of birth phase `p` turns by native Euler `(x, y, 0)`
//! (`Ry * Rx * Rz`) from the angle tables and sits at the turned native vector
//! `(0, -d, 0)` from the center, at Q12 scale `trunc(min(R, 1000) * 0x1000 / 1250)`.
//! The distance `d` starts at random `4000..=5999` and falls by a step after
//! each draw, with a floor of zero.
//!
//! | Phases | Step | Draws | Control |
//! | --- | --- | --- | --- |
//! | 0..=2 | `trunc(d / h)` with hold `h = [4, 5, 6][p] + (d & 3)` | `h + 7` | `128` before age `h`, then `128 - 21 * (age - h)` |
//! | 3..=5 | `trunc(d / ([4, 5, 6][p - 3] + (d & 3)))` | `25 - [7, 9, 10][p - 3]` | `128` |
//!
//! Controls below `128` keep `2 * control / 255` of the mesh colors and take
//! the rest from the packed color.
//!
//! # Shell and triangles
//!
//! The `BRIZAG_2` shell and the triangles sit at the center at Q12 scale
//! `trunc(R * 0x1000 / 1000)` and mix toward black. The shell weight is the Q12
//! control `0x1000 - age * 0x200` (single target, zero from age 8) or
//! `0x1000 - age * 0x800` (multiple targets), as byte `min(control >> 4, 255) / 255`.
//!
//! Single-target triangles have a release delay
//! `n = trunc((c.y + 2200)^2 / 484000)` from the native centroid `c` (each sum
//! truncated by 3). The random 15-bit value `r` gives the Euler X step
//! `(r & 7) * 12` (positive when `r & 0x800`), the Euler Z step
//! `((r >> 3) & 7) * 12` (positive when `r & 0x4080`) and the native Y step
//! `-(n + 12) * ((r & 3) + 2)`. On phase `q = age - 5` from 6, a triangle with
//! `n < q` moves by its Y offset before the draw, then advances its angles,
//! offset and draw count. It turns by the new angles (`Rx * Rz`, Z first) and
//! mixes toward black by `(count - 3) * 585 / 0x1000` above count 3. The face
//! retires after the draw that reaches count 10. The Y offset is native world
//! units that the scale does not scale.
//!
//! Multiple-target triangles move along the Q12 unit normal of
//! `cross(v1 - v2, v0 - v1)`, reversed for the first 128 triangles. The
//! velocity is `normal * (r % 120 + 280) >> 12` and decreases by
//! `normal * (r % 12 + 9) >> 12` after each draw; a draw shows the offset
//! before its update. Phase `q = age - 2` mixes toward black by
//! `(q - 6) * 512 / 0x1000` above phase 6.
//!
//! # Stage fade
//!
//! The arena takes stage color black. The stage fade rises as `age * 0xcc`
//! before age 10, holds `0x800`, falls by `0xcc` per age from the 24th shell
//! age and ends at zero on the last age.
//!
//! # Packed color
//!
//! The shell sets a black [packed color](crate#packed-color) before it draws.
//! The ice meshes do not set a color:
//!
//! - Single target: the ice takes black.
//! - Multiple targets: the rings run before the ice in each battle frame, in
//!   birth order and table order within a birth age. Each ring leaves its
//!   fourth color after its fades, so a fading ice mesh mixes toward that
//!   color of the last living ring, and toward black after the last ring
//!   ends on age 43.
//!
//! # Differences
//!
//! - Children run on their birth frame, as in the isolated slot schedule.
//! - The rings and turned offsets use floating-point rotation instead of Q12
//!   matrix products; the difference is below one native unit.

mod data;

use crate::native::{word, world_float, wrap};
use crate::random::{rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FragmentFace,
        FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot, FragmentSource,
        FragmentSources, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, OverlayRamp, PointSelection, Polygon, PolygonRecipe, PolygonShape,
        PolygonVertex, SoundRecipe, SoundVoice,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::ColoredFace,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::rngs::SmallRng;
use std::{borrow::Cow, collections::BTreeSet, num::NonZeroU8};

const ICE_SOUND: u16 = 0x79;
const RING_SOUND: u16 = 0xa3;

/// Declares the ice and shell meshes and the compiled triangles.
///
/// Both descriptors use flags `0xb1`, which select additive blending, with
/// native geometry multipliers 25 and 50. The archive folder holds no
/// `BRIZAG_2` geometry member; it resolves at the archive root. The triangles
/// draw as blended Gouraud packets, which select additive blending.
pub(crate) static BLIZZAGA: EffectScript = EffectScript {
    name: "brizag",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                ICE,
                "ff7/data/battle/magic/brizag/brizag_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            geometry_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                SHELL,
                "ff7/data/battle/magic/brizag/brizag_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(SHARDS),
            mesh: LmdGeometry::Table(&data::SHARDS),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&Blizzaga { plan: None }),
};

/// Identifies the `BRIZAG_1` ice mesh.
const ICE: usize = 0;

/// Identifies the `BRIZAG_2` shell mesh.
const SHELL: usize = 1;

/// Identifies the compiled breakup triangles.
const SHARDS: usize = 2;

/// Identifies the saved center and its frame.
const CENTER: usize = 0;

/// Identifies the saved recipients' center on the ground and its frame.
const MASK: usize = 1;

/// Plays the single-target or multiple-target branch chosen on the first tick.
#[derive(Clone)]
struct Blizzaga {
    /// Branch chosen on age 0; absent before the first tick.
    plan: Option<Plan>,
}

/// Selects the branch and its native radius.
#[derive(Clone)]
enum Plan {
    /// Plays at the only distinct recipient's first attachment.
    Single {
        /// Recipient whose branch binds every operation.
        recipient: usize,
        /// Native radius `min(size + 0x100, 0x66c)`.
        radius: i32,
    },
    /// Plays at the recipients' center at native height `-0x500` with native radius `0x700`.
    Multiple,
}

/// Lists the ice birth ages of the six phases, relative to the ice schedule.
pub(super) const ICE_AGES: [u32; 6] = [1, 2, 3, 7, 9, 10];

/// Lists the ice hold divisors of the six phases.
const ICE_HOLDS: [i32; 6] = [4, 5, 6, 4, 5, 6];

/// Lists the native Euler X angle of each of the six meshes of a phase.
const ICE_PITCH: [i32; 6] = [0, 2048, 3072, 1024, 1024, 1024];

/// Lists the native Euler Y angle of each of the six meshes of a phase.
const ICE_YAW: [i32; 6] = [0, 0, 0, 0, 1024, 3072];

/// Lists the native Euler X offset of each phase.
const ICE_PITCH_PHASE: [i32; 6] = [0, 384, -384, 0, 512, 512];

/// Lists the native Euler Y offset of each phase.
const ICE_YAW_PHASE: [i32; 6] = [256, -256, 512, 0, -512, 512];

/// Lists the ring color words as RGB bytes; a ring reads four consecutive entries.
pub(super) const RING_COLORS: [[i32; 3]; 32] = [
    [0x02, 0x02, 0x02],
    [0x08, 0x08, 0x16],
    [0x04, 0x04, 0x06],
    [0x2a, 0x2a, 0x50],
    [0x01, 0x01, 0x03],
    [0x09, 0x09, 0x18],
    [0x04, 0x04, 0x07],
    [0x32, 0x30, 0x58],
    [0x02, 0x02, 0x06],
    [0x10, 0x10, 0x20],
    [0x06, 0x06, 0x0a],
    [0x40, 0x3a, 0x68],
    [0x04, 0x04, 0x06],
    [0x11, 0x11, 0x22],
    [0x0a, 0x06, 0x0e],
    [0x3e, 0x3e, 0x68],
    [0x04, 0x02, 0x03],
    [0x19, 0x10, 0x1e],
    [0x06, 0x02, 0x05],
    [0x44, 0x3e, 0x52],
    [0x02, 0x04, 0x02],
    [0x0c, 0x14, 0x10],
    [0x03, 0x07, 0x05],
    [0x1e, 0x2e, 0x50],
    [0x03, 0x03, 0x02],
    [0x12, 0x0f, 0x10],
    [0x04, 0x04, 0x04],
    [0x42, 0x3e, 0x34],
    [0x05, 0x03, 0x02],
    [0x0e, 0x0e, 0x1e],
    [0x04, 0x04, 0x0e],
    [0x2a, 0x2a, 0x68],
];

/// Describes a rotating ring of two Gouraud quad bands per segment.
///
/// Positions and lengths are native units, angles use `0x1000` units per
/// turn and ages are battle frames from the ring's birth.
pub(super) struct Ring {
    /// Birth age relative to the owner schedule.
    pub(super) birth: u32,
    /// Native Y of the ring origin, absolute.
    height: i32,
    /// Initial native yaw of the ring.
    yaw: i32,
    /// Yaw step per age once the segment count reached its maximum.
    yaw_step: i32,
    /// Initial segment count.
    count: i32,
    /// Segment count change per age, nonnegative.
    growth: i32,
    /// Maximum segment count, at least 2.
    limit: i32,
    /// Native Y angle between consecutive profile points.
    turn: i32,
    /// Last drawn age.
    last: i32,
    /// Age that starts the closing fade.
    fade_start: i32,
    /// Closing fade divisor, positive.
    fade_ticks: i32,
    /// Native radius of the profile's outer point.
    radius: i32,
    /// Native half-height of the profile.
    rise: i32,
    /// Native profile width.
    width: i32,
    /// First of the four consecutive [`RING_COLORS`] entries.
    color: usize,
}

/// Builds a [`Ring`] from its source record fields in source order.
#[allow(clippy::too_many_arguments)]
pub(super) const fn ring(
    birth: u32,
    height: i32,
    yaw: i32,
    yaw_step: i32,
    count: i32,
    growth: i32,
    limit: i32,
    turn: i32,
    last: i32,
    fade_start: i32,
    fade_ticks: i32,
    radius: i32,
    rise: i32,
    width: i32,
    color: usize,
) -> Ring {
    Ring {
        birth,
        height,
        yaw,
        yaw_step,
        count,
        growth,
        limit,
        turn,
        last,
        fade_start,
        fade_ticks,
        radius,
        rise,
        width,
        color,
    }
}

/// Turns a native vector about native Y by `angle` in `0x1000` units per turn and truncates it to signed 16 bits.
fn turn_y(angle: i32, point: IVec3) -> IVec3 {
    let radians = f64::from(angle) * Angle::RADIANS_PER_UNIT_F64;
    let (sin, cos) = radians.sin_cos();
    let x = f64::from(point.x);
    let z = f64::from(point.z);
    IVec3::new(
        i32::from((cos * x + sin * z) as i16),
        point.y,
        i32::from((cos * z - sin * x) as i16),
    )
}

/// Mixes RGB bytes from `from` toward `to` by the Q12 weight `weight`, saturating each channel.
fn mix(from: [i32; 3], to: [i32; 3], weight: i32) -> [i32; 3] {
    [0, 1, 2].map(|lane| (from[lane] + Q12(weight).mul(to[lane] - from[lane])).clamp(0, 255))
}

/// Returns the ring's four colors on `age` after the opening and closing fades.
///
/// Before age 6 the colors mix toward black by `0x1000 - age * 0x2aa`; from
/// the fade start they mix by `trunc(0x1000 / fade_ticks) * (age - fade_start)`.
fn ring_colors(ring: &Ring, age: i32) -> Result<[[i32; 3]; 4]> {
    let mut colors = [[0; 3]; 4];
    for (index, color) in colors.iter_mut().enumerate() {
        *color = *RING_COLORS
            .get(ring.color + index)
            .context("ring color index exceeds the color table")?;
    }
    let weight = if age < ring.fade_start {
        (age < 6).then(|| 0x1000 - age * 0x2aa)
    } else {
        Some(0x1000 / ring.fade_ticks * (age - ring.fade_start))
    };
    if let Some(weight) = weight {
        colors = colors.map(|color| mix(color, [0; 3], weight));
    }
    Ok(colors)
}

/// Builds a ring's additive Gouraud quads for every age at `anchor`, the recipients' center on the ground.
///
/// The profile points `P = (R, 0, 0)`, `A = (R - 2W, -H, 0)` and
/// `B = (R - W, H, 0)` turn by the ring's step per segment. Segment `j` of
/// `N` draws quads `(oldA, newA, oldP, newP)` and `(oldP, newP, oldB, newB)`,
/// colored by the previous and current mixes `T0 = mix(C0, C1, t)` and
/// `T2 = mix(C2, C3, t)` with `t = trunc(k * 0x1000 / trunc(N / 2))`, where
/// `k = j + 1` before the midpoint and `N - j` afterward. The ring origin
/// turns by its yaw at native height `Y`. After each draw the yaw advances
/// once the count reached its maximum, then the count grows and clamps into
/// `2..=maximum`.
pub(super) fn ring_operation(ring: &Ring, anchor: EffectAnchor) -> Result<EffectOperation> {
    ensure!(
        ring.fade_ticks > 0 && ring.limit >= 2 && ring.growth >= 0 && ring.last >= 0,
        "ring record is invalid"
    );
    let mut polygons: Vec<(u16, Vec<PolygonShape>)> = Vec::new();
    let (mut yaw, mut count) = (ring.yaw, ring.count.clamp(2, ring.limit));
    for age in 0..=ring.last {
        let [c0, c1, c2, c3] = ring_colors(ring, age)?;
        let half = count / 2;
        let mut points = [
            IVec3::new(ring.radius, 0, 0),
            IVec3::new(ring.radius - 2 * ring.width, -ring.rise, 0),
            IVec3::new(ring.radius - ring.width, ring.rise, 0),
        ];
        let (mut previous_0, mut previous_2) = (c0, c2);
        // The ring origin turns by its yaw and sits at native height Y above the ground center.
        let place = |point: IVec3| world_float(turn_y(yaw, point) + IVec3::new(0, ring.height, 0));
        for segment in 0..count {
            let turned = points.map(|point| turn_y(ring.turn, point));
            let [old_p, old_a, old_b] = points.map(place);
            let [new_p, new_a, new_b] = turned.map(place);
            let k = if segment < half {
                segment + 1
            } else {
                count - segment
            };
            let weight = Q12::ratio(k, half).0;
            let current_0 = mix(c0, c1, weight);
            let current_2 = mix(c2, c3, weight);
            let vertex = |position: Vec3, color: [i32; 3]| PolygonVertex {
                position,
                offset: Vec2::ZERO,
                color: color::flat_rgb(IVec3::from_array(color)),
            };
            let quads = [
                PolygonShape::Quad([
                    vertex(old_a, previous_0),
                    vertex(new_a, current_0),
                    vertex(old_p, previous_2),
                    vertex(new_p, current_2),
                ]),
                PolygonShape::Quad([
                    vertex(old_p, previous_2),
                    vertex(new_p, current_2),
                    vertex(old_b, previous_0),
                    vertex(new_b, current_0),
                ]),
            ];
            for (band, quad) in quads.into_iter().enumerate() {
                let index = segment as usize * 2 + band;
                match polygons.get_mut(index) {
                    Some((_, frames)) => frames.push(quad),
                    None => polygons.push((age as u16, vec![quad])),
                }
            }
            previous_0 = current_0;
            previous_2 = current_2;
            points = turned;
        }
        if count >= ring.limit {
            yaw += ring.yaw_step;
        }
        count = (count + ring.growth).clamp(2, ring.limit);
    }
    let polygons = polygons
        .into_iter()
        .map(|(delay, frames)| Polygon {
            delay,
            frames: frames.into(),
        })
        .collect::<Vec<_>>();
    Ok(EffectOperation::Polygons(PolygonRecipe::new(
        anchor,
        polygons.into(),
    )))
}

/// Returns the packed color in RGB bytes that the multiple-target ice meshes take on owner age `age`.
///
/// The rings run before the ice in each battle frame, in birth order and in
/// table order within a birth age. Each ring leaves its fourth color after its
/// opening and closing fades. The last living ring sets the color; without a
/// living ring the color stays black from the frame reset.
fn multiple_tint(age: i32) -> Result<[i32; 3]> {
    let mut rings = data::RINGS.iter().collect::<Vec<_>>();
    rings.sort_by_key(|ring| ring.birth);
    let mut tint = [0; 3];
    for ring in rings {
        let ring_age = age - ring.birth as i32;
        if (0..=ring.last).contains(&ring_age) {
            let [_, _, _, last] = ring_colors(ring, ring_age)?;
            tint = last;
        }
    }
    Ok(tint)
}

/// Builds the six ice meshes of birth `phase` at `anchor` with mesh `mesh` and native radius `radius`.
///
/// `tint` returns the packed color in RGB bytes that the meshes take on a
/// mesh age; the fading controls mix toward it.
pub(super) fn ice(
    phase: usize,
    radius: i32,
    mesh: usize,
    anchor: &EffectAnchor,
    random: &mut SmallRng,
    tint: &dyn Fn(i32) -> Result<[i32; 3]>,
) -> Result<Vec<EffectOperation>> {
    let hold_base = *ICE_HOLDS.get(phase).context("ice phase is invalid")?;
    let birth = *ICE_AGES.get(phase).context("ice phase is invalid")? as i32;
    let pitch_phase = *ICE_PITCH_PHASE.get(phase).context("ice phase is invalid")?;
    let yaw_phase = *ICE_YAW_PHASE.get(phase).context("ice phase is invalid")?;
    // Q12 scale trunc(min(R, 1000) * 0x1000 / 1250).
    let scale = Q12::ratio(radius.min(1000), 1250).to_f32();
    let mut operations = Vec::with_capacity(6);
    for (pitch, yaw) in ICE_PITCH.iter().zip(ICE_YAW) {
        let mut distance = rand_mod(random, 2000) + 4000;
        let hold = hold_base + (distance & 3);
        let step = distance / hold;
        let (draws, early) = if phase < 3 {
            (hold + 7, true)
        } else {
            (25 - birth, false)
        };
        let rotation = euler_yxz(IVec3::new(pitch + pitch_phase, yaw + yaw_phase, 0));
        let mut samples = Vec::with_capacity(draws as usize);
        for age in 0..draws {
            let control = if early && age >= hold {
                128 - 21 * (age - hold)
            } else {
                128
            };
            samples.push(MeshSample {
                transform: Transform {
                    // The turned native vector (0, -d, 0) converts to Bevy (0, d, 0).
                    translation: rotation * Vec3::new(0.0, distance as f32 * BATTLE_SCALE, 0.0),
                    rotation,
                    scale: Vec3::splat(scale),
                },
                // Controls below 0x80 keep `2 * control / 255` of the mesh colors and
                // take the rest from the packed color.
                display_mix: color::flat_rgb(IVec3::from_array(tint(age)?))
                    .extend(1.0 - color::modulation(control)),
                ..MeshSample::IDENTITY
            });
            distance = (distance - step).max(0);
        }
        operations.push(EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(mesh),
            anchor: anchor.clone(),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        }));
    }
    Ok(operations)
}

/// Builds the stage fade lease: stage color black at Q12 fades `fades`, one per battle frame.
pub(super) fn stage(fades: impl Iterator<Item = i32>) -> EffectOperation {
    EffectOperation::ArenaFade {
        recipe: ArenaFadeRecipe {
            samples: Cow::Owned(fades.map(color::stage_weight).collect()),
            color: Vec3::ZERO,
        },
        target: ArenaTarget::Modulate,
    }
}

/// Returns the recipients' center: the midpoint of the native X/Z placement bounds at ground height.
///
/// Each midpoint truncates toward zero in native units. Visual-only
/// invocations use the invocation position.
pub(super) fn mask_center(context: &EffectContext) -> Vec3 {
    let mut bounds: Option<(IVec2, IVec2)> = None;
    for point in context.recipient_points.iter().flatten() {
        // Bevy X/Z convert to native X and -Z at the battle scale.
        let native = IVec2::new(
            (point.placement.x / BATTLE_SCALE).round() as i32,
            (-point.placement.z / BATTLE_SCALE).round() as i32,
        );
        bounds = Some(match bounds {
            Some((low, high)) => (low.min(native), high.max(native)),
            None => (native, native),
        });
    }
    match bounds {
        Some((low, high)) => {
            let middle = (low + high) / 2;
            world_float(IVec3::new(middle.x, 0, middle.y))
        }
        None => Vec3::new(context.origin.x, 0.0, context.origin.z),
    }
}

/// Builds the operations that save the world position `position` in frame and anchor slot `slot`.
pub(super) fn save_point(slot: usize, position: Vec3) -> [EffectOperation; 2] {
    [
        EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(slot),
            origin: EffectAnchor::INVOCATION,
            axes: Vec3::ZERO,
            heading: FrameHeading::Direction(Vec3::Z),
            offset: position,
            reach: None,
            floor: false,
        }),
        EffectOperation::CaptureAnchor {
            slot: AnchorSlot(slot),
            anchor: EffectAnchor::frame(slot, Vec3::ZERO).unshifted(),
        },
    ]
}

/// Returns a saved anchor slot without a camera-ray offset.
pub(super) const fn saved(slot: usize) -> EffectAnchor {
    EffectAnchor::saved(slot).unshifted()
}

/// Builds the black-tinted shell at the center with Q12 `scale` and Q12 controls `controls`.
fn shell(scale: i32, controls: &[i32]) -> EffectOperation {
    let samples = controls
        .iter()
        .map(|control| MeshSample {
            display_mix: color::keep(color::inverse_level(*control)),
            ..MeshSample::scaled(Q12(scale).to_f32())
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(SHELL),
        anchor: saved(CENTER),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the compiled triangles at the center with Q12 `scale` along `path` for `ticks` battle frames.
fn shards(
    scale: i32,
    ticks: u16,
    path: &'static dyn FragmentPath,
    sources: Option<FragmentSources>,
) -> EffectOperation {
    let mut split = FragmentRecipe::new(SHARDS, ticks);
    split.snapshot = FragmentSnapshot::Geometry {
        anchor: saved(CENTER),
        offset: Vec3::ZERO,
        shape: 0.0,
    };
    split.scale = Q12(scale).to_f32();
    split.motion.path = Some(path);
    split.release.mode = FragmentFade::Constant;
    split.sources = sources;
    EffectOperation::Fragments(split)
}

/// Returns the native vertices of a compiled breakup triangle.
fn triangle(face: &ColoredFace) -> Result<[IVec3; 3]> {
    let ColoredFace::Triangle { vertices, .. } = face else {
        bail!("Blizzaga breakup faces are triangles");
    };
    let mut corners = [IVec3::ZERO; 3];
    for (corner, index) in corners.iter_mut().zip(vertices) {
        let [x, y, z] = data::SHARDS_POSITIONS
            .get(usize::from(*index))
            .context("Blizzaga breakup vertex is absent")?;
        *corner = IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z));
    }
    Ok(corners)
}

/// Returns a pose that hides a face.
fn hidden() -> FragmentPose {
    FragmentPose {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ZERO,
        darkness: 0.0,
        texture_offset: Vec2::ZERO,
    }
}

/// Moves the single-target triangles by their centroid release delays.
///
/// The split's offsets hold a world unit along X, so the path places the
/// native Y offsets in world units independent of the recipe scale.
#[derive(Debug)]
struct Release;

/// Supplies the single-target breakup path.
static RELEASE: Release = Release;

/// Defines the first single-target triangle phase.
const RELEASE_PHASE: i32 = 6;

/// Defines the single-target triangle display duration in battle frames.
const RELEASE_TICKS: u16 = 23;

impl FragmentPath for Release {
    fn poses(
        &self,
        _faces: &[FragmentFace],
        _random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        bail!("Blizzaga release path requires a world unit offset")
    }

    fn poses_from(
        &self,
        faces: &[FragmentFace],
        sources: &[FragmentSource],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == data::SHARDS.colored.len(),
            "Blizzaga breakup expects the compiled triangles"
        );
        // A world unit along X spans this many mesh-local units.
        let units = sources
            .first()
            .context("Blizzaga release path requires a world unit offset")?
            .position
            .x;
        let mut poses = Vec::with_capacity(faces.len());
        for face in data::SHARDS.colored {
            let [a, b, c] = triangle(face)?;
            let centroid_y = (a.y + b.y + c.y) / 3;
            // 0x49da40 / 10 = 484000.
            let delay = word((centroid_y + 0x898).pow(2) / 484000);
            let r = rand15(random);
            let step_x = (r & 7) * 12 * if r & 0x800 != 0 { 1 } else { -1 };
            let step_z = ((r >> 3) & 7) * 12 * if r & 0x4080 != 0 { 1 } else { -1 };
            let step_y = word(-(delay + 12) * ((r & 3) + 2));
            let (mut x, mut z, mut offset, mut count) = (0, 0, 0, 0);
            let mut face_poses = Vec::with_capacity(usize::from(RELEASE_TICKS));
            for phase in RELEASE_PHASE..RELEASE_PHASE + i32::from(RELEASE_TICKS) {
                if count >= 10 {
                    break;
                }
                let mut moved = 0;
                if delay < phase {
                    moved = offset;
                    x = word(x + step_x);
                    z = word(z + step_z);
                    offset = word(offset + step_y);
                    count += 1;
                }
                let weight = if count > 3 { (count - 3) * 585 } else { 0 };
                face_poses.push(FragmentPose {
                    // Native Y converts to Bevy -Y; world units convert to mesh-local units.
                    translation: Vec3::new(0.0, -(moved as f32) * BATTLE_SCALE * units, 0.0),
                    rotation: euler_xyz(IVec3::new(x, 0, z)),
                    scale: Vec3::ONE,
                    darkness: Q12(weight).to_f32().min(1.0),
                    texture_offset: Vec2::ZERO,
                });
            }
            if face_poses.is_empty() {
                face_poses.push(hidden());
            }
            poses.push(face_poses);
        }
        Ok(poses)
    }
}

/// Moves the multiple-target triangles along their face normals.
#[derive(Debug)]
struct Burst;

/// Supplies the multiple-target breakup path.
static BURST: Burst = Burst;

/// Defines the multiple-target triangle display duration in battle frames.
const BURST_TICKS: u16 = 33;

/// Returns the truncated Q12 cross product of two native vectors, as the original's float helper does.
fn cross_q12(left: IVec3, right: IVec3) -> IVec3 {
    let product = left.as_dvec3().cross(right.as_dvec3()) / 4096.0;
    IVec3::new(product.x as i32, product.y as i32, product.z as i32)
}

/// Converts a Q12 vector times `magnitude`, arithmetic-shifted by 12, to signed 16-bit components.
pub(super) fn scaled_q12(unit: IVec3, magnitude: i32) -> IVec3 {
    wrap(Q12Vec3(unit).scale(magnitude))
}

impl FragmentPath for Burst {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        ensure!(
            faces.len() == data::SHARDS.colored.len(),
            "Blizzaga breakup expects the compiled triangles"
        );
        let mut poses = Vec::with_capacity(faces.len());
        for (index, face) in data::SHARDS.colored.iter().enumerate() {
            let [a, b, c] = triangle(face)?;
            let mut normal = normalize_exact(cross_q12(b - c, a - b)).0;
            if index < 128 {
                normal = -normal;
            }
            let mut velocity = scaled_q12(normal, rand_mod(random, 120) + 280);
            let slowing = scaled_q12(normal, rand_mod(random, 12) + 9);
            let mut offset = IVec3::ZERO;
            let mut face_poses = Vec::with_capacity(usize::from(BURST_TICKS));
            for phase in 0..i32::from(BURST_TICKS) {
                let weight = if phase < 7 { 0 } else { (phase - 6) * 512 };
                face_poses.push(FragmentPose {
                    translation: world_float(offset),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                    darkness: Q12(weight).to_f32().min(1.0),
                    texture_offset: Vec2::ZERO,
                });
                offset = wrap(offset + velocity);
                velocity = wrap(velocity - slowing);
            }
            poses.push(face_poses);
        }
        Ok(poses)
    }
}

/// Defines the age of the ice schedule that starts the shell.
const SINGLE_SHELL: u32 = 26;

/// Defines the multiple-target age that starts the ice schedule.
const MULTIPLE_ICE: u32 = 20;

/// Returns the single-target stage fade on `age`.
fn single_fade(age: u32) -> i32 {
    let age = age as i32;
    match age {
        0..10 => age * 0xcc,
        // The shell age 23 is cast age 49; the last age 59 forces zero.
        59.. => 0,
        _ => (0x800 - (age - 49).max(0) * 0xcc).max(0),
    }
}

/// Returns the multiple-target stage fade on `age`.
fn multiple_fade(age: u32) -> i32 {
    let age = age as i32;
    match age {
        0..10 => age * 0xcc,
        // The shell age 23 is cast age 69; the last age 80 forces zero.
        80.. => 0,
        _ => (0x800 - (age - 69).max(0) * 0xcc).max(0),
    }
}

impl Blizzaga {
    /// Chooses the branch and starts the first tick's sound, saved points and stage fade.
    fn begin(context: &mut EffectContext) -> Result<Plan> {
        let mask = mask_center(context);
        let distinct = context
            .recipient_points
            .iter()
            .flatten()
            .map(|point| point.identity)
            .collect::<BTreeSet<_>>();
        let single = if distinct.len() == 1 {
            context
                .recipient_points
                .iter()
                .enumerate()
                .find_map(|(index, point)| point.as_ref().map(|point| (index, point.extent)))
        } else {
            None
        };
        let plan = match single {
            Some((recipient, extent)) => Plan::Single {
                recipient,
                // The extent converts back from Bevy units to the native size.
                radius: ((extent / BATTLE_SCALE) as i32 + 0x100).min(0x66c),
            },
            None => Plan::Multiple,
        };
        let recipient = match &plan {
            Plan::Single { recipient, .. } => Some(*recipient),
            Plan::Multiple => None,
        };
        let mut branch = context.branch(recipient, 0);
        branch.start_all(save_point(MASK, mask))?;
        match &plan {
            Plan::Single { .. } => {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(CENTER),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                })?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    ICE_SOUND,
                    saved(MASK),
                )))?;
                branch.start(stage((0..60).map(single_fade)))?;
            }
            Plan::Multiple => {
                // Native Y -0x500 is Bevy Y 12.8.
                branch.start_all(save_point(
                    CENTER,
                    mask + Vec3::Y * 0x500 as f32 * BATTLE_SCALE,
                ))?;
                branch.start(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::at(RING_SOUND, saved(MASK)),
                })?;
                branch.start(stage((0..81).map(multiple_fade)))?;
            }
        }
        Ok(plan)
    }
}

impl EffectBehavior for Blizzaga {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let plan = match &self.plan {
            Some(plan) => plan.clone(),
            None => {
                let plan = Self::begin(context)?;
                self.plan = Some(plan.clone());
                plan
            }
        };
        let (recipient, radius, ice_start, last) = match &plan {
            Plan::Single { recipient, radius } => (Some(*recipient), *radius, 0, 59),
            Plan::Multiple => (None, 0x700, MULTIPLE_ICE, 80),
        };
        let mut operations = Vec::new();
        if let Plan::Multiple = plan {
            for ring in data::RINGS.iter().filter(|ring| ring.birth == age) {
                operations.push(ring_operation(ring, saved(MASK))?);
            }
            if age == MULTIPLE_ICE {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    ICE_SOUND,
                    saved(MASK),
                )));
            }
        }
        if let Some(phase) = ICE_AGES
            .iter()
            .position(|birth| age.checked_sub(ice_start) == Some(*birth))
        {
            let birth = age as i32;
            let tint = |ice_age: i32| match plan {
                Plan::Single { .. } => Ok([0; 3]),
                Plan::Multiple => multiple_tint(birth + ice_age),
            };
            operations.extend(ice(
                phase,
                radius,
                ICE,
                &saved(CENTER),
                &mut context.random,
                &tint,
            )?);
        }
        let shell_start = ice_start + SINGLE_SHELL;
        if age + 2 == shell_start {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }));
        }
        // Q12 scale trunc(R * 0x1000 / 1000).
        let scale = Q12::ratio(radius, 1000).0;
        if age == shell_start {
            operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::new(4).context("overlay duration is zero")?,
            }));
            operations.push(match plan {
                Plan::Single { .. } => {
                    let controls = (0..11)
                        .map(|age| if age < 8 { 0x1000 - age * 0x200 } else { 0 })
                        .collect::<Vec<_>>();
                    shell(scale, &controls)
                }
                Plan::Multiple => shell(scale, &[0x1000, 0x800]),
            });
        }
        let (shards_start, reveal) = match plan {
            Plan::Single { .. } => (shell_start + 11, shell_start + 15),
            Plan::Multiple => (shell_start + 2, shell_start + 8),
        };
        if age == shards_start {
            operations.push(match plan {
                Plan::Single { .. } => shards(
                    scale,
                    RELEASE_TICKS,
                    &RELEASE,
                    Some(FragmentSources::Offsets(&[Vec3::X])),
                ),
                Plan::Multiple => shards(scale, BURST_TICKS, &BURST, None),
            });
        }
        let mut branch = context.branch(recipient, 0);
        branch.start_all(operations)?;
        if age == reveal {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= last))
    }
}
