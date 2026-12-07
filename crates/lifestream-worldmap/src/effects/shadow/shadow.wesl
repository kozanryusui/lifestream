// World ground shadow material. Every vertex of a shadow quad takes the depth
// of the quad's nearest corner, so the flat quad draws over the terrain
// beneath it instead of being cut where a terrain triangle rises above it.

import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};
import bevy_render::color_operations::linear_to_srgb;

struct WorldShadowUniform {
    color: vec4<f32>,
}

struct ShadowVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

struct ShadowVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> material: WorldShadowUniform;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var shadow_image: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var shadow_sampler: sampler;

fn local_to_clip(world_from_local: mat4x4<f32>, position: vec3<f32>) -> vec4<f32> {
    let world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(position, 1.0));
    return position_world_to_clip(world.xyz);
}

@vertex
fn vertex(vertex: ShadowVertex) -> ShadowVertexOutput {
    var out: ShadowVertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    let clip = local_to_clip(world_from_local, vertex.position);
    // The quad is centered on its local origin, so its corners follow from the
    // vertex's own extents. Reverse depth makes the nearest corner the largest.
    let extent = abs(vertex.position);
    var nearest = 0.0;
    var behind = false;
    for (var corner = 0u; corner < 4u; corner++) {
        let sign_x = select(-1.0, 1.0, (corner & 1u) != 0u);
        let sign_z = select(-1.0, 1.0, (corner & 2u) != 0u);
        let corner_clip = local_to_clip(
            world_from_local,
            vec3<f32>(sign_x * extent.x, vertex.position.y, sign_z * extent.z),
        );
        if corner_clip.w <= 0.0 {
            behind = true;
        } else {
            nearest = max(nearest, corner_clip.z / corner_clip.w);
        }
    }
    // A quad with a corner behind the camera is skipped as a whole: every
    // vertex moves outside the clip volume.
    if behind {
        out.position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    } else {
        out.position = vec4<f32>(clip.xy, nearest * clip.w, clip.w);
    }
    out.uv = vertex.uv;
    return out;
}

@fragment
fn fragment(in: ShadowVertexOutput) -> @location(0) vec4<f32> {
    // sRGB texels arrive linear; the window cameras composite display values.
    let texel = textureSample(shadow_image, shadow_sampler, in.uv);
    return material.color * vec4<f32>(linear_to_srgb(texel.rgb), texel.a);
}
