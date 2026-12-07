//! Declares effect geometry and sprite quads as typed constant tables.
//!
//! Some effects draw meshes, sprites and camera scripts that no archive member
//! supplies. Their definitions declare that data in `data` modules, which the
//! `effect_tables` utility writes. Archive meshes and sprite tables convert into
//! the same face and quad types, so the loaders handle both sources the same way.
//!
//! The macros keep tables compact:
//!
//! | Macro | Produces |
//! | --- | --- |
//! | `tri!(a, b, c; [u, v], [u, v], [u, v])` | White [`TexturedFace::Triangle`]; append `; brightness` for other grays |
//! | `quad!(a, b, c, d; [u, v], ...)` | [`TexturedFace::Quad`] with the same brightness rule |
//! | `tri!(a, b, c; rgb [r, g, b], ...)` | [`ColoredFace::Triangle`]; `quad!` with `rgb` gives [`ColoredFace::Quad`] |
//! | `points![x y z, x y z, ...]` | Array of native `[i16; 3]` positions |
//! | `sprite!(page; [x, y] [w, h]; [u, v])` | [`SpriteQuad`] without flip; append `; Horizontal`, `; Vertical` or `; Both` |
//! | `sprite!(page; [x, y] [w, h] / [uw, uh]; [u, v])` | [`SpriteQuad`] with a texture rectangle size that differs from the geometry size |
//!
//! Positions use native XYZ in native model units. Texture coordinates use
//! texture-page pixels.

use anyhow::{Context, Result};
use lifestream_formats::battle::{LmdMesh, SpriteFlip, SpriteTable};

/// Declares loose effect geometry.
#[derive(Debug)]
pub struct MeshTable {
    /// Definition-owned native XYZ positions in native model units.
    pub positions: &'static [[i16; 3]],
    /// Definition-owned textured faces in drawing order.
    pub textured: &'static [TexturedFace],
    /// Definition-owned vertex-colored faces in drawing order.
    pub colored: &'static [ColoredFace],
}

/// Declares a textured face with its vertex brightness.
///
/// Vertex indices address the owning mesh's positions; loading checks them.
#[derive(Clone, Debug)]
pub enum TexturedFace {
    /// Draws a triangle.
    Triangle {
        /// Zero-based position indices in source winding.
        vertices: [u16; 3],
        /// U/V pairs in texture-page pixels, in vertex order.
        uv: [[u8; 2]; 3],
        /// Gray vertex color from 0 through 255; 255 draws the texture unchanged.
        brightness: u8,
    },
    /// Draws a quad whose corners form a triangle strip.
    Quad {
        /// Zero-based position indices in strip order.
        vertices: [u16; 4],
        /// U/V pairs in texture-page pixels, in vertex order.
        uv: [[u8; 2]; 4],
        /// Gray vertex color from 0 through 255; 255 draws the texture unchanged.
        brightness: u8,
    },
}

/// Declares an untextured face with per-vertex colors.
///
/// Vertex indices address the owning mesh's positions; loading checks them.
#[derive(Clone, Debug)]
pub enum ColoredFace {
    /// Draws a triangle.
    Triangle {
        /// Zero-based position indices in source winding.
        vertices: [u16; 3],
        /// Red, green and blue in vertex order.
        rgb: [[u8; 3]; 3],
    },
    /// Draws a quad whose corners form a triangle strip.
    Quad {
        /// Zero-based position indices in strip order.
        vertices: [u16; 4],
        /// Red, green and blue in vertex order.
        rgb: [[u8; 3]; 4],
    },
}

/// Declares a textured sprite quad in native sprite-plane and texture coordinates.
#[derive(Clone, Debug)]
pub struct SpriteQuad {
    /// Texture-page key resolved against the effect's texture bindings.
    pub page: i16,
    /// Top-left corner in sprite-plane units, with positive Y downward; a unit spans eight native view units.
    pub position: [i16; 2],
    /// Width and height in sprite-plane units.
    pub size: [u8; 2],
    /// Top-left texture coordinate in texture pixels, with positive V downward.
    pub uv: [i16; 2],
    /// Width and height of the texture rectangle in texture pixels.
    ///
    /// Ordinary tables use the geometry size. Custom consumers that read the
    /// high extent bytes of the source record can declare a different size.
    pub uv_size: [u8; 2],
    /// Texture axes that the quad reverses.
    pub flip: Flip,
}

/// Selects the texture axes a sprite quad reverses.
#[derive(Clone, Copy, Debug)]
pub enum Flip {
    /// Keeps both axes.
    None,
    /// Reverses U.
    Horizontal,
    /// Reverses V.
    Vertical,
    /// Reverses U and V.
    Both,
}

impl Flip {
    /// Returns whether U runs right to left.
    pub(crate) fn horizontal(&self) -> bool {
        matches!(self, Flip::Horizontal | Flip::Both)
    }

    /// Returns whether V runs bottom to top.
    pub(crate) fn vertical(&self) -> bool {
        matches!(self, Flip::Vertical | Flip::Both)
    }
}

/// Converts archive geometry into textured and colored faces.
///
/// Textured intensity `0x80` doubles to white. Indices that exceed `u16` are
/// an error; loading checks the remaining range against the positions.
pub(crate) fn mesh_faces(mesh: &LmdMesh) -> Result<(Vec<TexturedFace>, Vec<ColoredFace>)> {
    let index = |vertex: &usize| u16::try_from(*vertex).context("LMD vertex index exceeds u16");
    let mut textured = Vec::new();
    for face in &mesh.textured_triangles {
        let [a, b, c] = &face.vertices;
        textured.push(TexturedFace::Triangle {
            vertices: [index(a)?, index(b)?, index(c)?],
            uv: face.uv,
            brightness: face.intensity.saturating_mul(2),
        });
    }
    for face in &mesh.textured_quads {
        let [a, b, c, d] = &face.vertices;
        textured.push(TexturedFace::Quad {
            vertices: [index(a)?, index(b)?, index(c)?, index(d)?],
            uv: face.uv,
            brightness: face.intensity.saturating_mul(2),
        });
    }
    let mut colored = Vec::new();
    for face in &mesh.triangles {
        let [a, b, c] = &face.vertices;
        colored.push(ColoredFace::Triangle {
            vertices: [index(a)?, index(b)?, index(c)?],
            rgb: face.colors.each_ref().map(|color| color.rgb),
        });
    }
    for face in &mesh.quads {
        let [a, b, c, d] = &face.vertices;
        colored.push(ColoredFace::Quad {
            vertices: [index(a)?, index(b)?, index(c)?, index(d)?],
            rgb: face.colors.each_ref().map(|color| color.rgb),
        });
    }
    Ok((textured, colored))
}

/// Converts an archive sprite table into quad groups in selection order.
///
/// Record flag bits `0x01` and `0x02` select the flip; the remaining record
/// fields have no effect on sprite geometry.
pub(crate) fn sprite_groups(table: &SpriteTable) -> Vec<Vec<SpriteQuad>> {
    table
        .groups
        .iter()
        .map(|group| {
            group
                .sprites
                .iter()
                .map(|sprite| SpriteQuad {
                    page: sprite.texture_page,
                    position: sprite.origin,
                    size: [sprite.width, sprite.height],
                    uv: sprite.texture_origin,
                    uv_size: [sprite.width, sprite.height],
                    flip: match sprite.flip() {
                        SpriteFlip::None => Flip::None,
                        SpriteFlip::Horizontal => Flip::Horizontal,
                        SpriteFlip::Vertical => Flip::Vertical,
                        SpriteFlip::Both => Flip::Both,
                    },
                })
                .collect()
        })
        .collect()
}

/// Declares a white or gray textured triangle, or a vertex-colored triangle after `rgb`.
#[macro_export]
macro_rules! tri {
    ($a:literal, $b:literal, $c:literal; rgb $ca:tt, $cb:tt, $cc:tt) => {
        $crate::authoring::table::ColoredFace::Triangle {
            vertices: [$a, $b, $c],
            rgb: [$ca, $cb, $cc],
        }
    };
    ($a:literal, $b:literal, $c:literal; $ua:tt, $ub:tt, $uc:tt) => {
        $crate::authoring::table::TexturedFace::Triangle {
            vertices: [$a, $b, $c],
            uv: [$ua, $ub, $uc],
            brightness: 255,
        }
    };
    ($a:literal, $b:literal, $c:literal; $ua:tt, $ub:tt, $uc:tt; $brightness:literal) => {
        $crate::authoring::table::TexturedFace::Triangle {
            vertices: [$a, $b, $c],
            uv: [$ua, $ub, $uc],
            brightness: $brightness,
        }
    };
}

/// Declares a white or gray textured quad, or a vertex-colored quad after `rgb`.
#[macro_export]
macro_rules! quad {
    ($a:literal, $b:literal, $c:literal, $d:literal; rgb $ca:tt, $cb:tt, $cc:tt, $cd:tt) => {
        $crate::authoring::table::ColoredFace::Quad {
            vertices: [$a, $b, $c, $d],
            rgb: [$ca, $cb, $cc, $cd],
        }
    };
    ($a:literal, $b:literal, $c:literal, $d:literal; $ua:tt, $ub:tt, $uc:tt, $ud:tt) => {
        $crate::authoring::table::TexturedFace::Quad {
            vertices: [$a, $b, $c, $d],
            uv: [$ua, $ub, $uc, $ud],
            brightness: 255,
        }
    };
    ($a:literal, $b:literal, $c:literal, $d:literal; $ua:tt, $ub:tt, $uc:tt, $ud:tt; $brightness:literal) => {
        $crate::authoring::table::TexturedFace::Quad {
            vertices: [$a, $b, $c, $d],
            uv: [$ua, $ub, $uc, $ud],
            brightness: $brightness,
        }
    };
}

/// Declares an array of native positions written as `x y z` triples.
#[macro_export]
macro_rules! points {
    ($($x:literal $y:literal $z:literal),* $(,)?) => {
        [$([$x, $y, $z]),*]
    };
}

/// Declares a sprite quad with an optional flip and an optional texture rectangle size.
#[macro_export]
macro_rules! sprite {
    ($page:literal; $position:tt $size:tt; $uv:tt) => {
        $crate::authoring::table::SpriteQuad {
            page: $page,
            position: $position,
            size: $size,
            uv: $uv,
            uv_size: $size,
            flip: $crate::authoring::table::Flip::None,
        }
    };
    ($page:literal; $position:tt $size:tt; $uv:tt; $flip:ident) => {
        $crate::authoring::table::SpriteQuad {
            page: $page,
            position: $position,
            size: $size,
            uv: $uv,
            uv_size: $size,
            flip: $crate::authoring::table::Flip::$flip,
        }
    };
    ($page:literal; $position:tt $size:tt / $uv_size:tt; $uv:tt) => {
        $crate::authoring::table::SpriteQuad {
            page: $page,
            position: $position,
            size: $size,
            uv: $uv,
            uv_size: $uv_size,
            flip: $crate::authoring::table::Flip::None,
        }
    };
}

pub use crate::{points, quad, sprite, tri};
