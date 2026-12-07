//! Draws the small arrow that marks more content in a direction.
//!
//! The arrow is the field helper arrow in the white hand palette at 70 % size,
//! as on the main screen beside the `NEW GAME` variants.

use lifestream_ui::draw::UiDrawTarget;
use lifestream_ui::{atlas::UiPaletteSprite, LifestreamUi, UiPointLowRes};

use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

/// Scale of the arrow relative to the field helper sprite.
const ARROW_SCALE: f32 = 0.7;

/// Lists the directions that an arrow points to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrowDirection {
    /// Points up.
    Up,
    /// Points down, as the source sprite.
    Down,
    /// Points left.
    Left,
    /// Points right.
    Right,
}

/// Spawns an arrow centered on a point in low-resolution logical pixels and returns its entity.
pub(crate) fn spawn_arrow<Target: UiDrawTarget>(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    target: &Target,
    center: Vec2,
    direction: ArrowDirection,
    z: f32,
) -> Entity {
    let sprite = UiPaletteSprite {
        sprite: ui.gui.field_helpers.arrow_frames[0].clone(),
        material: ui.gui.field_helpers.hand_material.clone(),
    };
    let top_left = UiPointLowRes::new(
        center.x - sprite.sprite.width / 2.0,
        center.y - sprite.sprite.height / 2.0,
    );
    let arrow = ui.atlas_sprite(commands, target, &sprite, top_left, z);
    // The source arrow points down; a quarter turn counterclockwise points it
    // right. The scale applies around the sprite center, which stays in place.
    let angle = match direction {
        ArrowDirection::Down => 0.0,
        ArrowDirection::Right => FRAC_PI_2,
        ArrowDirection::Up => PI,
        ArrowDirection::Left => -FRAC_PI_2,
    };
    commands
        .entity(arrow)
        .entry::<Transform>()
        .and_modify(move |mut transform| {
            transform.rotate_z(angle);
            transform.scale = Vec3::new(ARROW_SCALE, ARROW_SCALE, 1.0);
        });
    arrow
}
