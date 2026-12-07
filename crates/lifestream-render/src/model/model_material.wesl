// Model visible material shader.
//
// Mesh vertex colors are normalized display-space RGBA bytes. The vertex
// shader applies model lighting in display space and bends world models after
// skinning. The fragment shader keeps display-space values throughout and writes
// them to the display-space render target.

import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    skinning,
    view_transformations::position_world_to_clip,
};
import bevy_render::color_operations::linear_to_srgb;

const CURVATURE_DISTANCE_QUARTER: f32 = 4.0;

struct ModelMaterial {
    params: vec4<f32>,
    static_matrix: mat3x3<f32>,
    ambient_floor: vec3<f32>,
    color_offset: vec3<f32>,
    display_mix: vec4<f32>,
    display_multiply: vec3<f32>,
    custom_direction: mat3x3<f32>,
    custom_color: mat3x3<f32>,
    shine_point_radius: vec4<f32>,
    shine_params: vec4<f32>,
    world_curvature_cutoff: f32,
    world_curvature_scale: f32,
    view_lighting: f32,
    texture_offset: vec2<f32>,
    depth_fade: vec2<f32>,
}

struct ModelVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @location(5) color: vec4<f32>,
    @if(SKINNED)
    @location(6) joint_indices: vec4<u32>,
    @if(SKINNED)
    @location(7) joint_weights: vec4<f32>,
    @if(MODEL_SHINE)
    @location(8) shine_center: vec3<f32>,
    @if(MODEL_SHINE)
    @location(9) shine_normal: vec3<f32>,
}

struct ModelVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) color: vec4<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> material: ModelMaterial;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var base_color_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var base_color_sampler: sampler;

fn display_byte_color(color: vec4<f32>) -> vec4<f32> {
    return clamp(round(color * 255.0), vec4<f32>(0.0), vec4<f32>(255.0));
}

fn normalize_or_zero(value: vec3<f32>) -> vec3<f32> {
    let squared_length = dot(value, value);
    if squared_length <= 0.0 {
        return vec3<f32>(0.0);
    }

    return value * inverseSqrt(squared_length);
}

fn round_away(value: f32) -> f32 {
    if value >= 0.0 {
        return floor(value + 0.5);
    }
    return ceil(value - 0.5);
}

// Returns the rotation of an affine transform with its column scale removed.
fn rotation_of(transform: mat4x4<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(
        normalize_or_zero(transform[0].xyz),
        normalize_or_zero(transform[1].xyz),
        normalize_or_zero(transform[2].xyz),
    );
}

// Returns the basis that maps mesh-local normals into the camera's view space.
//
// View lighting uses the joint rotation and the camera view rotation; other
// materials light mesh-local normals directly.
fn lighting_basis(world_from_local: mat4x4<f32>) -> mat3x3<f32> {
    if material.view_lighting < 0.5 {
        return mat3x3<f32>(
            vec3<f32>(1.0, 0.0, 0.0),
            vec3<f32>(0.0, 1.0, 0.0),
            vec3<f32>(0.0, 0.0, 1.0),
        );
    }
    return rotation_of(view.view_from_world) * rotation_of(world_from_local);
}

fn standard_lit_color(source: vec4<f32>, normal: vec3<f32>, basis: mat3x3<f32>) -> vec4<f32> {
    let source_byte = display_byte_color(source);
    let offset_source = clamp(
        source_byte.rgb + material.color_offset,
        vec3<f32>(0.0),
        vec3<f32>(255.0),
    );
    let lit = material.static_matrix * (basis * normal);
    let coefficient = material.ambient_floor + max(lit, vec3<f32>(0.0));
    let rgb = round(clamp(offset_source * coefficient, vec3<f32>(0.0), vec3<f32>(255.0)));

    return vec4<f32>(rgb / 255.0, source_byte.a / 255.0);
}

fn custom_lit_color(source: vec4<f32>, normal: vec3<f32>, basis: mat3x3<f32>) -> vec4<f32> {
    let source_byte = display_byte_color(source);
    // Custom lighting adds the ambient term without a minimum floor.
    let lit = material.custom_color * (material.custom_direction * (basis * normal))
        + material.ambient_floor;
    let rgb = round(clamp(source_byte.rgb * lit, vec3<f32>(0.0), vec3<f32>(255.0)));

    return vec4<f32>(rgb / 255.0, source_byte.a / 255.0);
}

fn shine_contribution(center: vec3<f32>, normal: vec3<f32>) -> f32 {
    if material.shine_params.y < 0.5 {
        return 0.0;
    }

    let point = material.shine_point_radius.xyz;
    let shine_direction = normalize_or_zero(point - center);
    let facing = max(dot(normalize_or_zero(normal), shine_direction), 0.0);
    if facing <= 0.0 {
        return 0.0;
    }

    let radius = max(material.shine_point_radius.w + 1.0, 1.0);
    let distance = length(center - point);
    let fade = clamp((radius - distance) / radius, 0.0, 1.0);
    return fade * fade * facing * material.shine_params.x;
}

fn apply_shine(color: vec4<f32>, center: vec3<f32>, normal: vec3<f32>) -> vec4<f32> {
    let contribution = shine_contribution(center, normal);
    if contribution <= 0.0 {
        return color;
    }

    let color_byte = display_byte_color(color);
    let rgb = round(color_byte.rgb + (vec3<f32>(255.0) - color_byte.rgb) * contribution);
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(255.0)) / 255.0, color_byte.a / 255.0);
}

fn lit_display_color(vertex: ModelVertex, basis: mat3x3<f32>) -> vec4<f32> {
    if material.params.w > 1.5 {
        let source = display_byte_color(vertex.color);
        return vec4<f32>(clamp(source.rgb + material.color_offset,
            vec3<f32>(0.0), vec3<f32>(255.0)), source.a) / 255.0;
    }
    if material.params.w > 0.5 {
        @if(MODEL_SHINE)
        return apply_shine(
            custom_lit_color(vertex.color, vertex.normal, basis),
            vertex.shine_center,
            vertex.shine_normal,
        );
        @if(!MODEL_SHINE)
        return custom_lit_color(vertex.color, vertex.normal, basis);
    }

    @if(MODEL_SHINE)
    return apply_shine(
        standard_lit_color(vertex.color, vertex.normal, basis),
        vertex.shine_center,
        vertex.shine_normal,
    );
    @if(!MODEL_SHINE)
    return standard_lit_color(vertex.color, vertex.normal, basis);
}

@vertex
fn vertex(vertex: ModelVertex) -> ModelVertexOutput {
    var out: ModelVertexOutput;

    let mesh_world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);

    @if(SKINNED)
    let world_from_local = skinning::skin_model(
        vertex.joint_indices,
        vertex.joint_weights,
        vertex.instance_index,
    );
    @if(!SKINNED)
    let world_from_local = mesh_world_from_local;

    // Skinning establishes world positions before curvature. World models bend
    // like terrain: a vertex drops by `(d / s)^2` world units, where `d` is
    // its distance in quarter units past the cutoff and `s` the curvature scale. The distance is the
    // horizontal distance from the focus at the world origin plus the camera's
    // horizontal distance from it.
    out.world_position =
        mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    let cutoff = material.world_curvature_cutoff;
    if cutoff >= 0.0 {
        let distance = length(out.world_position.xz) + length(view.world_position.xz);
        let d = floor(round_away(distance) / CURVATURE_DISTANCE_QUARTER) - cutoff;
        if d > 0.0 {
            out.world_position.y -= pow(d / material.world_curvature_scale, 2.0);
        }
    }
    out.position = position_world_to_clip(out.world_position.xyz);
    out.color = lit_display_color(vertex, lighting_basis(world_from_local));
    // Presentation changes source RGB before texture modulation and preserves vertex alpha.
    if material.display_mix.a > 0.0 {
        out.color = vec4<f32>(round(mix(out.color.rgb, material.display_mix.rgb,
            material.display_mix.a) * 255.0) / 255.0, out.color.a);
    }
    // The multiplier modulates the mixed source color and rounds to display bytes.
    if any(material.display_multiply != vec3<f32>(1.0)) {
        out.color = vec4<f32>(round(out.color.rgb * material.display_multiply * 255.0) / 255.0,
            out.color.a);
    }
    // The depth fade darkens vertex colors with their view depth toward black.
    let fade = material.depth_fade;
    if fade.y > fade.x {
        let depth = -(view.view_from_world * vec4<f32>(out.world_position.xyz, 1.0)).z;
        let factor = clamp(1.0 - (depth - fade.x) / (fade.y - fade.x), 0.0, 1.0);
        out.color = vec4<f32>(out.color.rgb * factor, out.color.a);
    }
    @if(VERTEX_UVS_A)
    out.uv = vertex.uv + material.texture_offset;

    return out;
}

@fragment
fn fragment(in: ModelVertexOutput) -> @location(0) vec4<f32> {
    let vertex_srgb = clamp(
        in.color.rgb,
        vec3<f32>(0.0, 0.0, 0.0),
        vec3<f32>(1.0, 1.0, 1.0),
    );
    let alpha = clamp(material.params.x, 0.0, 1.0) * in.color.a;
    // The window cameras composite display values, so color stays in display space.
    var output_color = vec4<f32>(vertex_srgb, alpha);

    if material.params.z > 0.5 {
        // sRGB texture samples arrive linear; texture modulation multiplies display values.
        @if(VERTEX_UVS_A)
        var texture_color = textureSample(base_color_texture, base_color_sampler, in.uv);
        // The cutout tests texture alpha before material and vertex alpha, so stage
        // fades keep blending the whole surface.
        @if(VERTEX_UVS_A && MODEL_TEXTURE_CUTOUT)
        if texture_color.a < 0.5 {
            discard;
        }
        @if(VERTEX_UVS_A && MODEL_TEXTURE_CUTOUT)
        texture_color.a = 1.0;
        @if(VERTEX_UVS_A)
        output_color = vec4<f32>(
            linear_to_srgb(texture_color.rgb) * output_color.rgb,
            texture_color.a * output_color.a,
        );
    }

    // Transparent texels leave depth available for scene geometry behind them.
    if output_color.a <= 0.0 {
        discard;
    }

    // Alpha-to-coverage falls back to a cutout when the view disables MSAA.
    // Transparent overlay texels must not write color or depth over the face.
    @if(MAY_DISCARD)
    if output_color.a < 0.5 {
        discard;
    }
    @if(MAY_DISCARD)
    output_color.a = 1.0;

    if material.params.y > 0.5 {
        output_color = vec4<f32>(output_color.rgb * output_color.a, 0.0);
    }

    return output_color;
}
