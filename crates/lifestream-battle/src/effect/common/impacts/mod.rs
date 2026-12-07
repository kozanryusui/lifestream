//! Authors common impact definitions as timed sprite births.
//!
//! Each of the 72 table rows becomes an [`Impact`] behavior that starts its
//! sprites at their table ages and returns at the last birth. Scene
//! registration keeps the definitions alongside their sprite assets. Each
//! invocation binds its sampled anchor and reflection during playback.

mod data;

use crate::effect::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        EffectAnchor, EffectOperation, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteRotation, SpriteScale,
    },
    runtime::invocation::Effect,
    schema::{EffectDefinition, EffectEntry},
};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Defines a sprite birth within a common impact definition.
struct ImpactEvent {
    /// Table-owned birth age in battle frames.
    tick: u8,
    /// Table-owned zero-based resource index from C01 through C08.
    sprite: usize,
    /// Table-owned camera-plane offset in Bevy world units, positive Y upward.
    offset: Vec2,
    /// Table-owned dimensionless uniform sprite scale.
    scale: f32,
    /// Table-owned camera-local Z rotation in radians.
    roll: f32,
    /// Table-owned texture palette row in the common atlas.
    palette: u8,
}

/// Retains the common impact definition catalog throughout a battle scene.
///
/// Asset registration installs this catalog on the scene root. Invocation owners
/// borrow definitions until their sampled timeline returns or the scene retires.
#[derive(Component)]
pub(crate) struct ImpactCatalog {
    /// Scene-owned immutable definitions indexed by common visual selector `0x00..=0x47`.
    pub entries: Vec<Effect>,
}

/// Starts a table row's sprites at their birth ages and returns at the last birth.
#[derive(Clone)]
struct Impact {
    /// Table-owned births in table order.
    events: &'static [ImpactEvent],
}

impl EffectBehavior for Impact {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        for event in self
            .events
            .iter()
            .filter(|event| u32::from(event.tick) == age)
        {
            effect.start(EffectOperation::Sprite(SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(event.sprite)),
                palettes: SpriteChoice::Fixed(event.palette),
                anchor: EffectAnchor::INVOCATION,
                offset: event.offset,
                scale: SpriteScale::Fixed {
                    scale: Vec2::splat(event.scale),
                },
                rotation: SpriteRotation {
                    phase: SpriteAngle::Fixed { angle: event.roll },
                    speed: 0.0,
                },
                ..SpriteRecipe::DEFAULT
            }))?;
        }
        let last = self
            .events
            .iter()
            .map(|event| event.tick)
            .max()
            .unwrap_or(0);
        Ok(if age >= u32::from(last) {
            Flow::Return
        } else {
            Flow::Running
        })
    }
}

/// Prepares a definition for each table row, indexed by common visual selector.
///
/// Every birth must select a prepared bank with frames and an atlas palette row
/// in 19..=26.
pub(super) fn prepare(banks: &[Vec<Mesh>]) -> Result<Vec<EffectDefinition>> {
    for event in data::TIMETABLES.iter().copied().flatten() {
        ensure!(
            banks
                .get(event.sprite)
                .is_some_and(|frames| !frames.is_empty()),
            "common effect sprite bank {} is absent or empty",
            event.sprite
        );
        ensure!(
            (19..=26).contains(&event.palette),
            "common effect palette exceeds the prepared atlas rows"
        );
    }
    data::TIMETABLES
        .iter()
        .enumerate()
        .map(|(index, events)| {
            EffectDefinition::new(
                format!("common/{index:02x}"),
                vec![EffectEntry {
                    name: "start",
                    behavior: Arc::new(Impact { events }),
                }],
            )
        })
        .collect()
}
