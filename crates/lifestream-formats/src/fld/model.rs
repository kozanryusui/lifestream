//! Field model section parsing for FF7 field files.
//!
//! The model section lists all 3D character models placed in a field. Each
//! [`ModelData`] entry contains:
//!
//! - A model name and [`ModelType`] (player or NPC)
//! - The base name of an [`HRC`](crate::HRC) skeleton file
//! - A decimal-text per-model scale value consumed as a raw Q4.12 factor
//! - Three directional lights with color and position
//! - An ambient color floor used by field-model lighting
//! - An animation list referencing `.a` files by name
//!
//! The section also stores a global `model_scale` value. The PC field runtime
//! does not use that global value when constructing field models.
//!
//! Field models are animated at a fixed rate defined by [`MODEL_FPS`] (30 FPS).
//!
//! The section reads and writes without loss. Counts and name lengths derive
//! from the lists and strings. Reading rejects data that the writer cannot
//! reproduce: invalid UTF-8 names, HRC names with bytes after the NUL suffix,
//! and scale texts that are not the shortest decimal form.
//!
use super::{fixed_text_from_bytes, fixed_text_to_bytes};
use binrw::{binrw, BinRead, BinWrite};

use crate::common::geometry::VectorI16;

/// Field models are animated at 30 FPS.
pub const MODEL_FPS: f32 = 30.0;

#[binrw]
#[derive(Debug)]
#[brw(magic(0u16))]
/// Model section of a field file: the global scale and the model entries.
pub struct ModelSection {
    #[br(temp)]
    #[bw(try_calc = u16::try_from(models.len()))]
    model_count: u16,
    /// Global field-model scale value preserved from the model section.
    ///
    /// The PC field runtime does not use this value during model construction.
    pub model_scale: u16,
    #[br(count = model_count as usize)]
    /// Model entries.
    pub models: Vec<ModelData>,
}

#[binrw]
#[derive(Debug, Clone)]
/// Field model metadata and animation references.
pub struct ModelData {
    #[br(temp)]
    #[bw(try_calc = u16::try_from(name.len()))]
    name_length: u16,
    #[br(count = name_length as usize, try_map = String::from_utf8)]
    #[bw(map = |name: &String| name.as_bytes().to_vec())]
    /// Model label in UTF-8, written with its stored spelling.
    pub name: String,
    /// Model type classification.
    pub model_type: ModelType,
    #[br(try_map = |bytes: [u8; 8]| fixed_text_from_bytes(&bytes))]
    #[bw(try_map = |hrc: &String| fixed_text_to_bytes::<8>(hrc))]
    /// HRC skeleton file name of at most 8 ASCII bytes, case preserved.
    pub hrc: String,
    #[br(try_map = |bytes: [u8; 4]| scale_from_text(&bytes))]
    #[bw(try_map = |scale: &u32| fixed_text_to_bytes::<4>(&scale.to_string()))]
    /// Raw per-model Q4.12 scale encoded by four decimal-text bytes, at most `9999`.
    ///
    /// The field runtime divides this value by `4096.0` before applying its
    /// field-model unit conversion.
    pub scale: u32,
    #[br(temp)]
    #[bw(try_calc = u16::try_from(animations.len()))]
    animation_count: u16,
    #[br(count = 3)]
    #[bw(assert(lights.len() == 3, "a field model has exactly 3 lights"))]
    /// Model light definitions; always 3 entries.
    pub lights: Vec<ModelLight>,
    /// Ambient RGB floor for model lighting.
    pub ambient_color: ModelColor,
    #[br(count = animation_count as usize)]
    /// Animation name list.
    pub animations: Vec<AnimationName>,
}

#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
/// Model light definition with color and position.
pub struct ModelLight {
    /// Light color.
    pub color: ModelColor,
    /// Light position in model space.
    pub position: VectorI16,
}

#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
/// RGB color triplet for model lighting.
pub struct ModelColor {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
#[brw(repr = u16)]
/// Model category used by field logic.
pub enum ModelType {
    /// Player-controlled model.
    Player = 0,
    /// Non-player character model.
    Npc = 1,
}

#[binrw]
#[derive(Debug, Clone)]
/// Animation name entry for a model.
pub struct AnimationName {
    #[br(temp)]
    #[bw(try_calc = u16::try_from(name.len()))]
    name_length: u16,
    #[br(count = name_length as usize, try_map = String::from_utf8)]
    #[bw(map = |name: &String| name.as_bytes().to_vec())]
    /// Animation resource name in UTF-8, written with its stored spelling.
    pub name: String,
    /// Per-animation speed factor applied when it and the script speed operand exceed `1`.
    pub speed_factor: u16,
}

/// Reads a decimal scale text and rejects texts that differ from the shortest form.
fn scale_from_text(bytes: &[u8; 4]) -> Result<u32, String> {
    let text = fixed_text_from_bytes(bytes)?;
    let scale: u32 = text
        .parse()
        .map_err(|_| format!("model scale text `{text}` is not a decimal number"))?;
    if scale.to_string() != text {
        return Err(format!(
            "model scale text `{text}` is not in the shortest form"
        ));
    }
    Ok(scale)
}
