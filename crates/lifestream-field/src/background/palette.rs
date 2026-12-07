//! Active palette texture upload for field background materials.
//!
//! This module owns the GPU texture containing active field palettes used by
//! background materials. Palette script commands update rows in this image
//! so paletted background textures can stay indexed after loading.

use crate::{background::material::FieldBackgroundMaterialRefresh, vm::FieldVmResource};

use bevy::{
    asset::RenderAssetUsages,
    ecs::message::MessageReader,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_vm_field::Palette;
use log::error;

/// Width of the active palette texture in palette entries.
pub(super) const BACKGROUND_PALETTE_TEXTURE_WIDTH: u32 = 256;

/// Height of the active palette texture in active palette slots.
///
/// The field VM exposes `21` active palettes. The first `16` are used by
/// field background tile drawing, while the extra rows remain available for
/// script-side palette movement and later renderer behavior.
const BACKGROUND_PALETTE_TEXTURE_HEIGHT: u32 = 21;

/// Bytes per RGBA pixel in the active palette texture.
pub(super) const BACKGROUND_PALETTE_BYTES_PER_COLOR: usize = 4;

/// Resource that owns the active background palette image handle.
///
/// Created during [`crate::FieldPhase::Load`] and consumed by
/// background material creation, palette updates, and base-image stamp
/// recomposition. The handle stays authoritative until the loaded field scene
/// is replaced.
#[derive(Resource, Debug)]
pub(crate) struct FieldBackgroundPaletteTexture {
    /// Image asset handle for the `256x21` active-palette RGBA texture.
    pub(crate) image_handle: Handle<Image>,
}

/// Event emitted when a field VM active palette changes.
///
/// The field script host produces this message after an active palette row
/// changes. `background_apply_palette_texture_changes` consumes it during the
/// data-loaded startup pass and fixed VM-apply stage, then touches affected
/// materials so Bevy refreshes texture bindings.
#[derive(Message)]
pub struct FieldBackgroundPaletteChanged {
    /// Active palette texture row that changed.
    pub palette_index: usize,
    /// Copied active palette data after the field script command completed.
    pub palette: Palette,
}

/// Creates the GPU active-palette texture for background materials.
///
/// Runs during [`crate::FieldPhase::Load`] before base and overlay
/// background materials are created. It copies all active field VM palette rows
/// into a `256x21` RGBA image resource.
pub(super) fn background_create_palette_texture(
    mut commands: Commands,
    field_vm: Res<FieldVmResource>,
    mut images: ResMut<Assets<Image>>,
) {
    let pixel_count = BACKGROUND_PALETTE_TEXTURE_WIDTH * BACKGROUND_PALETTE_TEXTURE_HEIGHT;

    let byte_count = pixel_count as usize * BACKGROUND_PALETTE_BYTES_PER_COLOR;

    let mut pixels = vec![0; byte_count];
    for palette_slot in 0..BACKGROUND_PALETTE_TEXTURE_HEIGHT as usize {
        let palette = match field_vm.vm.active_palette(palette_slot) {
            Ok(palette) => palette,
            Err(error) => {
                error!(
                    "Failed to resolve active palette {} during palette texture creation: {}",
                    palette_slot, error
                );
                continue;
            }
        };
        write_palette_row(&mut pixels, palette_slot, palette);
    }

    let mut image = Image::new(
        Extent3d {
            width: BACKGROUND_PALETTE_TEXTURE_WIDTH,
            height: BACKGROUND_PALETTE_TEXTURE_HEIGHT,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });

    commands.insert_resource(FieldBackgroundPaletteTexture {
        image_handle: images.add(image),
    });
}

/// Uploads changed active palette rows to the GPU palette texture.
///
/// Runs during the data-loaded startup pass and fixed VM-apply stage after
/// palette messages are dispatched. The system mutates the palette image and
/// touches materials that reference it so Bevy refreshes the render resource.
pub(super) fn background_apply_palette_texture_changes(
    mut events: MessageReader<FieldBackgroundPaletteChanged>,
    palette_texture: Res<FieldBackgroundPaletteTexture>,
    mut images: ResMut<Assets<Image>>,
    mut material_refresh: FieldBackgroundMaterialRefresh,
) {
    let Some(mut image) = images.get_mut(&palette_texture.image_handle) else {
        error!("Background palette texture update skipped because the image asset is missing");
        return;
    };
    let Some(image_data) = image.data.as_mut() else {
        error!("Background palette texture update skipped because the image has no CPU data");
        return;
    };

    let mut palette_changed = false;
    for event in events.read() {
        write_palette_row(image_data, event.palette_index, &event.palette);
        palette_changed = true;
    }

    if palette_changed {
        material_refresh.touch_palette_users(&palette_texture.image_handle);
    }
}

/// Writes an active palette row into the texture pixel buffer.
fn write_palette_row(pixels: &mut [u8], palette_slot: usize, palette: &Palette) {
    let row_pixel_start = palette_slot * BACKGROUND_PALETTE_TEXTURE_WIDTH as usize;

    // The palette image is allocated as `256x21` RGBA and palette change
    // messages are produced from active VM palette rows.
    for (color_bytes, color) in pixels
        .chunks_exact_mut(BACKGROUND_PALETTE_BYTES_PER_COLOR)
        .skip(row_pixel_start)
        .take(BACKGROUND_PALETTE_TEXTURE_WIDTH as usize)
        .zip(palette.iter())
    {
        color_bytes[0] = color.r;
        color_bytes[1] = color.g;
        color_bytes[2] = color.b;
        color_bytes[3] = color.a;
    }
}
