//! Window border loader implementation lives here.

use super::*;
use crate::color::UiColorMaterial;

/// Loads dialog border pieces from VFS menu assets.
///
/// Uses `btl_win_c_h.tex` for 2x source pixels. Returns an error when the
/// high-resolution texture cannot provide every required border piece.
pub(in crate::resources) fn load_borders(
    btl_win_c_h: &TEX,
    images: &mut Assets<Image>,
    materials: &mut Assets<UiColorMaterial>,
) -> anyhow::Result<WindowBinResource> {
    let resource = load_hires_borders(btl_win_c_h, images, materials)?;
    info!("Loaded hi-res border pieces from btl_win_c_h.tex");
    Ok(resource)
}

/// Builds hi-res border pieces from `btl_win_c_h.tex`.
///
/// Palette `0` selects the default grey border theme.
fn load_hires_borders(
    tex: &TEX,
    images: &mut Assets<Image>,
    materials: &mut Assets<UiColorMaterial>,
) -> anyhow::Result<WindowBinResource> {
    let rgba = match tex.to_rgba_with_palette(0) {
        Some(data) => data,
        None => tex.rgba_data().to_vec(),
    };
    let tex_w = tex.width;

    let mut load = |piece: &BorderPiece| -> anyhow::Result<BorderPieceData> {
        let hires_rect = piece.hires_atlas_rect();
        let lores_rect = piece.atlas_rect();
        let piece_rgba = extract_subrect(&rgba, tex_w, &hires_rect).ok_or_else(|| {
            anyhow!(
                "failed to extract hi-res border piece {:?} from btl_win_c_h.tex",
                piece
            )
        })?;
        Ok(create_piece_data(
            hires_rect.w,
            hires_rect.h,
            lores_rect.w,
            lores_rect.h,
            piece_rgba,
            images,
            materials,
        ))
    };

    Ok(WindowBinResource {
        top_edge: load(&BorderPiece::TopEdge)?,
        bottom_edge: load(&BorderPiece::BottomEdge)?,
        left_edge: load(&BorderPiece::LeftEdge)?,
        right_edge: load(&BorderPiece::RightEdge)?,
        top_left: load(&BorderPiece::TopLeft)?,
        top_right: load(&BorderPiece::TopRight)?,
        bottom_left: load(&BorderPiece::BottomLeft)?,
        bottom_right: load(&BorderPiece::BottomRight)?,
    })
}

/// Creates a [`BorderPieceData`] from raw RGBA pixel data.
///
/// `tex_w` and `tex_h` are source texture pixels. `display_w` and
/// `display_h` are logical UI pixels used when spawning the quad.
fn create_piece_data(
    tex_w: usize,
    tex_h: usize,
    display_w: usize,
    display_h: usize,
    rgba: Vec<u8>,
    images: &mut Assets<Image>,
    materials: &mut Assets<UiColorMaterial>,
) -> BorderPieceData {
    BorderPieceData {
        material: create_sprite_material(tex_w, tex_h, rgba, images, materials),
        width: display_w as f32,
        height: display_h as f32,
    }
}
