//! Loads jointed geometry for shard pools.
//!
//! The loader reads the joint meshes of a direct enemy container and keeps
//! their faces in native joint-local units with source colors and texture
//! controls. Shard pools pose the faces with an actor's model points when they
//! bind; the geometry itself stays immutable.

use crate::effect::recipe::JointAssetId;
use lifestream_app::vfs::VFS;

use anyhow::{ensure, Context, Result};
use lifestream_formats::battle::{DirectEnemy, LmdMesh};
use std::sync::Arc;

/// Declares jointed geometry loaded from a direct enemy container.
#[derive(Debug)]
pub struct JointSource {
    /// Script-local identity, unique among jointed geometry sources.
    pub asset: JointAssetId,
    /// Script-owned VFS path of the `ENEMYnnn.DAT` container.
    pub container: &'static str,
}

/// Supplies a face's surface in source units.
#[derive(Clone, Debug)]
pub(crate) enum JointSurface {
    /// Samples the pool texture; the gray byte modulates it, with 128 as the neutral value.
    Textured {
        /// Source U/V pairs in texture pixels, in corner order.
        uv: [[u8; 2]; 4],
        /// Source gray byte of every corner.
        gray: u8,
    },
    /// Draws vertex colors with Gouraud shading.
    Colored {
        /// Source RGB bytes in corner order.
        rgb: [[u8; 3]; 4],
    },
}

/// Supplies a face of a joint mesh in native joint-local units (Y down).
#[derive(Clone, Debug)]
pub(crate) struct JointFace {
    /// Source corners in corner order; triangles leave the fourth corner zero.
    pub corners: [[i16; 3]; 4],
    /// Source corner count, 3 or 4.
    pub count: usize,
    /// Source surface of the face.
    pub surface: JointSurface,
}

/// Supplies the faces of every joint in joint order.
///
/// Joint `j` follows the actor's model point `j + 1`. Faces of a joint keep the
/// order textured triangles, textured quads, colored triangles, colored quads.
#[derive(Debug)]
pub(crate) struct JointGeometry {
    /// Asset-owned faces per joint; joints without geometry hold no faces.
    pub joints: Vec<Vec<JointFace>>,
}

impl JointGeometry {
    /// Returns the total face count of every joint.
    pub fn faces(&self) -> usize {
        self.joints.iter().map(Vec::len).sum()
    }
}

/// Reads the joint meshes of a direct enemy container.
pub(super) fn load(vfs: &VFS, source: &JointSource) -> Result<Arc<JointGeometry>> {
    let container: DirectEnemy = vfs.get_parsed(source.container)?;
    let joints = container
        .joints
        .iter()
        .map(|mesh| mesh.as_ref().map_or_else(|| Ok(Vec::new()), faces))
        .collect::<Result<Vec<_>>>()?;
    let geometry = JointGeometry { joints };
    ensure!(geometry.faces() > 0, "jointed geometry has no faces");
    Ok(Arc::new(geometry))
}

/// Converts a joint mesh's faces in source group order.
fn faces(mesh: &LmdMesh) -> Result<Vec<JointFace>> {
    let corner = |index: &usize| -> Result<[i16; 3]> {
        mesh.vertices
            .get(*index)
            .cloned()
            .context("joint mesh vertex is absent")
    };
    let mut faces = Vec::new();
    for face in &mesh.textured_triangles {
        let [a, b, c] = &face.vertices;
        let [ua, ub, uc] = face.uv;
        faces.push(JointFace {
            corners: [corner(a)?, corner(b)?, corner(c)?, [0; 3]],
            count: 3,
            surface: JointSurface::Textured {
                uv: [ua, ub, uc, [0; 2]],
                gray: face.intensity,
            },
        });
    }
    for face in &mesh.textured_quads {
        let [a, b, c, d] = &face.vertices;
        faces.push(JointFace {
            corners: [corner(a)?, corner(b)?, corner(c)?, corner(d)?],
            count: 4,
            surface: JointSurface::Textured {
                uv: face.uv,
                gray: face.intensity,
            },
        });
    }
    for face in &mesh.triangles {
        let [a, b, c] = &face.vertices;
        let [ca, cb, cc] = &face.colors;
        faces.push(JointFace {
            corners: [corner(a)?, corner(b)?, corner(c)?, [0; 3]],
            count: 3,
            surface: JointSurface::Colored {
                rgb: [ca.rgb, cb.rgb, cc.rgb, [0; 3]],
            },
        });
    }
    for face in &mesh.quads {
        let [a, b, c, d] = &face.vertices;
        let [ca, cb, cc, cd] = &face.colors;
        faces.push(JointFace {
            corners: [corner(a)?, corner(b)?, corner(c)?, corner(d)?],
            count: 4,
            surface: JointSurface::Colored {
                rgb: [ca.rgb, cb.rgb, cc.rgb, cd.rgb],
            },
        });
    }
    Ok(faces)
}
