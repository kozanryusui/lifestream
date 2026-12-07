//! Identifies modifiers selected by cleared action flag bits.
//!
//! Action definitions retain these values for resource, accuracy, resistance
//! and recipient policies. Unknown and unused selections remain explicit.

use binrw::BinRead;

/// Selects a modifier enabled by clearing its corresponding action flag bit.
#[derive(BinRead, Clone, Copy, Debug, PartialEq, Eq)]
#[br(repr = u8)]
pub enum Modifier {
    /// Bit 0 selects MP as the affected resource.
    MPDamage = 0,
    /// Bit 1 has unknown behavior.
    Unknown0 = 1,
    /// Bit 2 permits Darkness to affect physical accuracy.
    AffectedByDarkness = 2,
    /// Bit 3 is unused in the original records.
    Unused3 = 3,
    /// Bit 4 drains the resource affected by damage.
    Drain = 4,
    /// Bit 5 selects HP and MP draining behavior.
    DrainHPMP = 5,
    /// Bit 6 has unknown behavior used by Blade Beam.
    Unknown6 = 6,
    /// Bit 7 disables element and status resistance processing.
    IgnoreStatusEffectDefense = 7,
    /// Bit 8 restricts ordinary application to dead recipients.
    OnlyOnDeadTargets = 8,
    /// Bit 9 enables reflection.
    Reflectable = 9,
    /// Bit 10 disables recipient defense in amount calculation.
    IgnoreDefense = 10,
    /// Bit 11 retains a dead selected recipient instead of retargeting.
    DontRetargetIfDead = 11,
    /// Bit 12 has unknown behavior.
    Unknown12 = 12,
    /// Bit 13 forces a critical physical amount.
    AlwaysCriticalHit = 13,
}
