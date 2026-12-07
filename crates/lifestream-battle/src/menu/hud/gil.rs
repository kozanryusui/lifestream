//! Names the amounts of the Gil Toss window.
//!
//! Fixed menu focus owns the chosen amount; projection supplies the party's gil.
//! [`super::lists::digits`] draws them with battle-window digits; a scrolling
//! `zeni` texture quad lies behind them.

use super::sample::MenuAge;
use lifestream_app::vfs::VFS;
use lifestream_render::model::texture::image_from_tex;
use lifestream_ui::{
    color::UiColorMaterial, draw::UiDrawTarget, geometry::UiPointCoordinates,
    window::UiWindowSurface, UiPointLowRes,
};

use anyhow::Result;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use lifestream_formats::TEX;

/// Selects the number shown by a Gil Toss amount.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum GilValue {
    /// Shows the gil chosen for the throw.
    Selected,
    /// Shows the party's gil after the throw.
    Remaining,
    /// Shows the party's gil before the throw.
    Total,
}

/// Marks the scrolling `zeni` background quad of the Gil Toss window.
///
/// [`spawn_background`] creates it under the window content; [`scroll`] moves
/// its texture coordinates with the menu frame counter.
#[derive(Component)]
pub(crate) struct GilBackground {
    /// Menu frame phase from 0 through 31 that the mesh shows.
    phase: u32,
}

/// Window-local low-resolution rectangle of the background quad.
///
/// The original draws it at screen `(53, 177)` with size `158 x 52`; the window
/// starts at `(50, 174)`.
const BACKGROUND_RECT: (Vec2, Vec2) = (Vec2::new(3.0, 3.0), Vec2::new(158.0, 52.0));

/// Builds the background quad mesh for menu frame phase `phase`.
///
/// The texture repeats: the UV origin is `((2p + 3) / 64, (3 - p) / 32)` and
/// the UV extent `(2.46875, 1.625)`. Vertex positions are logical UI pixels
/// with Y up from the quad's top left corner.
fn background_mesh(phase: u32) -> Mesh {
    let (_, size) = BACKGROUND_RECT;
    let p = phase as f32;
    let origin = Vec2::new((2.0 * p + 3.0) / 64.0, (3.0 - p) / 32.0);
    let extent = Vec2::new(2.46875, 1.625);
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [0.0, 0.0, 0.0],
            [size.x, 0.0, 0.0],
            [0.0, -size.y, 0.0],
            [size.x, -size.y, 0.0],
        ],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![
            [origin.x, origin.y],
            [origin.x + extent.x, origin.y],
            [origin.x, origin.y + extent.y],
            [origin.x + extent.x, origin.y + extent.y],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; 4])
    .with_inserted_indices(Indices::U32(vec![0, 2, 1, 1, 2, 3]))
}

/// Spawns the background quad of the Gil Toss window behind its text.
///
/// The quad samples `menu/zeni_h.tex` with repeat addressing and draws white
/// at alpha `0x80`, as the original's packed color `0x80ffffff`.
pub(crate) fn spawn_background(
    commands: &mut Commands,
    surface: &UiWindowSurface,
    vfs: &VFS,
    assets: &mut BackgroundAssets,
) -> Result<()> {
    let tex = vfs.get_parsed::<TEX>("ff7/data/menu/zeni_h.tex")?;
    let texture = assets.images.add(image_from_tex(&tex)?);
    let material = assets.materials.add(UiColorMaterial {
        color: Color::srgba_u8(0xff, 0xff, 0xff, 0x80),
        texture: Some(texture),
        ..default()
    });
    let (origin, _) = BACKGROUND_RECT;
    let root = commands
        .spawn((
            GilBackground { phase: 0 },
            Mesh2d(assets.meshes.add(background_mesh(0))),
            MeshMaterial2d(material),
            // Below the window text, which draws at depth 1.
            Transform::from_translation(
                surface
                    .top_left_position(UiPointLowRes::new(origin.x, origin.y).logical_point(), 0.5),
            ),
            Visibility::Inherited,
            surface.render_layers().clone(),
        ))
        .id();
    commands.entity(surface.content_root).add_child(root);
    Ok(())
}

/// Borrows the asset stores that the background quad needs.
pub(crate) struct BackgroundAssets<'a> {
    /// Images receiving the decoded `zeni` texture.
    pub images: &'a mut Assets<Image>,
    /// Meshes receiving the background quad.
    pub meshes: &'a mut Assets<Mesh>,
    /// Materials receiving the background material.
    pub materials: &'a mut Assets<UiColorMaterial>,
}

/// Scrolls the background texture in [`Update`] with the menu frame counter.
///
/// The phase is the menu update count modulo 32; it keeps advancing while the
/// battle is paused, as the original's menu frame counter does.
pub(crate) fn scroll(
    roots: Query<&MenuAge>,
    mut backgrounds: Query<(&mut GilBackground, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Ok(age) = roots.single() else {
        return;
    };
    let phase = age.mutations & 31;
    for (mut background, mesh) in &mut backgrounds {
        if background.phase == phase {
            continue;
        }
        if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            *mesh = background_mesh(phase);
            background.phase = phase;
        }
    }
}
