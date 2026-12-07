//! Defines enemy effect `0x5c`, rainbow line spirals that rise around each recipient, used by Aero3.
//!
//! The effect loads no assets. [`Spiral`] starts a recipient branch every
//! four ticks; each branch captures the recipient's attachment selector 0 on
//! its age 0 and plays sound `0xa3` at the recipient.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0..=59 | Draws and ages the shared segment pool. |
//! | 0, 2, .., 14 | Starts a spiral at the recipient. |
//! | 45..=59 | Lowers the shared intensity `I` by one after each draw. |
//! | 50 | Reveals the recipient's result. |
//! | 59 | Ends the branch and stops every spiral of the cast. |
//!
//! # Spirals
//!
//! Spiral `k` (of the branch's eight) uses the offset `o = [0, 8, 4, 2, 6, 1, 3, 5][k]`.
//! It lies at native Y `point.y + 0x80 * o - 0x232 + random % 100`, starts
//! at radius `200 + (sin(0x100 * o) * 600 >> 12)` and a random angle, and
//! grows by `5 + (sin(0x100 * o) * 5 >> 12)` per step. On each tick it takes
//! two steps; a step turns the angle by `0x100`, grows the radius and adds a
//! segment from the old to the new point (X from cosine, Z from sine) to the
//! pool, with phase 1 for the first step and 0 for the second. Every spiral
//! of the cast stops after the tick on which the first branch ends.
//!
//! # Segments
//!
//! Each branch, in branch order, draws every segment of the pool, then
//! raises each segment's phase by 2. A segment ends once its phase passes 15,
//! so overlapping branches shorten its life. A segment is a vertical quad
//! 100 native units high. Its new end takes color table entry `phase % 7`
//! and its old end entry `(phase + 1) % 7`; each channel is
//! `(entry * I >> 1) & 0xff` of 255, added to the screen. `I` starts at
//! `0x10`, so overlapping branches can drive it below zero, where the
//! channels wrap.
//!
//! # Differences
//!
//! - The original pool holds 200 segments and drops new ones while it is
//!   full. Lifestream adds every segment (capacity).
//! - Branches and spirals update in creation order. The original updates
//!   them in callback slot order, which can differ when a free slot is reused
//!   (slot order).

use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, PointSelection,
        Polygon, PolygonRecipe, PolygonShape, PolygonVertex, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the dispatch entry; the effect loads no assets.
pub(crate) static SPIRAL: EffectScript = EffectScript {
    name: "spiral",
    assets: &[],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Lists the segment colors as raw RGB channels.
const COLORS: [[i32; 3]; 7] = [
    [31, 3, 3],
    [31, 16, 6],
    [31, 31, 11],
    [0, 27, 9],
    [8, 31, 30],
    [4, 15, 29],
    [19, 0, 29],
];

/// Lists the height offset of each spiral of a branch, in start order.
const OFFSETS: [i32; 8] = [0, 8, 4, 2, 6, 1, 3, 5];

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 60;

/// Plays the recipient branches, the shared spirals and segment pool and the result reveals.
///
/// Action bindings must supply each recipient's attachment selector 0.
#[derive(Clone)]
struct Spiral {
    /// Native recipient point of each branch, captured on its age 0.
    points: Vec<Option<IVec3>>,
    /// Running spirals in start order.
    spirals: Vec<Coil>,
    /// Live segments of the shared pool in allocation order.
    segments: Vec<Segment>,
    /// Shared intensity `I`.
    intensity: i32,
    /// Reports whether a branch has ended, which stops every spiral.
    done: bool,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Spiral = Spiral {
    points: Vec::new(),
    spirals: Vec::new(),
    segments: Vec::new(),
    intensity: 0x10,
    done: false,
};

/// Stores a running spiral.
#[derive(Clone)]
struct Coil {
    /// Native center: the recipient X/Z and the spiral's Y.
    center: IVec3,
    /// Native angle, `0x1000` per turn.
    angle: i32,
    /// Native radius.
    radius: i32,
    /// Native radius step.
    step: i32,
}

/// Stores a segment of the shared pool.
#[derive(Clone)]
struct Segment {
    /// Native new end point.
    new: IVec3,
    /// Native old end point.
    old: IVec3,
    /// Color phase, raised by 2 per draw.
    phase: i32,
}

/// Returns the normalized RGB of color table entry `index` at intensity `intensity`.
fn color(index: i32, intensity: i32) -> Vec3 {
    let entry = COLORS[index.rem_euclid(7) as usize];
    // Each channel is the byte (entry * I >> 1) & 0xff.
    color::flat_rgb(IVec3::from_array(
        entry.map(|channel| ((channel * intensity) >> 1) & 0xff),
    ))
}

impl Coil {
    /// Takes two steps and returns their segments.
    fn advance(&mut self) -> [Segment; 2] {
        [1, 0].map(|phase| {
            let (sin, cos) = TRIG.sin_cos(Angle(self.angle));
            let old = IVec3::new(cos.mul(self.radius), 0, sin.mul(self.radius));
            self.angle += 0x100;
            self.radius += self.step;
            let (sin, cos) = TRIG.sin_cos(Angle(self.angle));
            let new = IVec3::new(cos.mul(self.radius), 0, sin.mul(self.radius));
            Segment {
                new: self.center + new,
                old: self.center + old,
                phase,
            }
        })
    }
}

impl Spiral {
    /// Draws every segment at the current intensity, ages them and returns the quads.
    fn draw(&mut self) -> Vec<Polygon> {
        let polygons = self
            .segments
            .iter()
            .map(|segment| {
                let new = color(segment.phase, self.intensity);
                let old = color(segment.phase + 1, self.intensity);
                let vertex = |point: IVec3, lift: i32, color: Vec3| PolygonVertex {
                    position: world_float(point + IVec3::new(0, lift, 0)),
                    offset: Vec2::ZERO,
                    color,
                };
                Polygon {
                    delay: 0,
                    frames: Arc::new([PolygonShape::Quad([
                        vertex(segment.new, -50, new),
                        vertex(segment.old, -50, old),
                        vertex(segment.new, 50, new),
                        vertex(segment.old, 50, old),
                    ])]),
                }
            })
            .collect();
        for segment in &mut self.segments {
            segment.phase += 2;
        }
        self.segments.retain(|segment| segment.phase <= 15);
        polygons
    }
}

impl EffectBehavior for Spiral {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            self.points = vec![None; context.recipients];
            root.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
        }
        let mut polygons = Vec::new();
        let mut branches = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age >= BRANCH_TICKS {
                continue;
            }
            if age == 0 {
                let point = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.first().cloned().flatten())
                    .context("spiral requires the recipient's attachment selector 0")?;
                if let Some(slot) = self.points.get_mut(recipient) {
                    *slot = Some(native(point));
                }
            }
            let Some(point) = self.points.get(recipient).cloned().flatten() else {
                continue;
            };
            polygons.extend(self.draw());
            if age < 16 && age % 2 == 0 {
                let offset = OFFSETS[(age / 2) as usize];
                let height = point.y + 0x80 * offset - 0x232 + context.random.random_range(0..100);
                let (sine, _) = TRIG.sin_cos(Angle(0x100 * offset));
                let angle = context.random.random_range(0..0x1000);
                self.spirals.push(Coil {
                    center: IVec3::new(point.x, height, point.z),
                    angle,
                    radius: 200 + (sine.mul(600)),
                    step: 5 + (sine.mul(5)),
                });
            }
            if age > 44 {
                self.intensity -= 1;
            }
            if age + 1 == BRANCH_TICKS {
                self.done = true;
            }
            branches.push((recipient, age));
        }
        // The spirals run after the branches and stop after the tick that ends the first branch.
        for coil in &mut self.spirals {
            self.segments.extend(coil.advance());
        }
        if self.done {
            self.spirals.clear();
        }
        if !polygons.is_empty() {
            root.push(EffectOperation::Polygons(PolygonRecipe::new(
                EffectAnchor::frame(WORLD, Vec3::ZERO),
                polygons.into(),
            )));
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for (recipient, age) in branches {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0xa3,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
            }
            if age == 50 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
