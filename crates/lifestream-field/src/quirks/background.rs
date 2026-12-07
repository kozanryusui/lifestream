//! Background tile compatibility quirks live here.
//!
//! Field background loading stores layer 1 z-depth as a normalized renderer
//! depth value. The runtime applies hardcoded depth edits before tile
//! submission. This module owns those renderer-depth constants and leaves
//! camera-depth conversion to [`crate::camera::FieldCamera`].
//!
//! The snow fields of the Great Glacier and the wind fields of the Whirlwind
//! Maze draw their scrolling layer more than once side by side, so it fills
//! a rendered view wider than the original `320x224` view. Gaea's Cliff draws its screen-fixed snow
//! overlay three times side by side for the same reason.

/// Fields whose layer 3 is the falling snow of the Great Glacier.
///
/// Each layer has 88 tiles of 32x32 from `(-176, -128)` that cover the
/// `352x256` parallax area exactly, and the field scripts scroll it with
/// `BGSCR` layer 3 at `x = -320`. The pattern repeats at the area width, so
/// copies placed side by side join without a seam.
const SNOW_PARALLAX_FIELDS: [&str; 20] = [
    "hyou1", "hyou2", "hyou3", "hyou4", "hyou5_1", "hyou5_2", "hyou5_4", "hyou6", "hyou7",
    "hyou8_1", "hyou9", "hyou10", "hyou11", "hyou13_1", "move_d", "move_f", "move_i", "move_r",
    "move_s", "move_u",
];

/// Whirlwind Maze fields and their wind layer.
///
/// Each layer has 32x32 tiles that cover its parallax area exactly: `352x256`
/// for layer 2 of `trnad_1`, `trnad_2` and `trnad_4`, `384x256` for layer 3 of
/// `trnad_3`. The field scripts scroll it continuously with `BGSCR`, so the
/// pattern repeats at the area width.
const WIND_PARALLAX_LAYERS: [(&str, usize); 4] = [
    ("trnad_1", 2),
    ("trnad_2", 2),
    ("trnad_3", 3),
    ("trnad_4", 2),
];

/// Fields whose layer 3 is the screen-fixed snow overlay of Gaea's Cliff.
///
/// Each of the four animation states has 70 tiles of 32x32 from
/// `(-160, -120)` that cover the `320x224` view exactly. The layer has
/// parallax multiplier 0, so it stays fixed on the screen, and entity
/// `"briz"` cycles background state 1 through the four states.
const SNOW_OVERLAY_FIELDS: [&str; 4] = ["gaia_1", "gaia_2", "gaia_31", "gaiin_4"];

/// Width of the Gaea's Cliff snow overlay in field pixels: 10 tiles of 32.
const SNOW_OVERLAY_WIDTH: f32 = 320.0;

/// Divisor applied to raw layer 1 renderer-depth values.
const LAYER1_RAW_Z_DEPTH_DIVISOR: f32 = 10000000.0;

/// Converts a raw layer 1 tile z-depth into normalized renderer-depth units.
///
/// `raw_z_depth` comes from the serialized runtime z-depth slot in the field
/// background tile record. The return value is the normalized renderer-depth
/// value before hardcoded processing.
pub(crate) fn layer1_renderer_depth_from_raw(raw_z_depth: u32) -> f32 {
    raw_z_depth as f32 / LAYER1_RAW_Z_DEPTH_DIVISOR
}

/// Applies layer 1 renderer-depth processing with no field-id guard.
///
/// The returned value remains in normalized renderer-depth units.
pub(crate) fn process_layer1_renderer_depth(z_depth: f32) -> f32 {
    if z_depth >= 0.9997 {
        z_depth - 0.0004
    } else {
        z_depth
    }
}

/// Applies field-specific layer 1 renderer-depth processing.
pub(crate) fn process_layer1_field_renderer_depth(
    field_name: &str,
    z_depth: f32,
    sprite_id: u16,
    uses_alternate_texture_page: bool,
) -> f32 {
    if uses_alternate_texture_page && z_depth > 0.999 && field_name == "tin_1" {
        return z_depth + 0.0002;
    }

    if z_depth > 0.993 && z_depth < 0.994 && field_name == "ujunon1" {
        return 0.9933;
    }

    match sprite_id {
        4092 if field_name == "min51_1" => 0.9983,
        4094 if field_name == "min51_1" => 0.9989,
        _ => z_depth,
    }
}

/// Applies field-specific layer 1 renderer-depth replacements and post-loop processing.
pub(crate) fn process_layer1_field_post_loop_renderer_depth(
    field_name: &str,
    tile_index: usize,
    sprite_id: u16,
    z_depth: f32,
) -> f32 {
    if sprite_id == 0xFB && field_name == "fship_12" {
        return 0.944;
    }

    if matches!(tile_index, 4 | 6 | 8 | 33 | 35 | 37 | 64 | 66 | 69) && field_name == "mktpb" {
        return 0.99529;
    }

    if tile_index == 78 && field_name == "md1_1" {
        return 0.970;
    }

    if (292..=302).contains(&tile_index) && field_name == "semkin_5" {
        return z_depth - 0.01;
    }

    if matches!(tile_index, 35 | 36 | 37 | 65) && field_name == "niv_ti2" {
        return 0.970;
    }

    if matches!(tile_index, 209 | 235) && field_name == "mds7_w1" {
        return 0.890;
    }

    if matches!(tile_index, 236 | 237 | 304) && field_name == "las2_2" {
        return z_depth + 0.005;
    }

    z_depth
}

/// Returns whether a layer 0 tile is hidden by offscreen placement.
///
/// These tiles should have their X position set to `10000` in field
/// pixels. Lifestream omits them from base-image composition so the composed
/// texture does not grow to include the far-offscreen destination.
pub(crate) fn layer0_tile_is_offscreen_hidden(field_name: &str, tile_index: usize) -> bool {
    matches!(
        (field_name, tile_index),
        ("cos_btm", 626)
            | ("nivinn_2", 480)
            | ("blinst_2", 640 | 641)
            | ("jtmpin2", 132 | 163 | 244 | 245)
    )
}

/// Returns whether a layer 1 tile is hidden by offscreen placement.
pub(crate) fn layer1_tile_is_offscreen_hidden(
    field_name: &str,
    active_palette_index: u16,
    palette_count: usize,
) -> bool {
    usize::from(active_palette_index) == palette_count + 1 && field_name == "md_e1"
}

/// Returns the upward background presentation adjustment in logical field pixels.
pub(crate) fn vertical_presentation_adjustment(
    field_name: &str,
    layer_index: usize,
    composition_lower_y: f32,
    scripted_scroll_composition: bool,
) -> f32 {
    if field_name == "corel3" && layer_index <= 1 && scripted_scroll_composition {
        return 2.0;
    }

    if field_name == "gaia_31"
        && ((layer_index == 0 && composition_lower_y < 7.0)
            || (layer_index == 1 && composition_lower_y < 9.0))
    {
        return 4.0;
    }

    0.0
}

/// Returns how many copies of a parallax layer the field draws side by side.
///
/// `layer_index` is the background layer, 2 or 3. The snow layer 3 of the
/// [`SNOW_PARALLAX_FIELDS`] and the wind layers of the
/// [`WIND_PARALLAX_LAYERS`] get two copies, which cover views up to the doubled
/// area width minus one tile column (`672` pixels for a `352` area); every
/// other layer gets one. The copies are a Lifestream extension for views wider
/// than the original.
pub(crate) fn parallax_layer_copies(field_name: &str, layer_index: usize) -> u16 {
    if (layer_index == 3 && SNOW_PARALLAX_FIELDS.contains(&field_name))
        || WIND_PARALLAX_LAYERS.contains(&(field_name, layer_index))
    {
        2
    } else {
        1
    }
}

/// Returns the horizontal offsets in field pixels of the extra copies of a screen-fixed layer.
///
/// `layer_index` is the background layer. The snow overlay layer 3 of the
/// [`SNOW_OVERLAY_FIELDS`] gets a copy at each side, which give `960` pixels
/// of snow for views up to `960` pixels wide; every other layer gets none.
/// The copies are a Lifestream extension for views wider than the original.
pub(crate) fn screen_layer_copy_offsets(field_name: &str, layer_index: usize) -> &'static [f32] {
    if layer_index == 3 && SNOW_OVERLAY_FIELDS.contains(&field_name) {
        &[-SNOW_OVERLAY_WIDTH, SNOW_OVERLAY_WIDTH]
    } else {
        &[]
    }
}
