// World terrain material. Native positions stay in mesh buffers; curvature,
// directional light, and underwater fog run during vertex shading. Curvature
// lowers a vertex by `(d / s)^2` world units, where `d` is its distance in
// quarter units past the cutoff and `s` the curvature scale. The distance is the horizontal distance from
// the focus at the world origin plus the camera's horizontal distance from it,
// so a camera turn keeps every vertex height.

import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::{position_world_to_clip, position_world_to_view},
};
import bevy_render::color_operations::linear_to_srgb;

const CURVATURE_DISTANCE_QUARTER: f32 = 4.0;

struct WorldTerrainUniform {
    curvature_cutoff: f32,
    curvature_scale: f32,
    underwater: f32,
    light: vec4<f32>,
    uv_scale: vec4<f32>,
}

struct TerrainVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct TerrainVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> material: WorldTerrainUniform;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var terrain_image: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var terrain_sampler: sampler;

fn round_away(value: f32) -> f32 {
    if value >= 0.0 {
        return floor(value + 0.5);
    }
    return ceil(value - 0.5);
}

fn underwater_fog(depth: f32) -> vec3<f32> {
    let delta = i32(round_away(depth)) - 16000;
    if delta <= 0 {
        return vec3<f32>(1.0);
    }
    if delta > 0x3c0 {
        return vec3<f32>(0.0, 0.0, 1.0 / 255.0);
    }
    let base = (((delta >> 3) & 0xffc0) + 0x40) >> 2;
    let red_index = base;
    let green_index = base - 4;
    let blue_index = base - 8;
    return vec3<f32>(
        f32(max(187 - 2 * min(red_index, 128), 0)) / 255.0,
        f32(max(187 - green_index, 0)) / 255.0,
        f32(max(255 - 2 * max(blue_index - 128, 0), 0)) / 255.0,
    );
}

@vertex
fn vertex(vertex: TerrainVertex) -> TerrainVertexOutput {
    var out: TerrainVertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    let native = mesh_functions::mesh_position_local_to_world(
        world_from_local,
        vec4<f32>(vertex.position, 1.0),
    );
    let view_position = position_world_to_view(native.xyz);
    let depth = -view_position.z;
    var display = native.xyz;
    let cutoff = material.curvature_cutoff;
    let distance = length(native.xz) + length(view.world_position.xz);
    let d = floor(round(distance) / CURVATURE_DISTANCE_QUARTER) - cutoff;
    if cutoff >= 0.0 && d > 0.0 {
        display.y -= pow(d / material.curvature_scale, 2.0);
    }
    out.position = position_world_to_clip(display);

    let underwater = material.underwater > 0.5;
    var directional = -(vertex.normal.x + vertex.normal.y + vertex.normal.z);
    var ambient = 64.0 / 255.0;
    var fog = vec3<f32>(1.0);
    if underwater {
        directional = -vertex.normal.y;
        ambient = 32.0 / 255.0;
        fog = underwater_fog(depth);
    }
    out.color = clamp(
        (vec3<f32>(ambient) + directional * material.light.rgb) * fog,
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    out.uv = vertex.uv * material.uv_scale.xy;
    return out;
}

@fragment
fn fragment(in: TerrainVertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(terrain_image, terrain_sampler, in.uv);
    if texel.a < 0.5 {
        discard;
    }
    // The window cameras composite display values; sRGB texels arrive linear.
    return vec4<f32>(linear_to_srgb(texel.rgb) * in.color, 1.0);
}
