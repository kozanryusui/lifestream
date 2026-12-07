//! Loads world navigation map and marker images.
//!
//! Boot stores the image handles in [`NavigationAssets`]. Scenes own map sprites.

use crate::navigation::NavigationAssets;
use lifestream_app::vfs::VFS as GameVfs;
use lifestream_render::model::texture::image_from_tex;

use bevy::prelude::*;
use lifestream_formats::TEX;

/// Loads navigation images during required-resource boot and installs [`NavigationAssets`].
pub(crate) fn load(
    vfs: Res<GameVfs>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) -> Result<()> {
    let compact: TEX = vfs.vfs.get_parsed("ff7/data/wm/radar.tex")?;
    let expanded_original: TEX = vfs.vfs.get_parsed("ff7/data/wm/midlmap.tex")?;
    let expanded_updated: TEX = vfs.vfs.get_parsed("ff7/data/wm/midlmap2.tex")?;
    let markers: TEX = vfs.vfs.get_parsed("ff7/data/wm/map.tex")?;
    let compact = image_from_tex(&compact)?;
    let expanded_original = image_from_tex(&expanded_original)?;
    let expanded_updated = image_from_tex(&expanded_updated)?;
    let markers = image_from_tex(&markers)?;
    commands.insert_resource(NavigationAssets {
        compact: images.add(compact),
        expanded_original: images.add(expanded_original),
        expanded_updated: images.add(expanded_updated),
        markers: images.add(markers),
    });
    Ok(())
}
