//! Writes and reads sprite tables: a `<name>.s.sprites` text table per `.s` member.
//!
//! ```text
//! sprites 1
//! group
//! s -8 -8 0 0 44 0x7908 16 16 16 16 unknown_8
//! ```
//!
//! | Record | Value |
//! | --- | --- |
//! | `sprites 1` | Header |
//! | `version 0xnn` | Table version, `0x10` or `0x20`; default `0x20` |
//! | `header_word n` | Header word that no loader reads; default 0 |
//! | `group [word]` | Starts a group; the group word that no loader reads defaults to 0 |
//! | `s x y u v page palette width uv_width height uv_height [flag...]` | Sprite: origin in sprite-plane units (positive Y down), texture origin in pixels, texture-page key, packed palette location, geometry size, the alternate UV size that `separate_uv_size` selects, and the names of the set flag bits |
//!
//! | Flag | Bit | Effect |
//! | --- | --- | --- |
//! | `mirror_x` | 0 | Mirrors the image horizontally |
//! | `mirror_y` | 1 | Mirrors the image vertically |
//! | `unknown_2` to `unknown_8` | 2 to 8 | Unknown |
//! | `separate_uv_size` | 9 | The texture area is `uv_width` by `uv_height` |
//! | `unknown_10` to `unknown_31` | 10 to 31 | Unknown |
//!
//! Counts derive from the records.

use crate::asset::named::Bits;
use crate::asset::reader::{parse_number, records};
use crate::diagnostic::{Code, Diagnostic};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use lifestream_formats::battle::{SpriteGroup, SpriteRecord, SpriteTable, SpriteVersion};
use std::fmt::Write;

/// Header line of the file.
const HEADER: &str = "sprites 1";

/// Sprite flags.
const FLAGS: Bits = Bits {
    names: &[
        "mirror_x",
        "mirror_y",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        "separate_uv_size",
    ],
    width: 32,
};

/// Returns the text of a sprite table.
pub fn render(table: &SpriteTable) -> String {
    let mut out = format!("{HEADER}\n");
    if table.version == SpriteVersion::V10 {
        let _ = writeln!(out, "version 0x10");
    }
    if table.reserved != 0 {
        let _ = writeln!(out, "header_word {}", table.reserved);
    }
    for group in &table.groups {
        match group.reserved {
            0 => out.push_str("group\n"),
            word => {
                let _ = writeln!(out, "group {word}");
            }
        }
        for s in &group.sprites {
            let [x, y] = s.origin;
            let [u, v] = s.texture_origin;
            let _ = write!(
                out,
                "s {x} {y} {u} {v} {} {:#06x} {} {} {} {}",
                s.texture_page,
                s.palette as u16,
                s.width,
                s.texture_width,
                s.height,
                s.texture_height
            );
            for name in FLAGS.set_names(s.flags) {
                let _ = write!(out, " {name}");
            }
            out.push('\n');
        }
    }
    out
}

/// Returns the sprite table of a `.sprites` file.
pub fn read(source: &SourceFile) -> Result<SpriteTable, CheckedFile> {
    let (lines, mut diagnostics) = records(source, HEADER);
    let mut table = SpriteTable {
        version: SpriteVersion::V20,
        reserved: 0,
        groups: Vec::new(),
    };
    for (span, tokens) in lines {
        let fits = match tokens.as_slice() {
            ["version", "0x20"] => true,
            ["version", "0x10"] => {
                table.version = SpriteVersion::V10;
                true
            }
            ["header_word", word] => parse_number(word)
                .map(|word| table.reserved = word)
                .is_some(),
            ["group"] => {
                table.groups.push(SpriteGroup {
                    reserved: 0,
                    sprites: Vec::new(),
                });
                true
            }
            ["group", word] => match parse_number(word) {
                Some(word) => {
                    table.groups.push(SpriteGroup {
                        reserved: word,
                        sprites: Vec::new(),
                    });
                    true
                }
                None => false,
            },
            ["s", x, y, u, v, page, palette, width, uv_width, height, uv_height, flags @ ..] => {
                let sprite = (|| {
                    Some(SpriteRecord {
                        flags: flags.iter().try_fold(0, |value, name| {
                            FLAGS.bit(name).map(|bit| value | 1 << bit)
                        })?,
                        origin: [parse_number(x)?, parse_number(y)?],
                        texture_origin: [parse_number(u)?, parse_number(v)?],
                        texture_page: parse_number(page)?,
                        palette: parse_number::<u16>(palette)? as i16,
                        width: parse_number(width)?,
                        texture_width: parse_number(uv_width)?,
                        height: parse_number(height)?,
                        texture_height: parse_number(uv_height)?,
                    })
                })();
                match (sprite, table.groups.last_mut()) {
                    (Some(sprite), Some(group)) => {
                        group.sprites.push(sprite);
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        };
        if !fits {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!("`{}` is not a valid sprite record", tokens.join(" ")),
            ));
        }
    }
    match diagnostics.is_empty() {
        true => Ok(table),
        false => Err(CheckedFile {
            source: SourceFile::new(source.path.clone(), source.text.clone()),
            diagnostics,
        }),
    }
}
