//! Hardcoded field-model scale fallbacks live here.

/// Resolves a per-model scale in raw Q4.12 model-scale units.
pub fn raw_model_scale(field_name: &str, parsed_scale: u32) -> u32 {
    if parsed_scale <= 0x1000 {
        return parsed_scale;
    }

    match field_name {
        "rootmap" => 0x1400,
        "bugin1b" => 0x1000,
        _ => parsed_scale,
    }
}
