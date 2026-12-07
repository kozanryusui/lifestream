//! Defines TIMEDMG, a captured screen region that bulges and ripples around a recipient with sprite rings.
//!
//! [`TIMEDMG`](crate::enemy::timedmg::TIMEDMG) plays enemy effect `0x77` (Time Damage).
//! [`TimeDamage`] plays on the recipient with the lowest actor identity and saves its first
//! attachment point on age 0. The other recipients commit without presentation on age 39.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the recipient point; starts the stage fade toward black, Q12 `0x400` over four ticks. |
//! | 4 | Copies a 121 by 121 pixel region of the screen around the saved point; starts the `TAMA` rings and the `HARI` needles for 45 ticks; plays sound `0x181` at the saved point. |
//! | 5..=38 | Draws the receiver grid over the copied region, at receiver ages `1..=34`. |
//! | 39 | Reveals the recipient's result. |
//! | 49 | The last children retire; the stage fade returns to zero over four ticks. |
//! | 53 | Returns. |
//!
//! # Screen center
//!
//! The saved point projects through the camera that the screen shows on every
//! rendered frame, so camera motion moves every part while actor motion does
//! not. The projected center clamps to X `60..=259` and Y `60..=105` logical
//! pixels: the battle viewport spans `320 x 166` pixels and keeps 60 pixels
//! of margin. The copied region and the receiver use the clamped center `p`.
//! The sprites use `c + (p - c) / 2` with the projection center `c = (160, 120)`:
//! their view translation is `k * (trunc(p / 2) - c / 2)` at `k` projection
//! distances, which projects to `(p - c) / 2` pixels from `c`.
//!
//! # Receiver
//!
//! The receiver is a 17-ring by 16-segment grid of radius 60 pixels whose
//! points [`frames::receiver`] computes for each receiver age. Its height `H`
//! rises to 1500 native units on ages `0..=9`, holds through 14 and falls to
//! zero on ages `15..=19`; this pulls the center away from the viewer. From
//! age 15 a radial sine wave with phase `-512 * age` ripples the points; its
//! Q12 amplitude rises to `0x200` on ages `15..=19`, holds through 34 and
//! falls on ages `35..=44`. The capture is released on age 39, so receiver
//! ages `35..=44` draw nothing. The image modulates at full gray.
//!
//! # Sprites
//!
//! `TAMA` and `HARI` use `timedmg.tex` with additive blending (descriptor flags
//! `0x6a39`). `HARI` uses packed palette `0x7808`, row 480 minus the palette
//! origin 480; `TAMA` uses `0x7848`, row 1. Both raise raw RGB `C` from 0 to
//! 128 on ages `0..=9`, hold through 34 and fade to zero on ages `35..=44`; a
//! value below 128 doubles. The `TAMA` ring radius follows `1000 * age / 10`,
//! 1000, then `1000 + 4000 * (age - 35) / 10` native units.
//! [`frames::tama`] and [`frames::hari`] hold the geometry.
//!
//! # Differences
//!
//! - The original copies the front or the back buffer by a renderer latch and
//!   draws the receiver and the sprites with blend and depth state inherited
//!   from earlier draws. Lifestream copies the composed stage image of age 4 and
//!   draws the receiver without depth over the scene, and the sprites after it.
//!   Category: the notes and the code do not determine the original's state.
//! - The original halves the sprite center's X offset again when the action
//!   camera lane is 2. The lane rotates with the visual tick counter, so
//!   Lifestream uses the ordinary center. Category: randomness details.
//! - The original's receiver draws nothing on age 4, because its capture fills
//!   on the next frame; Lifestream starts the receiver on age 5. The
//!   undeformed grid on receiver age 0 shows the screen unchanged.
//! - The fade-back starts on the frame on which the last children retire; the
//!   original's completion guard can see them one frame later by callback slot
//!   order. Category: limited capacity and slot order.
//! - The original snaps the projected center to whole pixels and assumes the
//!   default projection distance `0x200`. The Lifestream center does not snap;
//!   TIMEDMG starts no focal track, so the distance stays `0x200`.

mod frames;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_battle::authoring::{
    asset::{EffectAsset, FramesSource, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, CaptureRecipe, CaptureSlot, CaptureSubject,
        CaptureView, EffectAnchor, EffectOperation, HistoryOrigin, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, MeshTexture, PointSelection, ScreenOrigin, ScreenPoint,
        SoundRecipe, TextureAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use std::{borrow::Cow, ops::Range};

const CAPTURE_SOUND: u16 = 0x181;

/// Declares TIMEDMG's receiver, sprite meshes, sprite textures and dispatch entry.
pub(crate) static TIMEDMG: EffectScript = EffectScript {
    name: "timedmg",
    assets: &[
        EffectAsset::Frames(FramesSource {
            asset: RECEIVER,
            build: frames::receiver,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Disabled,
        }),
        EffectAsset::Frames(FramesSource {
            asset: TAMA,
            build: frames::tama,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Overlay,
        }),
        EffectAsset::Frames(FramesSource {
            asset: HARI,
            build: frames::hari,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Overlay,
        }),
        EffectAsset::Texture(TextureSource {
            asset: HARI_IMAGE,
            texture: "ff7/data/battle/timedmg.tex",
            palette: 0,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TAMA_IMAGE,
            texture: "ff7/data/battle/timedmg.tex",
            palette: 1,
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the receiver grid.
const RECEIVER: MeshAssetId = MeshAssetId(0);
/// Selects the `TAMA` rings.
const TAMA: MeshAssetId = MeshAssetId(1);
/// Selects the `HARI` needles.
const HARI: MeshAssetId = MeshAssetId(2);
/// Selects `timedmg.tex` at the `HARI` palette row.
const HARI_IMAGE: TextureAssetId = TextureAssetId(0);
/// Selects `timedmg.tex` at the `TAMA` palette row.
const TAMA_IMAGE: TextureAssetId = TextureAssetId(1);
/// Identifies the branch slot that saves the recipient point on age 0.
const TARGET: usize = 0;
/// Defines the age that copies the screen and starts the sprites.
const CAPTURE_AGE: u32 = 4;
/// Defines the age that reveals the result; the capture is released on it.
const REVEAL_AGE: u32 = 39;
/// Defines the age on which the sprites retire and the fade returns: `4 + 45`.
const LIGHTEN_AGE: u32 = CAPTURE_AGE + frames::AGES as u32;
/// Defines the ticks of each stage fade ramp.
const FADE_TICKS: u32 = 4;

/// Plays the capture, receiver and sprites on the selected recipient.
#[derive(Clone)]
struct TimeDamage {
    /// Selected recipient index, set on age 0.
    target: Option<usize>,
}

/// Supplies the empty state cloned at each start.
static TEMPLATE: TimeDamage = TimeDamage { target: None };

/// Returns the clamped projected point of the saved recipient point.
fn center() -> ScreenPoint {
    ScreenPoint {
        anchor: EffectAnchor::saved(TARGET),
        // Viewport 320 x 166 with right and bottom edges 319 and 165, minus the radius 60.
        bounds: Rect::new(60.0, 60.0, 259.0, 105.0),
    }
}

/// Returns a screen mesh whose shape weight follows `shapes`, one sample per tick.
fn screen_mesh(
    mesh: MeshAssetId,
    texture: MeshTexture,
    follow: f32,
    shapes: Range<i32>,
) -> EffectOperation {
    let samples = shapes
        .map(|shape| MeshSample {
            shape: shape as f32,
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        texture,
        motion: Some(MeshMotion::Screen(ScreenOrigin::Projected {
            point: center(),
            follow,
        })),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for TimeDamage {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations: Vec<(Option<usize>, EffectOperation)> = Vec::new();
        if age == 0 {
            operations.push((
                None,
                EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(
                            StageRamp::q16(
                                0x400,
                                FADE_TICKS,
                                LIGHTEN_AGE,
                                FADE_TICKS,
                                RampTop::Peak,
                            )
                            .weights(LIGHTEN_AGE + FADE_TICKS + 1),
                        ),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Modulate,
                },
            ));
            self.target = context
                .recipient_points
                .iter()
                .enumerate()
                .filter_map(|(index, point)| point.as_ref().map(|point| (index, point)))
                .min_by_key(|(_, point)| point.identity)
                .map(|(index, _)| index);
            if let Some(index) = self.target {
                operations.push((
                    Some(index),
                    EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(TARGET),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    },
                ));
            }
        }
        let Some(recipient) = self.target else {
            // Without a recipient point nothing draws; the results commit without presentation.
            for index in 0..context.recipients {
                context
                    .branch(Some(index), 0)
                    .start(EffectOperation::ReleaseRecipient)?;
            }
            for (branch, operation) in operations {
                context.branch(branch, 0).start(operation)?;
            }
            return Ok(Flow::Return);
        };
        if age == CAPTURE_AGE {
            operations.push((
                Some(recipient),
                EffectOperation::sound(SoundRecipe::at(CAPTURE_SOUND, EffectAnchor::saved(TARGET))),
            ));
            operations.push((
                Some(recipient),
                EffectOperation::CaptureImage(CaptureRecipe {
                    view: CaptureView::Scene,
                    slot: CaptureSlot(0),
                    subject: CaptureSubject::History {
                        origin: HistoryOrigin::Point(center()),
                    },
                    size: UVec2::splat(frames::IMAGE),
                    // The cap outlasts the return; visual drainage frees the image earlier.
                    key: false,
                    ticks: 64,
                }),
            ));
            operations.push((
                Some(recipient),
                screen_mesh(TAMA, MeshTexture::Image(TAMA_IMAGE), 0.5, 0..frames::AGES),
            ));
            operations.push((
                Some(recipient),
                screen_mesh(HARI, MeshTexture::Image(HARI_IMAGE), 0.5, 0..frames::AGES),
            ));
        }
        if age == CAPTURE_AGE + 1 {
            // Receiver ages 1..=34 draw until the capture is released on age 39.
            let last = (REVEAL_AGE - CAPTURE_AGE) as i32;
            operations.push((
                Some(recipient),
                screen_mesh(RECEIVER, MeshTexture::Capture(CaptureSlot(0)), 1.0, 1..last),
            ));
        }
        if age == REVEAL_AGE {
            operations.push((Some(recipient), EffectOperation::RevealRecipient));
            for index in (0..context.recipients).filter(|index| *index != recipient) {
                operations.push((Some(index), EffectOperation::ReleaseRecipient));
            }
        }
        for (branch, operation) in operations {
            context.branch(branch, 0).start(operation)?;
        }
        Ok(Flow::until(age >= LIGHTEN_AGE + FADE_TICKS))
    }
}
