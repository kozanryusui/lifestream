//! Internal helpers for script-authored ratio values.

use log::warn;

/// Encoding used by a script-authored ratio value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RatioEncoding {
    /// Interpret `raw` as a divisor with configurable numerator.
    Reciprocal { numerator: u16 },
    /// Interpret `raw` as a numerator over a fixed denominator.
    Nths { denominator: u16 },
}

/// Script-authored ratio that preserves raw FF7 opcode values until a
/// dispatcher resolves them into host-facing `f32` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ratio {
    raw: u16,
    encoding: RatioEncoding,
}

impl Ratio {
    /// Build a reciprocal ratio (`numerator / raw`).
    pub const fn from_reciprocal(raw: u16, numerator: u16) -> Self {
        Self {
            raw,
            encoding: RatioEncoding::Reciprocal { numerator },
        }
    }

    /// Build an Nths ratio (`raw / denominator`).
    pub const fn from_nths(raw: u16, denominator: u16) -> Self {
        Self {
            raw,
            encoding: RatioEncoding::Nths { denominator },
        }
    }

    /// Convert this ratio to an host-usable scalar.
    pub fn as_f32(&self) -> f32 {
        match self.encoding {
            RatioEncoding::Reciprocal { numerator } => {
                let safe_divisor = if self.raw == 0 {
                    warn!("Ratio reciprocal divisor is 0; using 1");
                    1
                } else {
                    self.raw
                };
                let safe_numerator = if numerator == 0 {
                    warn!("Ratio reciprocal numerator is 0; using 1");
                    1
                } else {
                    numerator
                };
                f32::from(safe_numerator) / f32::from(safe_divisor)
            }
            RatioEncoding::Nths { denominator } => {
                let safe_denominator = if denominator == 0 {
                    warn!("Ratio denominator is 0; using 1");
                    1
                } else {
                    denominator
                };
                f32::from(self.raw) / f32::from(safe_denominator)
            }
        }
    }
}
