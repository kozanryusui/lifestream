//! Retains encoded kernel text for runtime substitution and message presentation.
//!
//! Required-resource loading projects text sections before parser inputs are
//! dropped. Message expansion reads these immutable entries; scene state owns
//! actor names and substituted values.

use lifestream_formats::{common::text::Character, Kernel2, KERNEL2_SECTION_COUNT};
use std::array;

/// Supplies kernel text entries throughout gameplay after required-resource loading.
pub struct KernelText {
    /// Kernel-owned encoded entries indexed by section and entry identity.
    ///
    /// Section identities range from 0 through 17; entry counts depend on the section.
    pub sections: [Vec<Vec<Character>>; KERNEL2_SECTION_COUNT],
}

impl KernelText {
    /// Projects kernel text into the encoded character sequences consumed at runtime.
    pub fn new(text: &Kernel2) -> Self {
        Self {
            sections: array::from_fn(|index| {
                text.section(index)
                    .unwrap_or_default()
                    .into_iter()
                    .map(<[Character]>::to_vec)
                    .collect()
            }),
        }
    }
}
