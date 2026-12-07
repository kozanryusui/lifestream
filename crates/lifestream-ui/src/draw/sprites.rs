//! Sprites drawing methods live here.

use super::*;
use crate::{UiPointHighRes, UiSizeLowRes};

impl LifestreamUi<'_, '_> {
    /// Draws an atlas sprite cropped to a target-local native menu rectangle.
    /// Sprite dimensions use logical pixels; clipping converts native pixels by dividing by two.
    pub fn clipped_atlas_sprite<Target: UiDrawTarget>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        sprite: &UiPaletteSprite,
        point: UiPointHighRes,
        clip: UiRectHighRes,
        z: f32,
    ) {
        let point = point.logical_point();
        let left = (f32::from(clip.x) / 2.0 - point.x).max(0.0);
        let top = (f32::from(clip.y) / 2.0 - point.y).max(0.0);
        let right = (f32::from(clip.x) / 2.0 + f32::from(clip.width) / 2.0 - point.x)
            .min(sprite.sprite.width);
        let bottom = (f32::from(clip.y) / 2.0 + f32::from(clip.height) / 2.0 - point.y)
            .min(sprite.sprite.height);
        if right <= left || bottom <= top {
            return;
        }
        let mut cropped = sprite.clone();
        let uv = &sprite.sprite.uv;
        cropped.sprite.uv.u_min = uv.u_min + (uv.u_max - uv.u_min) * left / sprite.sprite.width;
        cropped.sprite.uv.u_max = uv.u_min + (uv.u_max - uv.u_min) * right / sprite.sprite.width;
        cropped.sprite.uv.v_min = uv.v_min + (uv.v_max - uv.v_min) * top / sprite.sprite.height;
        cropped.sprite.uv.v_max = uv.v_min + (uv.v_max - uv.v_min) * bottom / sprite.sprite.height;
        cropped.sprite.width = right - left;
        cropped.sprite.height = bottom - top;
        self.atlas_sprite(
            commands,
            target,
            &cropped,
            UiPointLowRes::new(point.x + left, point.y + top),
            z,
        );
    }

    /// Draws a textured rectangle cropped to a target-local native menu rectangle.
    ///
    /// `width` and `height` use logical pixels; clipping converts native pixels by dividing by two.
    #[allow(clippy::too_many_arguments)]
    pub fn clipped_textured_rect<Target: UiDrawTarget>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        texture: &Handle<Image>,
        uv: &UiAtlasUv,
        width: f32,
        height: f32,
        point: UiPointHighRes,
        clip: UiRectHighRes,
        z: f32,
    ) {
        let point = point.logical_point();
        let left = (f32::from(clip.x) / 2.0 - point.x).max(0.0);
        let top = (f32::from(clip.y) / 2.0 - point.y).max(0.0);
        let right = (f32::from(clip.x) / 2.0 + f32::from(clip.width) / 2.0 - point.x).min(width);
        let bottom = (f32::from(clip.y) / 2.0 + f32::from(clip.height) / 2.0 - point.y).min(height);
        if right <= left || bottom <= top {
            return;
        }
        let cropped = UiAtlasUv {
            u_min: uv.u_min + (uv.u_max - uv.u_min) * left / width,
            u_max: uv.u_min + (uv.u_max - uv.u_min) * right / width,
            v_min: uv.v_min + (uv.v_max - uv.v_min) * top / height,
            v_max: uv.v_min + (uv.v_max - uv.v_min) * bottom / height,
        };
        let size = UiSizeLowRes::new(right - left, bottom - top);
        let center = LogicalUiPoint {
            x: point.x + (left + right) / 2.0,
            y: point.y + (top + bottom) / 2.0,
        };
        self.textured_rect_centered(commands, target, texture, cropped, size, center, z);
    }

    /// Spawns a character portrait from a target-local top-left point.
    pub fn portrait<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        character: &CharacterId,
        size: &UiPortraitSize,
        top_left: Point,
        z: f32,
    ) -> Entity
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let portrait = self.gui.portraits.placement(character, size);
        let portrait_size = portrait.size.logical_size();
        let top_left = top_left.logical_point();
        let center = LogicalUiPoint {
            x: top_left.x + portrait_size.width / 2.0,
            y: top_left.y + portrait_size.height / 2.0,
        };
        self.textured_rect_centered(
            commands,
            target,
            &portrait.texture,
            portrait.uv,
            portrait.size,
            center,
            z,
        )
    }

    /// Spawns an indexed-atlas sprite from a target-local top-left point.
    pub fn atlas_sprite<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        sprite: &UiPaletteSprite,
        point: Point,
        z: f32,
    ) -> Entity
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let center = LogicalUiPoint {
            x: point.x + sprite.sprite.width / 2.0,
            y: point.y + sprite.sprite.height / 2.0,
        };
        let entity = commands
            .spawn((
                Mesh2d(self.meshes.add(sprite.sprite.build_quad_mesh())),
                MeshMaterial2d(sprite.material.clone()),
                Transform::from_translation(target.top_left_position(center, z)),
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
        entity
    }
}
