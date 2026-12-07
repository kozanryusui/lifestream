//! Holds the draw lists that a tick leaves for the view.
//!
//! # Coordinate space
//!
//! Positions use world units relative to the course origin of the tick,
//! Y pointing down. Model transforms map model vertices to that space as
//! `rotation * vertex + translation`.

use bevy::math::{Mat3, Vec3};

/// Holds a ground segment to draw.
#[derive(Debug, Clone)]
pub(crate) struct GroundPiece {
    /// Segment index in the run's segment table.
    pub segment: usize,
    /// Vertex positions.
    pub positions: [[f32; 3]; 49],
    /// Vertex colors `0x00BBGGRR`.
    pub colors: [u32; 49],
    /// Checked surface colors `0x..BBGGRR`, or `None` for the snow surface.
    pub checker: Option<[u32; 2]>,
}

/// Names how a model draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ModelKind {
    /// Gouraud colors of the model (kind 0).
    Flat,
    /// Gouraud colors darkened by the view depth (kind 1).
    Lit,
    /// Textured triangles (kind 2); the parameter selects balloon colors.
    Textured,
    /// Translucent colors (kind 3): `false` the ghost, `true` the shadow
    /// drawn in front of the scene.
    Ghost(bool),
}

impl ModelKind {
    /// Returns the kind of a raw draw kind and parameter.
    pub(crate) fn from_raw(kind: u32, param: u32) -> Self {
        match kind {
            1 => Self::Lit,
            2 => Self::Textured,
            3 => Self::Ghost(param != 0),
            _ => Self::Flat,
        }
    }
}

/// Holds a model to draw.
#[derive(Debug, Clone)]
pub(crate) struct ModelDraw {
    /// TMD object id.
    pub object: u16,
    /// Draw kind.
    pub kind: ModelKind,
    /// Draw parameter: balloon palette and color in textured models.
    pub param: u32,
    /// Rotation and scale of the model.
    pub rotation: Mat3,
    /// Translation of the model.
    pub translation: Vec3,
}

/// Holds the snow spray sprite of a tick.
#[derive(Debug, Clone)]
pub(crate) struct Spray {
    /// Screen center in pixels of the 640 by 480 frame.
    pub center: [f32; 2],
    /// Half size in pixels: X, Y.
    pub half_size: [f32; 2],
    /// Gray level of the sprite color.
    pub gray: u8,
    /// Frame `0..=3`.
    pub frame: usize,
}

/// Holds the draw lists of a tick.
#[derive(Debug, Clone, Default)]
pub(crate) struct Frame {
    /// Ground segments.
    pub ground: Vec<GroundPiece>,
    /// Models: scenery, objects, rider parts, ghost and shadow.
    pub models: Vec<ModelDraw>,
    /// Snow spray.
    pub spray: Option<Spray>,
    /// Whether the scene draws: the sky and the 3D lists.
    pub scene: bool,
    /// Steps of the course walk that added their scenery.
    pub queued: usize,
}
