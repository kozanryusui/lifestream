//! Defines Roulette's pointer that cycles over the living actors and its `5DETHDAT` ending.
//!
//! [`Roulette`] snapshots the living targets in ascending identity order when
//! it starts, selects a random start and moves a `YUBI` pointer from actor to
//! actor. Each move plays sound `0x1e3` at the newly selected actor. After 48
//! moves the pointer stops on the first move that reaches the result recipient.
//! Nine frames later the `5DETHDAT` ending of Death Sentence plays at the
//! position and facing that the recipient had when the effect started.
//!
//! # Pointer
//!
//! The pointer is a 24 by 16 logical viewport pixel quad. Its top edge is at
//! the projected first attachment of the selected actor. For a party member it
//! sits to the left of the point and mirrors the image; for an enemy it sits to
//! the right. Each frame draws texels `(0, 0)..(48, 32)` of `yubi.tex` (the
//! hand) at full opacity, then texels `(0, 33)..(48, 64)` (its shadow) at
//! opacity `0x80 / 255` over it.
//!
//! # Timeline
//!
//! Let `A` be the age of the move that reaches the recipient after the 48th move.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the recipient's attachment 10 and facing; selects start index `random % count`. |
//! | 0..=39 | Moves the pointer on each age. |
//! | 41, 43, 46, 49, 53, 57, 63, 69 | Moves the pointer: the delays between moves are 2, 2, 3, 3, 4, 4, 6, 6 frames. |
//! | 69 + 6n | Moves the pointer until a move reaches the recipient on age `A`. |
//! | `A + 9` | Starts the ending. |
//! | `A + 10` | Shows the `5DETHDAT` model. |
//! | `A + 26` | Plays sound `0x1a4` at the model. |
//! | `A + 41` | The model termination starts; it fades out until `A + 56`. |
//! | `A + 44` | Draws the pointer for the last time. |
//! | `A + 45` | Reveals the result. |
//! | `A + 59` | Returns. |
//!
//! # Differences
//!
//! - The hand pass draws with texel alpha. The game leaves its blend state to
//!   the preceding draw, so its exact blending depends on the renderer
//!   (renderer state).
//! - The start index uses the effect's visual random stream (randomness).

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, ModelSource, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MarkerRecipe,
        ModelAssetId, ModelRecipe, ModelSlot, PointSelection, SoundRecipe, TextureAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares the `5DETHDAT` package, the pointer texture and the dispatch entry.
pub(crate) static ROULETTE: EffectScript = EffectScript {
    name: "roulette",
    assets: &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/5dethdat",
        }),
        // The texture holds the single palette that packed palette 0x7848 selects.
        EffectAsset::Texture(TextureSource {
            asset: POINTER,
            texture: "ff7/data/battle/yubi.tex",
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&Roulette {
        selected: 0,
        moves: 0,
        delay: 1,
        latch: 0,
        ending: None,
    }),
};

/// Moves the pointer over the living targets, then plays the ending at the first recipient.
///
/// Action bindings must supply a result recipient that is also a living target.
#[derive(Clone)]
struct Roulette {
    /// Index of the selected actor among the living targets.
    selected: usize,
    /// Number of pointer moves so far.
    moves: usize,
    /// Battle frames until the next move.
    delay: u32,
    /// Stop counter: zero while the pointer moves, then one more on each age.
    latch: u32,
    /// Age that started the ending.
    ending: Option<u32>,
}

/// Defines the pointer texture.
const POINTER: TextureAssetId = TextureAssetId(0);

/// Lists the delays in battle frames after each move, indexed by the move count.
///
/// Moves 0..=39 wait one frame; later moves wait 2, 2, 3, 3, 4, 4, 6 and 6 frames.
const DELAYS: [u32; 48] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 6, 6,
];

/// Defines the delay after the 48th and later moves; these moves can stop the pointer.
const LATE_DELAY: u32 = 6;

/// Defines the stop counter value that starts the ending: nine ages after the stop.
const ENDING_LATCH: u32 = 10;

/// Defines the last stop counter value that draws the pointer: 44 ages after the stop.
const LAST_LATCH: u32 = 45;

/// Defines the frame slot at the recipient's attachment 10.
const FRAME: usize = 0;

/// Defines the model lifetime in battle frames: termination on ending age 32 plus
/// the 15-frame cleanup fade gives `32 - 1 + 16 = 47`.
const MODEL_TICKS: u16 = 47;

/// Defines the ending age that reveals the result.
const REVEAL_AGE: u32 = 36;

/// Defines the ending age on which the root returns, after the last processed age 49.
const RETURN_AGE: u32 = 50;

/// Builds a one-frame pointer pass at the selected actor.
fn pointer(
    selected: usize,
    party: bool,
    texels: Rect,
    alpha: f32,
    depth: ModelDepth,
) -> EffectOperation {
    EffectOperation::ScreenMarker(MarkerRecipe {
        anchor: EffectAnchor::living(selected, PointSelection::Attachment(0)),
        texture: POINTER,
        texels,
        // The quad spans 24 pixels to the left of the point for the party and to the right for enemies.
        offset: Vec2::new(if party { -24.0 } else { 0.0 }, 0.0),
        size: Vec2::new(24.0, 16.0),
        mirror: party,
        blend: EffectBlend::Opaque,
        alpha,
        depth,
        ticks: 1,
    })
}

impl EffectBehavior for Roulette {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let count = context.living.len();
        ensure!(count > 0, "roulette requires a living target");
        let chosen = context
            .living
            .iter()
            .position(|actor| actor.recipient == Some(0))
            .context("roulette recipient is not a living target")?;
        let mut operations = Vec::new();
        if age == 0 {
            self.selected = context.random.random_range(0..count);
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(FRAME),
                origin: EffectAnchor::recipient(PointSelection::Attachment(10)),
                axes: Vec3::ONE,
                heading: FrameHeading::Facing,
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
        }
        if self.latch <= LAST_LATCH {
            if self.latch == 0 {
                self.delay = self.delay.saturating_sub(1);
                if self.delay == 0 {
                    self.selected = (self.selected + 1) % count;
                    self.moves += 1;
                    self.delay = match DELAYS.get(self.moves) {
                        Some(delay) => *delay,
                        None => {
                            if self.selected == chosen {
                                self.latch = 1;
                            }
                            LATE_DELAY
                        }
                    };
                    operations.push(EffectOperation::sound(SoundRecipe::at(
                        0x1e3,
                        EffectAnchor::living(self.selected, PointSelection::Attachment(0)),
                    )));
                }
            }
            let party = context
                .living
                .get(self.selected)
                .is_some_and(|actor| actor.party);
            operations.push(pointer(
                self.selected,
                party,
                Rect::new(0.0, 0.0, 48.0, 32.0),
                1.0,
                ModelDepth::Disabled,
            ));
            operations.push(pointer(
                self.selected,
                party,
                Rect::new(0.0, 33.0, 48.0, 64.0),
                128.0 / 255.0,
                ModelDepth::Overlay,
            ));
            if self.latch != 0 {
                if self.latch == ENDING_LATCH {
                    self.ending = Some(age);
                }
                self.latch += 1;
            }
        }
        let ending = self.ending.map(|start| age - start);
        match ending {
            Some(1) => operations.push(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks: MODEL_TICKS,
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
                vanish: 14,
                ..ModelRecipe::DEFAULT
            })),
            Some(17) => operations.push(EffectOperation::sound(SoundRecipe::at(
                0x1a4,
                EffectAnchor::frame(FRAME, Vec3::ZERO),
            ))),
            _ => {}
        }
        let mut branch = context.branch(Some(0), 0);
        branch.start_all(operations)?;
        if ending == Some(REVEAL_AGE) {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(
            ending.is_some_and(|ending| ending >= RETURN_AGE),
        ))
    }
}
