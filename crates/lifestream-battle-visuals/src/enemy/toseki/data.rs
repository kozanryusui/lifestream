//! Declares Rock Toss's stone, a compiled mesh that no archive member supplies.
//!
//! The `effect_tables` utility writes [`STONE`] from the executable's
//! twelve-corner, twenty-triangle block and its three empty groups. The
//! fracture draws each triangle as its own mesh, so [`FACES`] splits the
//! table into single-triangle tables over the shared [`STONE_POSITIONS`].
//! Positions use native XYZ in native model units; texture coordinates use
//! texture pixels.

use lifestream_battle::authoring::table::{points, tri, MeshTable};

/// Lists the thrown stone's twelve corners and twenty textured triangles.
pub(super) static STONE: MeshTable = MeshTable {
    positions: &STONE_POSITIONS,
    textured: &[
        tri!(11, 9, 10; [61, 126], [65, 55], [126, 77]),
        tri!(11, 8, 9; [61, 126], [0, 56], [65, 55]),
        tri!(11, 7, 8; [62, 126], [104, 80], [27, 62]),
        tri!(11, 6, 7; [75, 0], [66, 55], [0, 24]),
        tri!(11, 10, 6; [75, 0], [126, 56], [66, 55]),
        tri!(5, 1, 10; [32, 103], [111, 90], [73, 126]),
        tri!(5, 10, 9; [105, 2], [126, 77], [65, 55]),
        tri!(4, 5, 9; [66, 76], [0, 59], [25, 126]),
        tri!(4, 9, 8; [66, 76], [25, 126], [105, 109]),
        tri!(3, 4, 8; [126, 36], [66, 76], [105, 109]),
        tri!(3, 8, 7; [72, 0], [27, 62], [104, 80]),
        tri!(2, 3, 7; [126, 23], [72, 0], [104, 80]),
        tri!(2, 7, 6; [8, 88], [0, 24], [66, 55]),
        tri!(1, 2, 6; [81, 126], [8, 88], [66, 55]),
        tri!(1, 6, 10; [81, 126], [66, 55], [126, 56]),
        tri!(0, 1, 5; [70, 44], [111, 90], [32, 103]),
        tri!(0, 5, 4; [61, 0], [0, 59], [66, 76]),
        tri!(0, 4, 3; [61, 0], [66, 76], [126, 36]),
        tri!(0, 3, 2; [70, 44], [65, 0], [126, 31]),
        tri!(0, 2, 1; [70, 44], [126, 31], [111, 90]),
    ],
    colored: &[],
};

/// Lists the native positions of [`STONE`].
pub(super) static STONE_POSITIONS: [[i16; 3]; 12] = points![
    0 -312 -27, 0 -181 -225, 212 -111 -69, 131 -188 145, -131 -111 180, -212 -111 -69, 131 61 -180,
    212 111 69, 0 46 209, -212 111 69, -131 111 -180, 0 268 -5,
];

/// Lists each triangle of [`STONE`] as its own table, in face order.
pub(super) static FACES: [MeshTable; 20] = [
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(11, 9, 10; [61, 126], [65, 55], [126, 77])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(11, 8, 9; [61, 126], [0, 56], [65, 55])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(11, 7, 8; [62, 126], [104, 80], [27, 62])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(11, 6, 7; [75, 0], [66, 55], [0, 24])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(11, 10, 6; [75, 0], [126, 56], [66, 55])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(5, 1, 10; [32, 103], [111, 90], [73, 126])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(5, 10, 9; [105, 2], [126, 77], [65, 55])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(4, 5, 9; [66, 76], [0, 59], [25, 126])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(4, 9, 8; [66, 76], [25, 126], [105, 109])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(3, 4, 8; [126, 36], [66, 76], [105, 109])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(3, 8, 7; [72, 0], [27, 62], [104, 80])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(2, 3, 7; [126, 23], [72, 0], [104, 80])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(2, 7, 6; [8, 88], [0, 24], [66, 55])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(1, 2, 6; [81, 126], [8, 88], [66, 55])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(1, 6, 10; [81, 126], [66, 55], [126, 56])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(0, 1, 5; [70, 44], [111, 90], [32, 103])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(0, 5, 4; [61, 0], [0, 59], [66, 76])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(0, 4, 3; [61, 0], [66, 76], [126, 36])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(0, 3, 2; [70, 44], [65, 0], [126, 31])],
        colored: &[],
    },
    MeshTable {
        positions: &STONE_POSITIONS,
        textured: &[tri!(0, 2, 1; [70, 44], [126, 31], [111, 90])],
        colored: &[],
    },
];
