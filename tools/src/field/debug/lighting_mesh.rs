//! Reports mesh colors, normals, and calculated lighting ranges.

use super::lighting_math::{lit_channel, LightMatrix};
use super::lighting_stats::{ColorStats, NormalStats};

use lifestream_formats::P;

/// Prints mesh color and lighting statistics for one `.p` file.
pub(super) fn print_p_lighting_info(
    joint_index: usize,
    joint_name: &str,
    rsd: &str,
    p: &P,
    static_light: &LightMatrix,
    ambient_floor: [u8; 3],
) {
    println!(
        "\tJoint {} {} RSD {}: vertices {}, normals {}, polygons {}, meshes {}",
        joint_index,
        joint_name,
        rsd,
        p.vertices.len(),
        p.normals.len(),
        p.polygons.len(),
        p.meshes.len()
    );
    println!(
        "\t\tVertex colors: {}",
        ColorStats::from_colors(&p.vertex_colors)
    );
    println!(
        "\t\tPolygon colors: {}",
        ColorStats::from_colors(&p.polygon_colors)
    );
    println!(
        "\t\tNormals: {}",
        NormalStats::from_normals(
            p.normals
                .iter()
                .map(|normal| [normal.x, -normal.y, -normal.z])
        )
    );

    for (mesh_index, mesh) in p.meshes.iter().enumerate() {
        let polygon_start_index = mesh.polygon_start_index as usize;
        let polygon_end_index = polygon_start_index + mesh.polygon_count as usize;
        if polygon_end_index > p.polygons.len() {
            println!(
                "\t\tMesh {}: polygon range {}..{} outside polygon table length {}",
                mesh_index,
                polygon_start_index,
                polygon_end_index,
                p.polygons.len()
            );
            continue;
        }

        let mut lit_stats = ColorStats::default();
        let mut source_stats = ColorStats::default();
        let vertex_index_offset = mesh.vertex_start_index as usize;
        for polygon in p.polygons[polygon_start_index..polygon_end_index].iter() {
            for (vertex_index, normal_index) in polygon
                .vertex_indices
                .iter()
                .rev()
                .zip(polygon.normal_indices.iter().rev())
            {
                let source_index = vertex_index_offset + *vertex_index as usize;
                let normal_index = *normal_index as usize;
                let Some(source_color) = p.vertex_colors.get(source_index) else {
                    continue;
                };
                let Some(normal) = p.normals.get(normal_index) else {
                    continue;
                };
                source_stats.add_color(source_color);
                let source_normal = [normal.x, -normal.y, -normal.z];
                let lit = static_light.mul_vec3(source_normal);
                lit_stats.add_channels(
                    lit_channel(source_color.r, lit[0], ambient_floor[0]),
                    lit_channel(source_color.g, lit[1], ambient_floor[1]),
                    lit_channel(source_color.b, lit[2], ambient_floor[2]),
                );
            }
        }

        println!(
            "\t\tMesh {}: textured={}, polygons={}, vertex_start={}, source {}, lit {}",
            mesh_index,
            mesh.texture.is_some(),
            mesh.polygon_count,
            mesh.vertex_start_index,
            source_stats,
            lit_stats
        );
    }
}
