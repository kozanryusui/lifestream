//! Declares the avalanche field of Avalanche, a compiled mesh that no archive member supplies.
//!
//! The `effect_tables` utility writes the executable's twenty-corner,
//! thirty-six-triangle block and its three empty groups. The fracture moves
//! and fades each triangle on its own, so [`FACES`] holds every triangle as
//! its own table over the shared [`POSITIONS`], in face order. Positions use
//! native XYZ in native model units; texture coordinates use texture pixels.

use lifestream_battle::authoring::table::{points, tri, MeshTable};

/// Lists each triangle of the avalanche field as its own table, in face order.
pub(super) static FACES: [MeshTable; 36] = [
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(19, 0, 14; [33, 152], [94, 101], [92, 151])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(11, 4, 3; [154, 96], [88, 189], [89, 93])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(13, 5, 0; [97, 36], [189, 102], [94, 101])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(9, 2, 1; [93, 155], [0, 87], [96, 89])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(4, 18, 3; [88, 189], [39, 96], [89, 93])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(12, 0, 4; [30, 36], [94, 101], [0, 102])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(8, 1, 5; [160, 153], [96, 89], [189, 87])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(10, 3, 2; [154, 31], [89, 93], [88, 0])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(5, 14, 0; [189, 102], [92, 151], [94, 101])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(1, 15, 5; [96, 89], [160, 38], [189, 87])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(2, 16, 1; [0, 87], [91, 39], [96, 89])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(3, 17, 2; [89, 93], [38, 31], [88, 0])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(0, 19, 4; [94, 101], [33, 152], [0, 102])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(18, 19, 7; [39, 96], [38, 158], [0, 96])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(18, 17, 3; [39, 96], [38, 31], [89, 93])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(17, 16, 2; [27, 38], [91, 39], [0, 87])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(16, 15, 1; [91, 39], [160, 38], [96, 89])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(15, 14, 5; [163, 152], [92, 151], [189, 102])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(10, 11, 3; [154, 31], [154, 96], [89, 93])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(10, 9, 6; [27, 153], [93, 155], [93, 190])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(8, 9, 1; [160, 153], [93, 155], [96, 89])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(8, 13, 6; [158, 36], [97, 36], [94, 0])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(12, 13, 0; [30, 36], [97, 36], [94, 101])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(12, 11, 6; [154, 162], [154, 96], [190, 96])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(18, 4, 19; [39, 96], [88, 189], [38, 158])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(11, 10, 6; [154, 96], [154, 31], [190, 96])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(2, 9, 10; [0, 87], [93, 155], [27, 153])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(9, 8, 6; [93, 155], [160, 153], [93, 190])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(5, 13, 8; [189, 102], [97, 36], [158, 36])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(13, 12, 6; [97, 36], [30, 36], [94, 0])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(19, 14, 7; [33, 152], [92, 151], [94, 190])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(11, 12, 4; [154, 96], [154, 162], [88, 189])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(17, 18, 7; [38, 31], [39, 96], [0, 96])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(16, 17, 7; [91, 39], [27, 38], [93, 0])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(15, 16, 7; [160, 38], [91, 39], [93, 0])],
        colored: &[],
    },
    MeshTable {
        positions: &POSITIONS,
        textured: &[tri!(14, 15, 7; [92, 151], [163, 152], [94, 190])],
        colored: &[],
    },
];

/// Lists the native positions of the avalanche field.
pub(super) static POSITIONS: [[i16; 3]; 20] = points![
    184 0 -459, 296 0 377, -181 0 452, -482 0 67, -300 0 -382, 484 0 -55, 0 -753 0, 0 628 0,
    328 -481 -55, 207 -481 277, -135 -481 306, -332 -481 39, -199 -481 -272, 131 -481 -296,
    113 356 -315, 346 356 -37, 195 356 268, -131 356 308, -335 356 36, -189 356 -259,
];
