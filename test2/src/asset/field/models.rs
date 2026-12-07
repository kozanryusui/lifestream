//! Writes and reads `models.toml`, the model loader of field section 2.
//!
//! | Key | Value |
//! | --- | --- |
//! | `global_scale` | Unused global scale word; written only when not 512 |
//! | `model[].name` | Name that scripts use for the model |
//! | `model[].label` | Native model label, up to 255 bytes of UTF-8 |
//! | `model[].hrc` | Skeleton resource name in `char.lgp`, up to 8 ASCII bytes, case preserved |
//! | `model[].category` | `player` or `npc` |
//! | `model[].scale` | Raw Q4.12 scale, 0 to 9999; the game divides it by 4096 |
//! | `model[].ambient` | Ambient color floor, three channels 0 to 255 |
//! | `model[].light[]` | Exactly three directional lights: `color` (three channels) and `position` (model units) |
//! | `model[].animation[]` | Animations: `name` (resource name in `char.lgp`) and `speed_factor` |
//!
//! The list order is the native model order. The script compiler reads only
//! the model names; the asset compiler reads the whole file. A field has at
//! most [`MAX_MODELS`] models and a model at most [`MAX_ANIMATIONS`]
//! animations.

use crate::asset::reader::{parse, Reader};
use crate::project::CheckedFile;
use crate::source::SourceFile;

use lifestream_formats::common::geometry::VectorI16;
use lifestream_formats::fld::{
    AnimationName, ModelColor, ModelData, ModelLight, ModelSection, ModelType,
};
use std::fmt::Write;
use toml_edit::Table;

/// Global scale word of almost every stock field; `global_scale` is written only when it differs.
const DEFAULT_GLOBAL_SCALE: u16 = 512;

/// Most models of a field: the game keeps per-model state in 18-entry tables.
pub const MAX_MODELS: usize = 18;

/// Most animations of a model that stay inside its runtime model record.
pub const MAX_ANIMATIONS: usize = 63;

/// Returns `text` as a TOML basic string.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Returns the text of a color triplet.
fn color_text(color: &ModelColor) -> String {
    format!("[{}, {}, {}]", color.r, color.g, color.b)
}

/// Returns the text of `models.toml` for the model section and the script names of the models.
pub fn render(section: &ModelSection, names: &[String]) -> String {
    let mut out = String::from("schema_version = 1\n");
    if section.model_scale != DEFAULT_GLOBAL_SCALE {
        let _ = writeln!(out, "global_scale = {}", section.model_scale);
    }
    for (index, model) in section.models.iter().enumerate() {
        let name = names.get(index).map_or("", String::as_str);
        let _ = writeln!(out, "\n[[model]]");
        let _ = writeln!(out, "name = {}", quoted(name));
        let _ = writeln!(out, "label = {}", quoted(&model.name));
        let _ = writeln!(out, "hrc = {}", quoted(&model.hrc));
        let category = match model.model_type {
            ModelType::Player => "player",
            ModelType::Npc => "npc",
        };
        let _ = writeln!(out, "category = \"{category}\"");
        let _ = writeln!(out, "scale = {}", model.scale);
        let _ = writeln!(out, "ambient = {}", color_text(&model.ambient_color));
        for light in &model.lights {
            let p = &light.position;
            let _ = writeln!(out, "\n[[model.light]]");
            let _ = writeln!(out, "color = {}", color_text(&light.color));
            let _ = writeln!(out, "position = [{}, {}, {}]", p.x, p.y, p.z);
        }
        for animation in &model.animations {
            let _ = writeln!(out, "\n[[model.animation]]");
            let _ = writeln!(out, "name = {}", quoted(&animation.name));
            let _ = writeln!(out, "speed_factor = {}", animation.speed_factor);
        }
    }
    out
}

/// Returns a color triplet key of `table`.
fn read_color(reader: &mut Reader, table: &Table, key: &str) -> ModelColor {
    let [r, g, b] = reader.integers::<3>(table, key, 0, 255);
    ModelColor {
        r: r as u8,
        g: g as u8,
        b: b as u8,
    }
}

/// Returns the model section of `models.toml`.
pub fn read(source: &SourceFile) -> Result<ModelSection, CheckedFile> {
    let document = parse(source)?;
    let root = document.as_table();
    let mut reader = Reader::new();
    reader.integer(root, "schema_version", 1, 1);
    reader.known_keys(root, &["schema_version", "global_scale", "model"]);
    let model_scale = reader.optional_integer(
        root,
        "global_scale",
        0,
        0xffff,
        i64::from(DEFAULT_GLOBAL_SCALE),
    ) as u16;
    let mut models = Vec::new();
    for (index, table) in reader.tables(root, "model").into_iter().enumerate() {
        if index == MAX_MODELS {
            reader.capacity(
                None,
                table,
                format!("the game supports at most {MAX_MODELS} models"),
            );
        }
        reader.known_keys(
            table,
            &[
                "name",
                "label",
                "hrc",
                "category",
                "scale",
                "ambient",
                "light",
                "animation",
            ],
        );
        reader.string(table, "name");
        let label = reader.string(table, "label");
        if label.len() > 255 {
            reader.error(table.get("label"), table, "`label` has more than 255 bytes");
        }
        let hrc = reader.string(table, "hrc");
        if hrc.len() > 8 || !hrc.is_ascii() || hrc.contains('\0') {
            reader.error(
                table.get("hrc"),
                table,
                "`hrc` needs a name of at most 8 ASCII characters",
            );
        }
        let model_type = reader
            .choice(
                table,
                "category",
                &[("player", ModelType::Player), ("npc", ModelType::Npc)],
            )
            .unwrap_or(ModelType::Npc);
        let lights: Vec<ModelLight> = reader
            .tables(table, "light")
            .iter()
            .map(|light| {
                reader.known_keys(light, &["color", "position"]);
                let [x, y, z] = reader.integers::<3>(light, "position", -32768, 32767);
                ModelLight {
                    color: read_color(&mut reader, light, "color"),
                    position: VectorI16 {
                        x: x as i16,
                        y: y as i16,
                        z: z as i16,
                    },
                }
            })
            .collect();
        if lights.len() != 3 {
            reader.error(
                table.get("light"),
                table,
                "a model needs three `[[model.light]]` records",
            );
        }
        let records = reader.tables(table, "animation");
        if records.len() > MAX_ANIMATIONS {
            reader.capacity(
                table.get("animation"),
                table,
                format!("a model has at most {MAX_ANIMATIONS} animations"),
            );
        }
        let animations = records
            .iter()
            .map(|animation| {
                reader.known_keys(animation, &["name", "speed_factor"]);
                AnimationName {
                    name: reader.string(animation, "name"),
                    speed_factor: reader.integer(animation, "speed_factor", 0, 0xffff) as u16,
                }
            })
            .collect();
        models.push(ModelData {
            name: label,
            model_type,
            hrc,
            scale: reader.integer(table, "scale", 0, 9999) as u32,
            lights,
            ambient_color: read_color(&mut reader, table, "ambient"),
            animations,
        });
    }
    match reader.finish(source) {
        None => Ok(ModelSection {
            model_scale,
            models,
        }),
        Some(file) => Err(file),
    }
}
