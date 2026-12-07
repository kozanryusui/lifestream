//! Normalizes status controls and captivity selections in action definitions.
//!
//! Record projection selects addition, removal or toggling and expands the
//! probability scale. Captivity retains its global mode separately from ordinary
//! status lists; runtime preparation supplies its probability behavior.

use crate::StatusEffect;

/// Selects the operation applied to requested combat statuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusOperation {
    /// Adds requested statuses that pass recipient defenses.
    Add,
    /// Removes requested statuses.
    Remove,
    /// Toggles requested statuses.
    Toggle,
}

/// Retains the status operation requested by an action definition.
#[derive(Clone, Debug)]
pub enum StatusDefinition {
    /// Requests no status change.
    None,
    /// Requests ordinary statuses with a definition-supplied probability threshold.
    Change {
        /// Record-selected mutation applied after status probability succeeds.
        operation: StatusOperation,
        /// Record-selected status identities in ascending status-bit order.
        effects: Vec<StatusEffect>,
        /// Record threshold in percentile units, from zero through 252; 252 bypasses the roll.
        threshold: u8,
    },
    /// Adds Imprisoned and selects its battle-wide control mode.
    ///
    /// The addition uses the ordinary status probability; the record's other status
    /// bits only encode the mode.
    Captivity {
        /// Record mode from zero through three, the low two bits of the status mask.
        mode: u8,
        /// Record threshold in percentile units, from zero through 252; 252 bypasses the roll.
        threshold: u8,
    },
}

impl StatusDefinition {
    /// Expands packed controls and checks captivity in status-bit-ordered effects.
    pub(crate) fn from_parts(control: u8, effects: &[StatusEffect]) -> Self {
        let operation = match control >> 6 {
            0 => StatusOperation::Add,
            1 => StatusOperation::Remove,
            2 => StatusOperation::Toggle,
            _ => return Self::None,
        };
        let mut mask = 0u32;
        for effect in effects {
            let bit = *effect as u8;
            if bit < 32 {
                mask |= 1u32 << bit;
            }
        }
        // The low-six-bit threshold expands by four: 0x3f * 4 = 252.
        let threshold = (control & 0x3f) * 4;
        if mask & 0x80000000 != 0 {
            return Self::Captivity {
                mode: (mask & 3) as u8,
                threshold,
            };
        }
        Self::Change {
            operation,
            effects: effects.to_vec(),
            threshold,
        }
    }
}
