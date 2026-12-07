//! Decodes event-key families without assigning runtime entity ownership.

/// Classifies a world event key while preserving unclassified encodings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldEventKey {
    /// Keys 0x0000..=0x00ff identify system-family events.
    System {
        /// Event number supplied by the resource.
        event: u8,
    },
    /// Keys 0x4000..=0x7fff identify model-family events.
    Model {
        /// Six-bit model identity encoded by the directory, in 0..=63.
        model: u8,
        /// Event number within the model's event family.
        event: u8,
    },
    /// Keys 0x8000..=0xbfff identify mesh-family events.
    Mesh {
        /// Ten-bit mesh index before runtime spatial interpretation, in 0..=1023.
        mesh: u16,
        /// Four-bit event selector including the encoded bank contribution.
        event: u8,
    },
    /// Other key values retain their encoding without an inferred meaning.
    Unclassified {
        /// Original directory key word.
        raw: u16,
    },
}

impl From<u16> for WorldEventKey {
    /// Decodes the key masks used by the event dispatchers.
    fn from(raw: u16) -> Self {
        match raw {
            0x0000..=0x00ff => Self::System { event: raw as u8 },
            0x4000..=0x7fff => Self::Model {
                model: ((raw >> 8) & 0x3f) as u8,
                event: (raw & 0xff) as u8,
            },
            0x8000..=0xbfff => Self::Mesh {
                mesh: (raw >> 4) & 0x3ff,
                event: (raw & 0xf) as u8,
            },
            _ => Self::Unclassified { raw },
        }
    }
}

impl From<&WorldEventKey> for u16 {
    /// Encodes a world event identity for directory lookup.
    fn from(key: &WorldEventKey) -> Self {
        match key {
            WorldEventKey::System { event } => u16::from(*event),
            WorldEventKey::Model { model, event } => {
                (u16::from(*model | 0x40) << 8) | u16::from(*event)
            }
            WorldEventKey::Mesh { mesh, event } => 0x8000 | (*mesh << 4) | u16::from(*event),
            WorldEventKey::Unclassified { raw } => *raw,
        }
    }
}
