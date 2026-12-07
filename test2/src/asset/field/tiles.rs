//! Writes and reads `background/tiles.tiles`, the background tiles of field section 8.
//!
//! The file is a text table. The first line is `tiles 1`; `#` starts a
//! comment. Each further line is a tile; tiles of a layer are consecutive and
//! keep their native order. The columns are:
//!
//! | Column | Value |
//! | --- | --- |
//! | `layer` | Layer 0 to 3 |
//! | `x`, `y` | Destination position, in background pixels |
//! | `page`, `sx`, `sy` | Primary texture page and source position, in page pixels |
//! | `page2`, `sx2`, `sy2` | Alternate texture page and source position |
//! | `alt` | `alt` when the tile draws from the alternate page, else `-` |
//! | `blend` | Blend selector of the alternate page: `blend`, `add`, `subtract`, `add_quarter`, `none`, or a number |
//! | `palette` | Palette row of paletted pages |
//! | `sprite` | Sprite depth for sorting |
//! | `state` | Background-state register (0 to 63 in layers 1 to 3) and bit mask as `register/mask`; `0/0` and layer 0 are always visible |
//! | `format` | Pixel format of the source page |
//! | `meta` | Texture page metadata byte |
//! | `depth` | Renderer depth, in units of 1/10000000 |
//!
//! Optional `key=value` columns follow when the tile differs from its rule:
//! `uv=u,v` when the normalized source coordinates differ from
//! `source * 10000000 / 256` of the selected page coordinates, `size=w,h`
//! when the unused size words differ from the layer default (0, 16, 32, 32),
//! and `legacy=x,y` when the legacy source words are not 0.
//!
//! The page that a tile draws from must be a present page of
//! `background.toml`: `page` in layer 0, which ignores `alt`, and in the
//! other layers `page2` with `alt` and `page` without.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

use lifestream_formats::common::image::PixelFormat;
use lifestream_formats::fld::{Tile, TileBlendMode};
use std::fmt::Write;

/// Header line of the file.
pub const HEADER: &str = "tiles 1";

/// Highest background-state register: the game keeps 64 register bytes.
const MAX_REGISTER: u8 = 63;

/// Default unused size word of each layer.
const DEFAULT_SIZE: [u16; 4] = [0, 16, 32, 32];

/// Names of the blend selectors.
const BLENDS: [(&str, u16); 5] = [
    ("blend", 0),
    ("add", 1),
    ("subtract", 2),
    ("add_quarter", 3),
    ("none", 0xFFFF),
];

/// Returns the normalized source coordinates that the selected page coordinates give.
fn derived_uv(tile: &Tile) -> (u32, u32) {
    let (x, y) = match tile.alternate_texture_page {
        true => (tile.source_x2, tile.source_y2),
        false => (tile.source_x, tile.source_y),
    };
    // A page is 256 pixels wide; the game divides the stored value by 10000000.
    let scale = |pixels: u16| (u64::from(pixels) * 10_000_000 / 256) as u32;
    (scale(x), scale(y))
}

/// Returns the blend selector of a tile as a number.
fn blend_number(mode: &TileBlendMode) -> u16 {
    *mode as u16
}

/// Returns the blend selector of a number, or `None` for numbers without a selector.
fn blend_mode(number: u16) -> Option<TileBlendMode> {
    match number {
        0 => Some(TileBlendMode::Blend),
        1 => Some(TileBlendMode::Add),
        2 => Some(TileBlendMode::Subtract),
        3 => Some(TileBlendMode::AddQuarter),
        34 => Some(TileBlendMode::Unknown34),
        60 => Some(TileBlendMode::Unknown60),
        349 => Some(TileBlendMode::Unknown349),
        0xFFFF => Some(TileBlendMode::None),
        _ => None,
    }
}

/// Returns the pixel format of a number.
fn pixel_format(number: u16) -> Option<PixelFormat> {
    match number {
        0 => Some(PixelFormat::PalettedHalfWidth),
        1 => Some(PixelFormat::Paletted),
        2 => Some(PixelFormat::BGR555),
        3 => Some(PixelFormat::BGR888),
        4 => Some(PixelFormat::BGRA8888),
        _ => None,
    }
}

/// Appends the line of a tile of `layer` to `out`.
pub fn render_tile(out: &mut String, layer: usize, tile: &Tile) {
    let number = blend_number(&tile.blend_mode);
    let blend = BLENDS
        .iter()
        .find(|(_, value)| *value == number)
        .map_or_else(|| number.to_string(), |(name, _)| name.to_string());
    let _ = write!(
        out,
        "{layer} {} {} {} {} {} {} {} {} {} {blend} {} {} {}/{} {} {} {}",
        tile.position_x,
        tile.position_y,
        tile.texture_index,
        tile.source_x,
        tile.source_y,
        tile.texture_index2,
        tile.source_x2,
        tile.source_y2,
        if tile.alternate_texture_page {
            "alt"
        } else {
            "-"
        },
        tile.active_palette_index,
        tile.z_order,
        tile.visibility_register_index,
        tile.visibility_bitmask,
        tile.pixel_format as u16,
        tile.texture_page_metadata,
        tile.runtime_z_depth_1,
    );
    if derived_uv(tile) != (tile.source_u, tile.source_v) {
        let _ = write!(out, " uv={},{}", tile.source_u, tile.source_v);
    }
    let size = DEFAULT_SIZE.get(layer).copied().unwrap_or(0);
    if (tile.unused_width, tile.unused_height) != (size, size) {
        let _ = write!(out, " size={},{}", tile.unused_width, tile.unused_height);
    }
    if (tile.legacy_source_x, tile.legacy_source_y) != (0, 0) {
        let _ = write!(
            out,
            " legacy={},{}",
            tile.legacy_source_x, tile.legacy_source_y
        );
    }
    out.push('\n');
}

/// Returns the header and column comment of the file.
pub fn header() -> String {
    format!(
        "{HEADER}\n# layer x y page sx sy page2 sx2 sy2 alt blend palette sprite state format meta depth [uv= size= legacy=]\n"
    )
}

/// Returns the layer and tile of a line, or a diagnostic.
pub fn read_tile(text: &str, span: Span) -> Result<(usize, Tile), Diagnostic> {
    let error = |message: String| Diagnostic::error(Code::Syntax, span.clone(), message);
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.len() < 17 {
        return Err(error(
            "a tile needs 17 columns: layer x y page sx sy page2 sx2 sy2 alt blend palette sprite state format meta depth".to_string(),
        ));
    }
    let int = |index: usize| -> Result<i64, Diagnostic> {
        let token = tokens.get(index).copied().unwrap_or("");
        token
            .parse::<i64>()
            .map_err(|_| error(format!("column {} `{token}` needs an integer", index + 1)))
    };
    let ranged = |index: usize, min: i64, max: i64| -> Result<i64, Diagnostic> {
        let value = int(index)?;
        match (min..=max).contains(&value) {
            true => Ok(value),
            false => Err(Diagnostic::error(
                Code::Range,
                span.clone(),
                format!("column {} = {value} is outside {min} to {max}", index + 1),
            )),
        }
    };
    let layer = ranged(0, 0, 3)? as usize;
    let alternate = match tokens.get(9).copied() {
        Some("alt") => true,
        Some("-") => false,
        other => {
            return Err(error(format!(
                "column 10 `{}` needs `alt` or `-`",
                other.unwrap_or("")
            )))
        }
    };
    let blend_token = tokens.get(10).copied().unwrap_or("");
    let blend = BLENDS
        .iter()
        .find(|(name, _)| *name == blend_token)
        .map(|(_, value)| *value)
        .or_else(|| blend_token.parse::<u16>().ok())
        .and_then(blend_mode)
        .ok_or_else(|| error(format!("`{blend_token}` is no blend selector")))?;
    let state = tokens.get(13).copied().unwrap_or("");
    let (register, mask) = state
        .split_once('/')
        .and_then(|(register, mask)| Some((register.parse::<u8>().ok()?, mask.parse::<u8>().ok()?)))
        // Layer 0 is always visible, so only the other layers index the 64 registers.
        .filter(|(register, _)| layer == 0 || *register <= MAX_REGISTER)
        .ok_or_else(|| {
            error(format!(
                "state `{state}` needs `register/mask` with a register from 0 to {MAX_REGISTER}"
            ))
        })?;
    let format = pixel_format(ranged(14, 0, 0xffff)? as u16)
        .ok_or_else(|| error("the pixel format needs a number from 0 to 4".to_string()))?;
    let size = DEFAULT_SIZE.get(layer).copied().unwrap_or(0);
    let mut tile = Tile {
        position_x: ranged(1, -32768, 32767)? as i16,
        position_y: ranged(2, -32768, 32767)? as i16,
        legacy_source_x: 0,
        legacy_source_y: 0,
        source_x: ranged(4, 0, 0xffff)? as u16,
        source_y: ranged(5, 0, 0xffff)? as u16,
        source_x2: ranged(7, 0, 0xffff)? as u16,
        source_y2: ranged(8, 0, 0xffff)? as u16,
        unused_width: size,
        unused_height: size,
        active_palette_index: ranged(11, 0, 0xffff)? as u16,
        z_order: ranged(12, 0, 0xffff)? as u16,
        visibility_register_index: register,
        visibility_bitmask: mask,
        alternate_texture_page: alternate,
        texture_page_metadata: ranged(15, 0, 255)? as u8,
        blend_mode: blend,
        texture_index: ranged(3, 0, 0xffff)? as u16,
        texture_index2: ranged(6, 0, 0xffff)? as u16,
        pixel_format: format,
        runtime_z_depth_1: ranged(16, 0, i64::from(u32::MAX))? as u32,
        source_u: 0,
        source_v: 0,
    };
    (tile.source_u, tile.source_v) = derived_uv(&tile);
    for option in tokens.iter().skip(17) {
        let (key, value) = option
            .split_once('=')
            .ok_or_else(|| error(format!("`{option}` needs `key=value`")))?;
        let pair = value.split_once(',');
        match (key, pair) {
            ("uv", Some((u, v))) => {
                tile.source_u = u
                    .parse()
                    .map_err(|_| error(format!("`{option}` needs two integers")))?;
                tile.source_v = v
                    .parse()
                    .map_err(|_| error(format!("`{option}` needs two integers")))?;
            }
            ("size", Some((w, h))) => {
                tile.unused_width = w
                    .parse()
                    .map_err(|_| error(format!("`{option}` needs two integers")))?;
                tile.unused_height = h
                    .parse()
                    .map_err(|_| error(format!("`{option}` needs two integers")))?;
            }
            ("legacy", Some((x, y))) => {
                tile.legacy_source_x = x
                    .parse()
                    .map_err(|_| error(format!("`{option}` needs two integers")))?;
                tile.legacy_source_y = y
                    .parse()
                    .map_err(|_| error(format!("`{option}` needs two integers")))?;
            }
            _ => return Err(error(format!("unknown tile option `{option}`"))),
        }
    }
    Ok((layer, tile))
}
