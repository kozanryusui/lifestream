//! Declares DeSpell's compiled breakup polygons that no archive member supplies.
//!
//! The `effect_tables` utility writes this table from the 16-triangle and
//! 8-quad block and the two zero group words that follow it. Positions use
//! native XYZ in native model units; texture coordinates use texture-page pixels.

use lifestream_battle::authoring::table::{points, quad, tri, MeshTable};

/// Lists the breakup triangles and quads.
pub(super) static SHARDS: MeshTable = MeshTable {
    positions: &SHARDS_POSITIONS,
    textured: &[
        tri!(3, 9, 4; [125, 125], [64, 0], [0, 125]),
        tri!(0, 9, 3; [0, 0], [64, 125], [125, 0]),
        tri!(7, 9, 0; [125, 0], [0, 64], [125, 125]),
        tri!(4, 9, 7; [0, 125], [125, 64], [0, 0]),
        tri!(5, 8, 2; [125, 0], [0, 64], [125, 125]),
        tri!(6, 8, 5; [0, 125], [125, 64], [0, 0]),
        tri!(1, 8, 6; [0, 125], [61, 0], [125, 125]),
        tri!(2, 8, 1; [0, 0], [125, 64], [0, 125]),
        tri!(3, 4, 9; [125, 125], [0, 125], [64, 0]),
        tri!(0, 3, 9; [0, 0], [125, 0], [64, 125]),
        tri!(7, 0, 9; [125, 0], [125, 125], [0, 64]),
        tri!(4, 7, 9; [0, 125], [0, 0], [125, 64]),
        tri!(5, 2, 8; [125, 0], [125, 125], [0, 64]),
        tri!(6, 5, 8; [0, 125], [0, 0], [125, 64]),
        tri!(1, 6, 8; [0, 125], [125, 125], [61, 0]),
        tri!(2, 1, 8; [0, 0], [0, 125], [125, 64]),
        quad!(7, 0, 6, 1; [0, 125], [125, 125], [0, 0], [125, 0]),
        quad!(3, 4, 2, 5; [0, 125], [125, 125], [0, 0], [125, 0]),
        quad!(4, 7, 5, 6; [0, 125], [125, 125], [0, 0], [125, 0]),
        quad!(0, 3, 1, 2; [0, 125], [125, 125], [0, 0], [125, 0]),
        quad!(7, 6, 0, 1; [0, 125], [0, 0], [125, 125], [125, 0]),
        quad!(3, 2, 4, 5; [0, 125], [0, 0], [125, 125], [125, 0]),
        quad!(4, 5, 7, 6; [0, 125], [0, 0], [125, 125], [125, 0]),
        quad!(0, 1, 3, 2; [0, 125], [0, 0], [125, 125], [125, 0]),
    ],
    colored: &[],
};

/// Lists the native positions of [`SHARDS`].
pub(super) static SHARDS_POSITIONS: [[i16; 3]; 10] = points![
    -445 445 -445, -445 -445 -445, 445 -445 -445, 445 445 -445, 445 445 445, 445 -445 445,
    -445 -445 445, -445 445 445, 0 -1141 0, 0 1141 0,
];
