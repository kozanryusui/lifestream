//! Field fade compatibility quirks live here.
//!
//! These predicates describe field-local fade cancellations that are not
//! encoded in FLD data. The fade receiver asks this module whether a
//! resolved field-layer request is overwritten to type `0`.

use lifestream_ui::fade::FadeRequest;

use lifestream_types::{FadeProfile, TimedFadeKind};

/// Field name for the Kalm flashback inn room.
const ELMINN_2: &str = "elminn_2";
/// Field name for the Icicle Inn house.
const ITHOS: &str = "ithos";
/// Field name for the Temple of the Ancients mural room.
const TIN_1: &str = "tin_1";

/// Returns whether a field fade request is replaced by a hardcoded clear.
///
/// Fields [`ELMINN_2`] and [`ITHOS`] cancel type `0x01` white fades.
/// Field [`TIN_1`] cancels type `0x02` near-white fades. In each case
/// the active fade type is replaced with `0` before rendering.
pub(crate) fn request_is_hardcoded_clear(field_name: &str, request: &FadeRequest) -> bool {
    let FadeProfile::Timed { kind, .. } = &request.profile else {
        return false;
    };

    matches!(
        (
            field_name,
            kind,
            request.color.r,
            request.color.g,
            request.color.b,
        ),
        (
            ELMINN_2 | ITHOS,
            &TimedFadeKind::ColorOverlayFadeIn,
            0xff,
            0xff,
            0xff,
        ) | (TIN_1, &TimedFadeKind::ColorOverlayFadeOut, 0xfa, 0xfa, 0xfa,)
    )
}
