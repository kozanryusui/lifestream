//! Shared geometry primitives used across FF7 format parsers.
//!
//! These types derive `BinRead`, and the field file types also `BinWrite`, so
//! they can be embedded directly in binary format structs. All values remain in their serialized coordinate
//! spaces.
//!
//! # Type overview
//!
//! | Type | Size | Used by |
//! |------|------|---------|
//! | [`Coordinate`] | 8 B (2 x f32) | UV coordinates in `.p` files |
//! | [`VectorF32`] | 12 B (3 x f32) | Vertex positions/normals in `.p`, translations in `.a` |
//! | [`RotationF32`] | 12 B (3 x f32) | Euler rotations in `.a` animation frames |
//! | [`VectorI16`] | 6 B (3 x i16) | Camera axes, trigger lines, enemy positions |
//! | [`VectorI16Aligned`] | 8 B (3 x i16 + unused u16) | Walkmesh triangle vertices |
//! | [`VectorI32`] | 12 B (3 x i32) | Field camera positions and movie camera positions |
//! | [`TriangleI16`] | 24 B (3 x `VectorI16Aligned`) | Walkmesh sector triangles |
use binrw::{BinRead, BinWrite};

/// A 2D coordinate stored as 32-bit floats.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct Coordinate {
    /// Horizontal component in file units.
    pub x: f32,
    /// Vertical component in file units.
    pub y: f32,
}

/// A 3D vector stored as 32-bit floats.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct VectorF32 {
    /// X axis component in file units.
    pub x: f32,
    /// Y axis component in file units.
    pub y: f32,
    /// Z axis component in file units.
    pub z: f32,
}

/// A 3D rotation stored as three 32-bit float Euler angles.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct RotationF32 {
    /// First Euler angle component.
    pub a: f32,
    /// Second Euler angle component.
    pub b: f32,
    /// Third Euler angle component.
    pub c: f32,
}

/// A 3D vector stored as 16-bit signed integers.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct VectorI16 {
    /// X axis component in file units.
    pub x: i16,
    /// Y axis component in file units.
    pub y: i16,
    /// Z axis component in file units.
    pub z: i16,
}

/// A 3D vector stored as 16-bit signed integers followed by an unused word.
#[derive(BinRead, BinWrite, Debug, Clone, Copy)]
pub struct VectorI16Aligned {
    /// X axis component in file units.
    pub x: i16,
    /// Y axis component in file units.
    pub y: i16,
    /// Z axis component in file units.
    pub z: i16,
    /// Unused word after the components.
    ///
    /// The PC field walkmesh code does not read it. Stock field walkmeshes
    /// store the Z word of the triangle's first vertex.
    pub unused: u16,
}

/// A 3D vector stored as 32-bit signed integers.
#[derive(BinRead, BinWrite, Debug, Clone, Copy, Default)]
pub struct VectorI32 {
    /// X axis component in file units.
    pub x: i32,
    /// Y axis component in file units.
    pub y: i32,
    /// Z axis component in file units.
    pub z: i32,
}

/// A triangle represented by three aligned 16-bit vertices.
#[derive(BinRead, BinWrite, Debug, Clone)]
pub struct TriangleI16 {
    /// The triangle vertex positions in file space.
    pub vertices: [VectorI16Aligned; 3],
}
