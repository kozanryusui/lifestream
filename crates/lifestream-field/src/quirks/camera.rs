//! Field camera compatibility values live here.

use bevy::prelude::*;

/// Returns the linear RGBA clear color used before field-scene drawing.
pub(crate) fn clear_color(field_name: &str) -> Color {
    if field_name == "qc" {
        Color::linear_rgba(0.09375, 0.047, 0.0, 1.0)
    } else {
        Color::BLACK
    }
}

/// Returns whether the field shows only the original `320x224` view at any window size.
///
/// Field `corel3` draws its burning-town fire as an overlay that covers only the
/// 320 columns of the original view; a wider window shows its hard left and
/// right edges over the plain background. Field `sky` (the Tiny Bronco in
/// flight) draws its plane only over those 320 columns, and its sky layer ends
/// at 352 columns. The sky layers of field `crater_1` (the crater wall) and
/// fields `fship_2`, `fship_23` and `fship_24` (the Highwind deck) do not cover a wider window, which
/// then shows black side areas. Field `zcoal_1` (the coal train) scrolls a
/// 352-column sky layer behind a 336-column main layer, so a wider window shows
/// gaps at the sides. Fields `whitebg3` (Cloud's mind), `fship_25` and
/// `fship_3` (the Highwind) show uncovered side areas in a wider window. Field
/// `onna_5` (the keyhole view) keeps the original view as well.
pub(crate) fn letterboxes_original_view(field_name: &str) -> bool {
    matches!(
        field_name,
        "corel3"
            | "sky"
            | "crater_1"
            | "fship_2"
            | "fship_23"
            | "fship_24"
            | "fship_25"
            | "fship_3"
            | "onna_5"
            | "whitebg3"
            | "zcoal_1"
    )
}
