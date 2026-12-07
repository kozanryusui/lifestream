//! Defines the artwork regions and motion of the startup credit cards.
//!
//! Coordinates use the 320 by 240 logical frame with Y down. The sequence
//! owns movement; this module supplies initial positions and target thresholds.

use bevy::prelude::*;
use std::ops::Range;

/// Initial and target positions in logical frame pixels.
pub(super) struct MotionLayout {
    /// Foreground top-left position from the opening card layout, Y down.
    pub foreground: Vec2,
    /// Shadow top-left position from the opening card layout, Y down.
    pub shadow: Vec2,
    /// Foreground destination from the opening card layout, Y down.
    pub foreground_target: Vec2,
    /// Shadow destination from the opening card layout, Y down.
    pub shadow_target: Vec2,
}

/// Initial positions and targets of the 60 credit sprites, in logical pixels.
pub(super) const LAYOUTS: [MotionLayout; 60] = [
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(258.0, 0.0),
        shadow_target: Vec2::new(260.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(187.0, -144.0),
        shadow: Vec2::new(187.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 8.0),
        shadow: Vec2::new(656.0, 8.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(336.0, 200.0),
        shadow: Vec2::new(-304.0, 200.0),
        foreground_target: Vec2::new(245.0, 0.0),
        shadow_target: Vec2::new(246.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(220.0, 480.0),
        shadow: Vec2::new(220.0, -160.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(254.0, 0.0),
        shadow_target: Vec2::new(255.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(215.0, -144.0),
        shadow: Vec2::new(215.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 8.0),
        shadow: Vec2::new(656.0, 8.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(336.0, 200.0),
        shadow: Vec2::new(-304.0, 200.0),
        foreground_target: Vec2::new(196.0, 0.0),
        shadow_target: Vec2::new(197.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(240.0, 480.0),
        shadow: Vec2::new(240.0, -160.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(244.0, 0.0),
        shadow_target: Vec2::new(245.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(197.0, -144.0),
        shadow: Vec2::new(197.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 8.0),
        shadow: Vec2::new(656.0, 8.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(336.0, 200.0),
        shadow: Vec2::new(-304.0, 200.0),
        foreground_target: Vec2::new(224.0, 0.0),
        shadow_target: Vec2::new(225.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(190.0, 480.0),
        shadow: Vec2::new(190.0, -160.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(214.0, 0.0),
        shadow_target: Vec2::new(215.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(247.0, -144.0),
        shadow: Vec2::new(247.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 8.0),
        shadow: Vec2::new(656.0, 8.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(336.0, 200.0),
        shadow: Vec2::new(-304.0, 200.0),
        foreground_target: Vec2::new(224.0, 0.0),
        shadow_target: Vec2::new(225.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(220.0, 480.0),
        shadow: Vec2::new(220.0, -160.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(224.0, 0.0),
        shadow_target: Vec2::new(225.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(200.0, -144.0),
        shadow: Vec2::new(200.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 8.0),
        shadow: Vec2::new(656.0, 8.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 56.0),
        shadow: Vec2::new(656.0, 56.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 72.0),
        shadow_target: Vec2::new(0.0, 73.0),
    },
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(204.0, 0.0),
        shadow_target: Vec2::new(205.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(247.0, -144.0),
        shadow: Vec2::new(247.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 8.0),
        shadow: Vec2::new(656.0, 8.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(336.0, 200.0),
        shadow: Vec2::new(-304.0, 200.0),
        foreground_target: Vec2::new(244.0, 0.0),
        shadow_target: Vec2::new(245.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(200.0, 480.0),
        shadow: Vec2::new(200.0, -160.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(224.0, 0.0),
        shadow_target: Vec2::new(225.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(240.0, -144.0),
        shadow: Vec2::new(240.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 8.0),
        shadow: Vec2::new(656.0, 8.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(16.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, -144.0),
        shadow: Vec2::new(16.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(336.0, 200.0),
        shadow: Vec2::new(-304.0, 200.0),
        foreground_target: Vec2::new(244.0, 0.0),
        shadow_target: Vec2::new(245.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(244.0, 480.0),
        shadow: Vec2::new(244.0, -160.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
    MotionLayout {
        foreground: Vec2::new(368.0, 8.0),
        shadow: Vec2::new(-272.0, 8.0),
        foreground_target: Vec2::new(204.0, 0.0),
        shadow_target: Vec2::new(205.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(207.0, -144.0),
        shadow: Vec2::new(207.0, 336.0),
        foreground_target: Vec2::new(0.0, 40.0),
        shadow_target: Vec2::new(0.0, 41.0),
    },
    MotionLayout {
        foreground: Vec2::new(-304.0, 200.0),
        shadow: Vec2::new(656.0, 200.0),
        foreground_target: Vec2::new(16.0, 0.0),
        shadow_target: Vec2::new(17.0, 0.0),
    },
    MotionLayout {
        foreground: Vec2::new(16.0, 480.0),
        shadow: Vec2::new(16.0, -480.0),
        foreground_target: Vec2::new(0.0, 168.0),
        shadow_target: Vec2::new(0.0, 169.0),
    },
];

/// Foreground and shadow steps per 60 Hz tick in logical pixels, Y down.
///
/// Raw high-resolution steps are `+/-4`, so logical steps are `+/-4 * 0.5`.
const STEPS: [(Vec2, Vec2); 8] = [
    (Vec2::new(-2.0, 0.0), Vec2::new(2.0, 0.0)),
    (Vec2::new(0.0, 2.0), Vec2::new(0.0, -2.0)),
    (Vec2::new(2.0, 0.0), Vec2::new(-2.0, 0.0)),
    (Vec2::new(0.0, -2.0), Vec2::new(0.0, 2.0)),
    (Vec2::new(2.0, 0.0), Vec2::new(-2.0, 0.0)),
    (Vec2::new(0.0, 2.0), Vec2::new(0.0, -2.0)),
    (Vec2::new(-2.0, 0.0), Vec2::new(2.0, 0.0)),
    (Vec2::new(0.0, -2.0), Vec2::new(0.0, 2.0)),
];

/// Artwork and motion parameters for a credit sprite.
pub(super) struct SpriteDefinition {
    /// Name texture index owned by the attract asset set.
    pub texture: usize,
    /// Source region in texture pixels, Y down.
    pub source: Rect,
    /// Foreground and shadow movement per 60 Hz tick in logical pixels.
    pub steps: (Vec2, Vec2),
    /// Foreground destination in logical frame pixels, Y down.
    pub foreground_target: Vec2,
    /// Shadow destination in logical frame pixels, Y down.
    pub shadow_target: Vec2,
    /// Foreground movement gate in logical pixels from the initial layout.
    pub foreground_gate: f32,
    /// Partner movement gate in logical pixels from the initial layout.
    pub partner_gate: f32,
}

/// Returns the half-open sprite range of a card, indexed from zero.
pub(super) fn card_range(index: usize) -> Option<Range<usize>> {
    if index >= 0x1d {
        return None;
    }
    // Card 18 includes four sprites; every later card starts two entries later.
    let start = index * 2 + if index > 18 { 2 } else { 0 };
    Some(start..start + if index == 18 { 4 } else { 2 })
}

/// Returns the artwork and movement parameters of every sprite.
pub(super) fn sprite_definitions() -> Vec<SpriteDefinition> {
    LAYOUTS
        .iter()
        .enumerate()
        .map(|(index, layout)| {
            let motion = match index {
                38 => 4,
                39 => 5,
                _ => index % 8,
            };
            let row = match index {
                38 => 102.0,
                39 => 141.0,
                54 => 0.0,
                56 => 128.0,
                57 => 184.0,
                58 => 128.0,
                59 => 64.0,
                _ => (index % 4) as f32 * 64.0,
            };
            let height = match index {
                37..=39 => 39.0,
                56 => 54.0,
                57 | 58 => 72.0,
                _ => 64.0,
            };
            let shadow = layout.shadow + Vec2::splat(0.5);
            let (foreground_target, shadow_target, foreground_gate, partner_gate) =
                if index % 2 == 0 {
                    (
                        Vec2::new(layout.foreground_target.x, layout.foreground.y),
                        Vec2::new(layout.shadow_target.x, shadow.y),
                        (layout.foreground.x - layout.foreground_target.x).abs(),
                        (shadow.x - layout.shadow_target.x).abs(),
                    )
                } else {
                    let sign = if index % 4 == 1 || index == 39 {
                        -1.0
                    } else {
                        1.0
                    };
                    (
                        Vec2::new(layout.foreground.x, layout.foreground_target.y),
                        Vec2::new(shadow.x, layout.shadow_target.y),
                        (layout.foreground.y - layout.foreground_target.y).abs() * sign,
                        (shadow.y - layout.shadow_target.y).abs(),
                    )
                };
            SpriteDefinition {
                texture: index / 4 + usize::from(matches!(index, 54 | 58 | 59)),
                source: Rect::new(0.0, row, 256.0, row + height),
                steps: STEPS.get(motion).cloned().unwrap_or_default(),
                foreground_target,
                shadow_target,
                foreground_gate,
                partner_gate,
            }
        })
        .collect()
}
