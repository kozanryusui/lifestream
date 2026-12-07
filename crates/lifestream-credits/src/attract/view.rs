//! Presents startup artwork and interpolated credit motion inside the logical frame.
//!
//! The scene creates its quads on entry and updates their positions, colours
//! and visibility each frame. A clipped frame camera draws them above movies;
//! the application backdrop keeps the space outside the frame black.

use super::{
    assets::AttractAssets,
    sequence::{AttractRun, Drawn, RATE},
};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    atlas::UiAtlasUv,
    camera::{frame_camera, FrameFit, UI_HEIGHT},
    color::UiColorMaterial,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_app::scene::{Scene, SceneCamera};

/// Identifies every camera and quad removed when the attract scene exits.
///
/// [`spawn`] inserts it; [`super::sequence::exit`] removes its entities.
#[derive(Component)]
pub(super) struct AttractEntity;

/// Selects the sequence state that controls a quad.
enum Content {
    /// Opening background tile.
    Background,
    /// Foreground or shadow of a credit sprite.
    Card {
        /// Index into the opening sprite definitions.
        index: usize,
        /// Whether the quad draws the shadow instead of the foreground.
        shadow: bool,
    },
    /// Title logo over the explosion or final display.
    Logo,
    /// Copyright artwork in the final display.
    Copyright,
    /// Black overlay that reveals the copyright region.
    CopyrightFade,
    /// Black overlay that reveals or closes the full view.
    Fade,
}

/// State selector and dimensions of a scene-owned quad.
///
/// [`spawn`] supplies these values; [`present`] reads them until scene exit.
#[derive(Component)]
pub(super) struct Plane {
    /// Content that selects visibility, colour and position.
    content: Content,
    /// Quad dimensions in logical frame pixels.
    size: Vec2,
}

/// Creates the clipped camera and artwork quads on entry.
pub(super) fn spawn(
    commands: &mut Commands,
    assets: &AttractAssets,
    images: &Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<UiColorMaterial>,
) {
    commands
        .spawn((
            AttractEntity,
            frame_camera(UiPlane::Credits),
            SceneCamera {
                scene: Scene::Attract,
                ready: true,
            },
        ))
        .insert(FrameFit::Clip);
    let mut builder = Builder {
        commands,
        images,
        meshes,
        materials,
    };
    for (index, texture) in assets.backgrounds.iter().enumerate() {
        let column = index % 3;
        let row = index / 3;
        let size = Vec2::new(
            if column == 2 { 128.0 } else { 256.0 },
            if row == 0 { 256.0 } else { 224.0 },
        );
        let min = Vec2::new(column as f32 * 256.0, row as f32 * 256.0);
        builder.quad(
            Content::Background,
            Some(texture.clone()),
            Rect::from_corners(Vec2::ZERO, size),
            Rect::from_corners(min, min + size),
            -2.0,
            false,
        );
    }
    for (index, definition) in assets.sprites.iter().enumerate() {
        let Some(texture) = assets.names.get(definition.texture) else {
            continue;
        };
        for shadow in [true, false] {
            builder.quad(
                Content::Card { index, shadow },
                Some(texture.clone()),
                definition.source,
                // Name texels map to high-resolution screen pixels before frame scaling.
                Rect::from_corners(Vec2::ZERO, definition.source.size()),
                if shadow { -1.0 } else { 0.0 },
                !shadow,
            );
        }
    }
    // Screen rectangles and source rectangles use high-resolution pixels, Y down.
    for (index, screen, source) in [
        (
            0,
            Rect::new(0.0, 20.0, 256.0, 276.0),
            Rect::new(0.0, 0.0, 256.0, 256.0),
        ),
        (
            1,
            Rect::new(256.0, 20.0, 512.0, 276.0),
            Rect::new(0.0, 0.0, 256.0, 256.0),
        ),
        (
            2,
            Rect::new(512.0, 20.0, 640.0, 276.0),
            Rect::new(0.0, 0.0, 128.0, 256.0),
        ),
        (
            2,
            Rect::new(128.0, 276.0, 256.0, 340.0),
            Rect::new(128.0, 0.0, 256.0, 64.0),
        ),
        (
            3,
            Rect::new(256.0, 276.0, 320.0, 340.0),
            Rect::new(0.0, 0.0, 64.0, 64.0),
        ),
    ] {
        if let Some(texture) = assets.logos.get(index) {
            builder.quad(
                Content::Logo,
                Some(texture.clone()),
                source,
                screen,
                0.0,
                false,
            );
        }
    }
    for (index, screen, source) in [
        (
            2,
            Rect::new(160.0, 408.0, 288.0, 440.0),
            Rect::new(128.0, 96.0, 256.0, 128.0),
        ),
        (
            3,
            Rect::new(288.0, 408.0, 480.0, 440.0),
            Rect::new(0.0, 96.0, 192.0, 128.0),
        ),
    ] {
        if let Some(texture) = assets.logos.get(index) {
            builder.quad(
                Content::Copyright,
                Some(texture.clone()),
                source,
                screen,
                0.0,
                false,
            );
        }
    }
    builder.quad(
        Content::CopyrightFade,
        None,
        Rect::default(),
        Rect::new(160.0, 408.0, 480.0, 440.0),
        1.0,
        false,
    );
    builder.quad(
        Content::Fade,
        None,
        Rect::default(),
        Rect::new(0.0, 0.0, 640.0, 480.0),
        2.0,
        false,
    );
}

/// Samples positions and colours each Update after the sequence advances its clock.
pub(super) fn present(
    run: Option<Res<AttractRun>>,
    mut planes: Query<(
        &Plane,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial2d<UiColorMaterial>,
    )>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
) {
    let Some(run) = run else {
        return;
    };
    let fraction = (run.pending * RATE).clamp(0.0, 1.0) as f32;
    let drawn = run.phase.drawn();
    for (plane, mut transform, mut visibility, handle) in &mut planes {
        let color = match &plane.content {
            Content::Background if matches!(drawn, Drawn::Cards(_)) => {
                Some(Color::WHITE.with_alpha(128.0 / 255.0))
            }
            Content::Card { index, shadow } => {
                if let Drawn::Cards(card) = &drawn {
                    if let Some(sprite) = index
                        .checked_sub(card.range.start)
                        .filter(|_| card.range.contains(index))
                        .and_then(|offset| card.sprites.get(offset))
                    {
                        let position = if *shadow {
                            sprite.shadow.sample(fraction)
                        } else {
                            sprite.foreground.sample(fraction)
                        };
                        let center = position + plane.size * 0.5;
                        transform.translation.x = center.x;
                        transform.translation.y = UI_HEIGHT - center.y;
                        Some(if *shadow {
                            Color::BLACK.with_alpha(card.shadow_alpha.sample(fraction))
                        } else {
                            let intensity = card.intensity.sample(fraction);
                            Color::srgb(intensity, intensity, intensity)
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            Content::Logo
                if matches!(
                    drawn,
                    Drawn::Explosion | Drawn::Logo | Drawn::Copyright | Drawn::LoopFade
                ) =>
            {
                Some(Color::WHITE.with_alpha(run.logo_alpha.sample(fraction) / 255.0))
            }
            Content::Copyright if matches!(drawn, Drawn::Copyright | Drawn::LoopFade) => {
                Some(Color::WHITE)
            }
            Content::CopyrightFade if matches!(drawn, Drawn::Copyright) => {
                Some(Color::BLACK.with_alpha(run.copyright_fade.sample(fraction) / 255.0))
            }
            Content::Fade => Some(Color::BLACK.with_alpha(run.fade.sample(fraction) / 255.0)),
            _ => None,
        };
        *visibility = if color.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(color) = color {
            if let Some(mut material) = materials.get_mut(&handle.0) {
                material.color = color;
            }
        }
    }
}

/// Builds persistent textured or solid quads for the scene.
struct Builder<'a, 'w, 's> {
    /// Commands of the scene-entry system.
    commands: &'a mut Commands<'w, 's>,
    /// Decoded texture dimensions used to normalize source-pixel rectangles.
    images: &'a Assets<Image>,
    /// Mesh assets that the quads own through their handles.
    meshes: &'a mut Assets<Mesh>,
    /// Colour material assets that presentation updates.
    materials: &'a mut Assets<UiColorMaterial>,
}

impl Builder<'_, '_, '_> {
    /// Creates a quad from source texture pixels and a high-resolution screen rectangle.
    fn quad(
        &mut self,
        content: Content,
        texture: Option<Handle<Image>>,
        source: Rect,
        screen: Rect,
        z: f32,
        additive: bool,
    ) {
        // High-resolution pixels become logical pixels; frame Y down becomes camera Y up.
        let size = screen.size() * 0.5;
        let center = screen.center() * 0.5;
        let texture_size = texture
            .as_ref()
            .and_then(|handle| self.images.get(handle))
            .map_or(Vec2::ONE, |image| image.size().as_vec2());
        let uv = UiAtlasUv::from_rect(
            source.min.x,
            source.min.y,
            source.width(),
            source.height(),
            texture_size.x,
            texture_size.y,
        );
        let mesh = self.meshes.add(uv.build_quad_mesh(size.x, size.y));
        let material = self.materials.add(UiColorMaterial {
            texture,
            additive,
            ..default()
        });
        self.commands.spawn((
            AttractEntity,
            Plane { content, size },
            Mesh2d(mesh),
            MeshMaterial2d(material),
            Transform::from_xyz(center.x, UI_HEIGHT - center.y, z),
            Visibility::Hidden,
            RenderLayers::layer(UiPlane::Credits.id()),
        ));
    }
}
