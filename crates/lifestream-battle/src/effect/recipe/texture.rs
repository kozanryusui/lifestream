//! Defines effect texture identities and ribbon UV patterns.
//!
//! Asset declarations own texture identities. Operations reference those identities
//! and static pixel coordinates. Runtime binding normalizes UVs using the loaded
//! image dimensions before geometry controllers retain their samples.

/// Identifies a texture in an effect's asset declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextureAssetId(
    /// Definition-owned texture identity resolved before invocation.
    pub usize,
);

/// Selects complete images or static ribbon texture patterns.
#[derive(Clone, Debug)]
pub enum TextureFrames {
    /// Maps the full normalized texture rectangle onto every ribbon segment.
    Full,
    /// Selects pixel-space patterns independently when segments are created.
    Quads(
        /// Definition-owned U/V pixels in start-left, start-right, end-left, end-right order.
        ///
        /// The list contains 1 through 256 patterns, and every pixel lies inside the image.
        &'static [[[u16; 2]; 4]],
    ),
}
