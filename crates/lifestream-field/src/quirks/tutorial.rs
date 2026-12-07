//! Field-specific tutorial resource selection lives here.

/// Resolves the resource and zero-based entry for a one-based tutorial operand.
/// Unmapped fields have no resource. The demonstration field always selects
/// entry zero; classroom operands are one-based.
pub fn resource(map: u16, operand: u8) -> Option<(&'static str, usize)> {
    match map {
        0x095 => Some((
            "ff7/data/field/mds7_w.tut",
            usize::from(operand.checked_sub(1)?),
        )),
        0x09a => Some(("ff7/data/field/mds7pb.tut", 0)),
        0x17a => Some((
            "ff7/data/field/junpb.tut",
            usize::from(operand.checked_sub(1)?),
        )),
        _ => None,
    }
}
