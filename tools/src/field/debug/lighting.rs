//! Loads field-model sources and reports lighting inputs.

use super::lighting_math::{
    ambient_floor_for_model, build_static_light_matrix, color_triplet,
    light_direction_to_bevy_mesh_space, vector_len,
};
use super::lighting_mesh::print_p_lighting_info;

use lifestream_formats::{FLD, HRC, P, RSD};
use lifestream_vfs::{VFSPath, VFS};

/// Prints field-model light and geometry color statistics.
pub(super) fn print_model_lighting_info(vfs: &VFS, field: &FLD) {
    println!("Field name: {}", field.name);
    println!("Number of models {}", field.models.len());

    for (model_index, model) in field.models.iter().enumerate() {
        let ambient_floor = ambient_floor_for_model(&field.name, model_index, model);
        println!("Model {}: {}", model_index, model.name);
        println!("\tModel file: {}", model.hrc);
        println!("\tScale: {}", model.scale);
        println!(
            "\tAmbient floor: {}",
            color_triplet(ambient_floor[0], ambient_floor[1], ambient_floor[2])
        );
        for (light_index, light) in model.lights.iter().enumerate() {
            let direction = light_direction_to_bevy_mesh_space(
                light.position.x,
                light.position.y,
                light.position.z,
            );
            println!(
                "\tLight {}: color {}, raw ({}, {}, {}), converted ({:.4}, {:.4}, {:.4}), len {:.4}",
                light_index,
                color_triplet(light.color.r, light.color.g, light.color.b),
                light.position.x,
                light.position.y,
                light.position.z,
                direction[0],
                direction[1],
                direction[2],
                vector_len(direction),
            );
        }

        let Some(static_light) = build_static_light_matrix(model) else {
            println!("\tLighting matrix: unavailable");
            continue;
        };
        println!("\tStatic lighting matrix rows:");
        for row in static_light.rows.iter() {
            println!("\t\t[{:.4}, {:.4}, {:.4}]", row[0], row[1], row[2]);
        }

        let hrc_path = VFSPath::from(format!("ff7/data/field/{}", model.hrc));
        let hrc = match vfs.get_parsed::<HRC>(&hrc_path) {
            Ok(hrc) => hrc,
            Err(err) => {
                println!("\tCould not load HRC: {}", err);
                continue;
            }
        };

        for (joint_index, joint) in hrc.joints.iter().enumerate() {
            for rsd in joint.rsds.iter() {
                let rsd_path = VFSPath::from(format!("ff7/data/field/{}.rsd", rsd));
                let rsd_file = match vfs.get_parsed::<RSD>(&rsd_path) {
                    Ok(rsd_file) => rsd_file,
                    Err(err) => {
                        println!(
                            "\tJoint {} {} RSD {}: could not load: {}",
                            joint_index, joint.name, rsd_path, err
                        );
                        continue;
                    }
                };
                let p_name = rsd_file
                    .ply
                    .split('.')
                    .next()
                    .map(str::to_string)
                    .unwrap_or_else(|| rsd_file.ply.clone());
                let p_path = VFSPath::from(format!("ff7/data/field/{}.p", p_name));
                let p = match vfs.get_parsed::<P>(&p_path) {
                    Ok(p) => p,
                    Err(err) => {
                        println!(
                            "\tJoint {} {} P {}: could not load: {}",
                            joint_index, joint.name, p_path, err
                        );
                        continue;
                    }
                };
                print_p_lighting_info(
                    joint_index,
                    &joint.name,
                    rsd,
                    &p,
                    &static_light,
                    ambient_floor,
                );
            }
        }
    }
}
