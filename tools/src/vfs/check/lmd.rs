//! Inspects loose battle geometry and paired sky displacement resources.
//!
//! The compatibility scanner selects LMD names. Geometry uses the production
//! parser; the two sky meshes also check their matching displacement counts.
//! Meshes and displacement arrays must write back byte for byte.

use super::compare;
use super::report::CheckOutcome;

use anyhow::Result;
use lifestream_formats::battle::{LmdDisplacement, LmdMesh};
use lifestream_formats::Parsable;
use lifestream_vfs::{VFSPath, VFS};
use std::io::Cursor;

/// Reports mesh and paired displacement failures to the compatibility summary.
pub(super) fn check(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    match inspect(vfs, path) {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Prints polygon counts and reads displacement data for the two sky mesh roles.
fn inspect(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let stock = vfs.get(path)?;
    let mesh = LmdMesh::from_bytes(&stock)?;
    let text = stock.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{');
    let written = match text {
        true => mesh.to_text()?.into_bytes(),
        false => mesh.to_bytes()?,
    };
    compare(&stock, &written)?;
    println!(
        "{}: {} vertices, textured {}/{} triangles/quads, colored {}/{} triangles/quads, flags {:#06x}",
        path.as_str(), mesh.vertices.len(), mesh.textured_triangles.len(),
        mesh.textured_quads.len(), mesh.triangles.len(), mesh.quads.len(), mesh.flags
    );
    let displacement = match path.as_str() {
        "ff7/data/battle/sky_a.lmd" => Some("ff7/data/battle/sky_b.ply"),
        "ff7/data/battle/sky_c.lmd" => Some("ff7/data/battle/sky_d.ply"),
        _ => None,
    };
    if let Some(path) = displacement {
        let bytes = vfs.get(VFSPath::from(path))?;
        let vectors = LmdDisplacement::from_reader(&mut Cursor::new(&bytes), mesh.vertices.len())?;
        compare(&bytes, &vectors.to_bytes())?;
        println!("  {path}: {} displacement vectors", vectors.vertices.len());
    }
    Ok(())
}
