//! Hardcoded behavior for field `"mtcrl_3"` lives here.
//!
//! Field `0x1CD` clears every KAWAI sub-object visibility entry before
//! applying each `KAWAI/0A` mask payload. The FLD model and script data do not
//! encode this inverted mask baseline.

/// Field name that owns the KAWAI sub-object mask baseline override.
pub const FIELD_NAME: &str = "mtcrl_3";

/// Returns whether `KAWAI/0A` starts from hidden sub-objects on this field.
///
/// Field `0x1CD` zeroes all visibility entries before applying the mask
/// payload, so only entries named by the payload can become visible.
pub fn subobject_mask_starts_hidden(field_name: &str) -> bool {
    field_name == FIELD_NAME
}
