//! Reads package integer fields and formats bounded byte previews.

/// Maximum bytes printed from the start of a package section or split member.
const PREVIEW_BYTE_COUNT: usize = 16;

/// Reads a little-endian 32-bit integer from a byte slice.
pub(super) fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let raw = bytes.get(offset..offset.checked_add(4)?)?;
    let raw = <[u8; 4]>::try_from(raw).ok()?;
    Some(u32::from_le_bytes(raw))
}

/// Formats the first bytes of a byte slice as hexadecimal text.
pub(super) fn format_preview(bytes: &[u8]) -> String {
    format_preview_limited(bytes, PREVIEW_BYTE_COUNT)
}

/// Formats the first requested bytes of a byte slice as hexadecimal text.
pub(super) fn format_preview_limited(bytes: &[u8], byte_count: usize) -> String {
    bytes
        .iter()
        .take(byte_count)
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}
