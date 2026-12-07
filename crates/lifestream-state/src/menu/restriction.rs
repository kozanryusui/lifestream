//! Shared field-policy restrictions live here.
//!
//! Party commands, equipment transactions, and materia transactions consult
//! the same persistent field flag through this module.

use crate::{BankId, FF7Memory};

/// Selects the flashback restriction flag in persistent field memory.
const FLASHBACK_RESTRICTION_OFFSET: u8 = 0x6F;
/// Tests the flashback restriction flag.
const FLASHBACK_RESTRICTION_BIT: u8 = 0x01;

impl FF7Memory {
    /// Returns whether flashback restrictions apply to party actions.
    pub(crate) fn flashback_restriction_active(&self) -> bool {
        self.read_u8(&BankId::Bank3U8, FLASHBACK_RESTRICTION_OFFSET) & FLASHBACK_RESTRICTION_BIT
            != 0
    }
}
