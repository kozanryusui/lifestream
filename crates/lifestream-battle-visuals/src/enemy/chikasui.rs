//! Defines CHIKASUI, ONSEN and MAGMA, fountains of drops from the acting enemy.
//!
//! Sewer plays [`CHIKASUI`](crate::enemy::chikasui::CHIKASUI), Hot Springs plays
//! [`ONSEN`](crate::enemy::chikasui::ONSEN) and Magma plays
//! [`MAGMA`](crate::enemy::chikasui::MAGMA). [`Fountain`] starts a recipient branch every four
//! ticks. Each branch captures the acting enemy's attachment selector 9 on its age 0 as the cast's
//! shared origin and starts an emitter.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`. A
//! branch lasts `L` ticks: 70 for CHIKASUI and ONSEN, 80 for MAGMA.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Moves the shared origin and starts the branch's emitter. |
//! | 0..L | ONSEN and MAGMA: add the screen overlay. |
//! | 0..L | MAGMA: moves the camera focus by native Y `+0x20` on even ages and `-0x20` on odd ages; the change reaches the view on the next tick. |
//! | 60 | Reveals the recipient's result. |
//! | L | Ends the branch; the emitter runs until its drops end. |
//!
//! Invocation age 0 plays sound `0x10b` (CHIKASUI, ONSEN) or `0x165` (MAGMA)
//! at the acting enemy.
//!
//! # Drops
//!
//! The cast shares one pool of drops. Each live emitter, in branch order, on
//! each tick:
//!
//! 1. Draws every live drop with the fixed `MIZU`, `ONSEN` or `MAGMA` sprite.
//! 2. On emitter ages `e = 0..=59`, adds `floor((60 - e) / 5) + 1` drops.
//! 3. Moves every live drop by its velocity and adds 20 to its native Y
//!    velocity. The first tick on which the Y velocity turns from negative to
//!    nonnegative sets the fade age `p` to 1; later ticks raise it, and the
//!    drop ends at `p = 16`.
//! 4. Ends after emitter age 60 once the pool was empty at its draw.
//!
//! A drop starts at the shared origin plus `(cos(a) * r >> 12, 0, sin(a) * r >> 12)`
//! with `r = random % 200`, with a horizontal velocity of radius
//! `random % 100` at another angle and a native Y velocity
//! `(sin(e << 10) * 20 >> 12) - 350 + 2 * e`. Its Q12 scale is
//! `0x800 + 0x200 * (random % 4)` for CHIKASUI and ONSEN and
//! `0xc00 - 30 * e + 0x200 * (random % 4)` for MAGMA. It draws at gray
//! `0x80 - 8 * p`; the sprite path doubles a channel below 128, so the drop
//! is white before its apex and darkens by `0x10` per tick after it.
//!
//! # Overlay
//!
//! Each ONSEN branch adds a gray screen overlay `(g, g, g)` and each MAGMA
//! branch a red overlay `(g, 0, 0)` on its draws. The cast shares the byte
//! `g`: after each draw it rises by 4 on branch ages 0..=15 and falls by 4 on
//! ages `L - 15..L`.
//!
//! # Differences
//!
//! - The original never resets the overlay byte, so a cast ends at 4 and the
//!   next cast starts there. Lifestream starts every cast at zero
//!   (shared-state side effect between casts).
//! - The original pool holds 300 drops and drops births while it is full.
//!   Lifestream adds every drop (capacity).
//! - The shared pool assumes that the emitters update in creation order. The
//!   original updates them in pool slot order, which can differ when the pool
//!   reuses a free slot (slot order).

use super::frames::continued;
use crate::native::{native, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        CameraRecipe, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the `MIZU` drop and the dispatch entry of Sewer.
///
/// Packed palette `0x7808` selects row 0.
pub(crate) static CHIKASUI: EffectScript = EffectScript {
    name: "chikasui",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            DROP.0,
            "ff7/data/battle/special/chikasui/mizu.s",
            SpriteTextures::Single("ff7/data/battle/special/chikasui/mizu.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        OVERLAY_QUAD,
    ],
    entries: &EffectScriptEntry::start(&SEWER),
};

/// Declares the `ONSEN` drop, the overlay and the dispatch entry of Hot Springs.
///
/// Packed palette `0x7808` selects row 0. The effect directory has no
/// files, so they load from the battle directory.
pub(crate) static ONSEN: EffectScript = EffectScript {
    name: "onsen",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            DROP.0,
            "ff7/data/battle/onsen.s",
            SpriteTextures::Single("ff7/data/battle/onsen.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        OVERLAY_QUAD,
    ],
    entries: &EffectScriptEntry::start(&HOT_SPRINGS),
};

/// Declares the `MAGMA` drop, the overlay and the dispatch entry of Magma.
///
/// Packed palette rows 480 give row 0 of the single-palette `CHIKA00` image.
pub(crate) static MAGMA: EffectScript = EffectScript {
    name: "magma",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            DROP.0,
            "ff7/data/battle/special/magma/magma.s",
            SpriteTextures::Single("ff7/data/battle/special/magma/chika00.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        OVERLAY_QUAD,
    ],
    entries: &EffectScriptEntry::start(&MAGMA_FOUNTAIN),
};

/// Declares the untextured overlay quad that covers the 320x240 logical viewport.
const OVERLAY_QUAD: EffectAsset =
    EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive));

/// Identifies the drop bank.
const DROP: SpriteAssetId = SpriteAssetId(0);
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(0);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the fade age that ends a drop.
const FADE_TICKS: i32 = 16;

/// Plays the recipient branches, the shared drop pool, the optional overlay, the optional focus shake and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 9.
#[derive(Clone)]
struct Fountain {
    /// Sound id played at invocation age 0.
    sound: u16,
    /// Branch duration in battle frames.
    branch_ticks: u32,
    /// Q12 drop scale at emitter age 0, before the random `0x200` steps.
    scale: i32,
    /// Q12 drop scale decrease per emitter age.
    scale_step: i32,
    /// Overlay channel mask that the byte `g` multiplies; `None` draws no overlay.
    overlay: Option<Vec3>,
    /// Reports whether each branch moves the camera focus.
    shake: bool,
    /// Native shared origin, moved by each branch's age 0.
    origin: IVec3,
    /// Emitter state of each branch: its age and whether it still runs.
    emitters: Vec<Option<(u32, bool)>>,
    /// Live drops of the shared pool in allocation order.
    pool: Vec<Droplet>,
    /// Shared overlay byte `g`.
    gray: u8,
    /// Continuity key of the next started drop.
    keys: u16,
}

/// Supplies the Sewer state cloned at each start.
static SEWER: Fountain = Fountain {
    sound: 0x10b,
    branch_ticks: 70,
    scale: 0x800,
    scale_step: 0,
    overlay: None,
    shake: false,
    origin: IVec3::ZERO,
    emitters: Vec::new(),
    pool: Vec::new(),
    gray: 0,
    keys: 0,
};

/// Supplies the Hot Springs state cloned at each start.
static HOT_SPRINGS: Fountain = Fountain {
    sound: 0x10b,
    branch_ticks: 70,
    scale: 0x800,
    scale_step: 0,
    overlay: Some(Vec3::ONE),
    shake: false,
    origin: IVec3::ZERO,
    emitters: Vec::new(),
    pool: Vec::new(),
    gray: 0,
    keys: 0,
};

/// Supplies the Magma state cloned at each start.
static MAGMA_FOUNTAIN: Fountain = Fountain {
    sound: 0x165,
    branch_ticks: 80,
    scale: 0xc00,
    scale_step: 30,
    overlay: Some(Vec3::X),
    shake: true,
    origin: IVec3::ZERO,
    emitters: Vec::new(),
    pool: Vec::new(),
    gray: 0,
    keys: 0,
};

/// Stores a drop of the shared pool.
#[derive(Clone)]
struct Droplet {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Q12 sprite scale.
    scale: i32,
    /// Fade age `p`; zero before the apex.
    fade: i32,
    /// Continuity key of the drop; each branch draws it with key `8 * key + branch`.
    key: u16,
}

/// Builds the one-tick sprite of `drop`.
fn sprite(drop: &Droplet) -> EffectOperation {
    // Request byte (0x80 - 8p) & 0xff; the sprite path doubles a channel below 128.
    let gray = color::modulation((0x80 - 8 * drop.fade) & 0xff);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(drop.position)).unshifted(),
            assets: SpriteChoice::Fixed(DROP),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            scale: SpriteScale::uniform(Q12(drop.scale).to_f32()),
            color: SpriteColor::gray(gray),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the one-tick screen overlay `mask * gray / 255`.
fn overlay(mask: Vec3, gray: u8) -> EffectOperation {
    let value = mask * color::flat(i32::from(gray));
    EffectOperation::Mesh(MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            display_mix: value.extend(1.0),
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

impl Fountain {
    /// Runs the emitter of branch `index` and returns its sprites.
    fn emit(&mut self, context: &mut EffectContext, index: usize) -> Vec<EffectOperation> {
        let Some(Some((age, running))) = self.emitters.get(index).cloned() else {
            return Vec::new();
        };
        if !running {
            return Vec::new();
        }
        let live = self.pool.len();
        let sprites: Vec<EffectOperation> = self
            .pool
            .iter()
            .map(|drop| {
                let key = drop.key.wrapping_mul(8).wrapping_add(index as u16);
                continued(sprite(drop), key)
            })
            .collect();
        if age < 60 {
            let frame = age as i32;
            for _ in 0..(60 - frame) / 5 + 1 {
                let (sin, cos) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
                let radius = context.random.random_range(0..200);
                let (vsin, vcos) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
                let speed = context.random.random_range(0..100);
                let scale = self.scale - self.scale_step * frame
                    + 0x200 * context.random.random_range(0..4);
                let (rise, _) = TRIG.sin_cos(Angle(frame << 10));
                self.pool.push(Droplet {
                    position: self.origin + IVec3::new(cos.mul(radius), 0, sin.mul(radius)),
                    velocity: IVec3::new(
                        vcos.mul(speed),
                        rise.mul(20) - 350 + 2 * frame,
                        vsin.mul(speed),
                    ),
                    scale,
                    fade: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        for drop in &mut self.pool {
            drop.position += drop.velocity;
            let before = drop.velocity.y;
            drop.velocity.y += 20;
            if drop.fade > 0 {
                drop.fade += 1;
            } else if before < 0 && drop.velocity.y >= 0 {
                drop.fade = 1;
            }
        }
        self.pool.retain(|drop| drop.fade < FADE_TICKS);
        let running = !(age + 1 > 60 && live == 0);
        if let Some(slot) = self.emitters.get_mut(index) {
            *slot = Some((age + 1, running));
        }
        sprites
    }
}

impl EffectBehavior for Fountain {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            self.emitters = vec![None; context.recipients];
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
            root.push(EffectOperation::sound(SoundRecipe::at(
                self.sound,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let ages = context.recipient_ages(&SPACING)?;
        let mut reveals = Vec::new();
        for (recipient, age) in &ages {
            if *age == 0 {
                let origin = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten())
                    .context("fountain requires the acting actor's attachment selector 9")?;
                self.origin = native(origin);
                if let Some(slot) = self.emitters.get_mut(*recipient) {
                    *slot = Some((0, true));
                }
            }
            if let Some(mask) = self.overlay.filter(|_| *age < self.branch_ticks) {
                root.push(overlay(mask, self.gray));
                if *age < 16 {
                    self.gray = self.gray.wrapping_add(4);
                }
                if (self.branch_ticks - 15..self.branch_ticks).contains(age) {
                    self.gray = self.gray.wrapping_sub(4);
                }
            }
            // The focus offset of age a reaches the view on tick a + 1.
            if self.shake && *age == 1 {
                root.push(EffectOperation::Camera(CameraRecipe::focus_alternating(
                    self.branch_ticks as u16,
                    -0.32,
                )));
            }
            if *age == 60 {
                reveals.push(*recipient);
            }
        }
        for (recipient, _) in &ages {
            root.extend(self.emit(context, *recipient));
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for recipient in reveals {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        let running = self.emitters.iter().flatten().any(|(_, running)| *running);
        Ok(Flow::until(
            context.recipients_done(&SPACING, self.branch_ticks)? && !running,
        ))
    }
}
