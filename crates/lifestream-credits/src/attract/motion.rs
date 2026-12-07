//! Advances paired foreground and shadow sprites for an opening credit card.
//!
//! The card owns its positions and colours. The attract clock steps them at
//! 60 Hz; presentation samples their previous and current values each frame.

use super::data::{card_range, SpriteDefinition, LAYOUTS};
use lifestream_app::interpolation::Interpolated;

use bevy::prelude::*;
use std::ops::Range;

/// Motion and fade stage of a card.
enum Stage {
    /// Sprite completion remains true for four animation ticks.
    Moving(
        /// Consecutive completed animation ticks.
        u8,
    ),
    /// The completed card holds for 60 animation ticks, or one second.
    Hold(
        /// Animation ticks since the hold started.
        u8,
    ),
    /// Colour progression advances by four raw channel units per tick.
    Fade(
        /// Raw colour progression in `0..=0x100` channel units.
        u16,
    ),
    /// The completed card stays terminal until the sequence replaces it.
    Done,
}

/// Positions and completion bits of a foreground-shadow pair.
pub(super) struct CardSprite {
    /// Foreground top-left position in logical pixels, Y down.
    pub foreground: Interpolated<Vec2>,
    /// Shadow top-left position in logical pixels, Y down.
    pub shadow: Interpolated<Vec2>,
    /// Completion bits: shadow reached its target is bit 0, foreground is bit 1.
    completed: u8,
}

/// Active card with its paired sprite motion and colour progression.
pub(super) struct Card {
    /// Card number, counted from zero, owned by the sequence.
    pub index: usize,
    /// Half-open range in the attract sprite definitions.
    pub range: Range<usize>,
    /// Sprite positions in the same order as the range.
    pub sprites: Vec<CardSprite>,
    /// Foreground display intensity in normalized channel units.
    pub intensity: Interpolated<f32>,
    /// Shadow opacity in normalized channel units.
    pub shadow_alpha: Interpolated<f32>,
    /// Motion, hold or fade stage owned by the card.
    stage: Stage,
}

impl Card {
    /// Creates a card from its validated sprite range.
    pub fn new(index: usize) -> Option<Self> {
        let range = card_range(index)?;
        let layouts = LAYOUTS.get(range.clone())?;
        Some(Self {
            index,
            range,
            sprites: layouts
                .iter()
                .map(|layout| CardSprite {
                    foreground: Interpolated::new(layout.foreground),
                    // A raw high-resolution pixel shifts the initial shadow by 0.5 logical pixels.
                    shadow: Interpolated::new(layout.shadow + Vec2::splat(0.5)),
                    completed: 0,
                })
                .collect(),
            intensity: Interpolated::new(1.0),
            // The initial raw shadow colour 0xa0000000 supplies alpha 0xa0.
            shadow_alpha: Interpolated::new(f32::from(0xa0_u8) / 255.0),
            stage: Stage::Moving(0),
        })
    }

    /// Advances a 60 Hz tick and reports completion after the 65-step fade.
    pub fn step(&mut self, definitions: &[SpriteDefinition]) -> bool {
        self.intensity.advance();
        self.shadow_alpha.advance();
        let mut partner = None;
        let mut complete = false;
        for (offset, sprite) in self.sprites.iter_mut().enumerate() {
            sprite.foreground.advance();
            sprite.shadow.advance();
            let Some(index) = self.range.start.checked_add(offset) else {
                return true;
            };
            let Some(definition) = definitions.get(index) else {
                return true;
            };
            complete = sprite.step(index, definition, partner.as_ref());
            partner = Some((
                sprite.shadow.current,
                definition.shadow_target,
                sprite.completed,
            ));
        }
        let progress = match &mut self.stage {
            Stage::Moving(settled) => {
                *settled = if complete {
                    settled.saturating_add(1)
                } else {
                    0
                };
                let progress = settled.checked_sub(1).map(|ticks| u16::from(ticks) * 4);
                if *settled > 3 {
                    self.stage = Stage::Hold(0);
                }
                progress
            }
            Stage::Hold(ticks) => {
                *ticks += 1;
                if *ticks >= 60 {
                    // Four colour steps precede the hold; the next raw value is 0x10.
                    self.stage = Stage::Fade(20);
                    Some(16)
                } else {
                    None
                }
            }
            Stage::Fade(progress) => {
                let value = *progress;
                *progress += 4;
                Some(value)
            }
            Stage::Done => return true,
        };
        if let Some(progress) = progress {
            // Raw colour arithmetic wraps at 256; the card changes after 0x100.
            self.intensity.current = f32::from(255u8.wrapping_sub(progress as u8)) / 255.0;
            if progress > 0x5b {
                self.shadow_alpha.current = f32::from(0u8.wrapping_sub(progress as u8)) / 255.0;
            }
            if progress >= 0x100 {
                self.stage = Stage::Done;
                return true;
            }
        }
        false
    }
}

impl CardSprite {
    /// Steps foreground and shadow motion using the preceding sprite as the partner gate.
    fn step(
        &mut self,
        index: usize,
        definition: &SpriteDefinition,
        partner: Option<&(Vec2, Vec2, u8)>,
    ) -> bool {
        let shadow = &mut self.shadow.current;
        let foreground = &mut self.foreground.current;
        let (foreground_step, shadow_step) = &definition.steps;
        self.completed = u8::from(step_axis(
            &mut shadow.x,
            shadow_step.x,
            definition.shadow_target.x,
        ));
        let distance = if shadow_step.x < 0.0 {
            shadow.x - definition.shadow_target.x
        } else {
            definition.shadow_target.x - shadow.x
        };
        if distance <= definition.foreground_gate
            && step_axis(
                &mut foreground.x,
                foreground_step.x,
                definition.foreground_target.x,
            )
        {
            self.completed |= 2;
        }
        if index.is_multiple_of(2) {
            return false;
        }
        self.completed = 0;
        let Some((partner_shadow, partner_target, partner_completed)) = partner else {
            return false;
        };
        let partner_distance = if index != 39 && index % 8 >= 6 {
            partner_target.x - partner_shadow.x
        } else {
            partner_shadow.x - partner_target.x
        };
        if partner_distance > definition.partner_gate {
            return false;
        }
        self.completed = u8::from(step_axis(
            &mut shadow.y,
            shadow_step.y,
            definition.shadow_target.y,
        ));
        let distance = if shadow_step.y < 0.0 {
            definition.shadow_target.y - shadow.y
        } else {
            shadow.y - definition.shadow_target.y
        };
        let gate_open = if shadow_step.y < 0.0 {
            distance >= definition.foreground_gate
        } else {
            distance <= definition.foreground_gate
        };
        if gate_open
            && step_axis(
                &mut foreground.y,
                foreground_step.y,
                definition.foreground_target.y,
            )
        {
            self.completed |= 2;
        }
        partner_completed & 1 != 0 && self.completed == 3
    }
}

/// Steps an axis and clamps after it crosses its destination.
fn step_axis(value: &mut f32, step: f32, target: f32) -> bool {
    *value += step;
    let reached = if step < 0.0 {
        *value < target
    } else {
        *value > target
    };
    if reached {
        *value = target;
    }
    reached
}
