import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_view,
};
import bevy_render::color_operations::linear_to_srgb;

// The window cameras composite display values, so tile colors stay in display space.

struct FieldBackgroundMaterial {
    tile_projection_params: vec4<f32>,
}

struct FieldBackgroundVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

struct FieldBackgroundVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Per-tile values are truncated to integers in the fragment shader.
    // Interpolation can move a constant such as 128.0 to 127.99999 on some
    // GPUs, which selects the wrong source texels or palette row.
    @location(1) @interpolate(flat) source_params: vec4<f32>,
    @location(2) @interpolate(flat) color_params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var source_texture: texture_2d<u32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var palette_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var tile_data_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(3)
var<uniform> field_background_material: FieldBackgroundMaterial;

const BASE_PIXEL_TRANSPARENT: u32 = 0u;
const BASE_PIXEL_PALETTED: u32 = 1u;


// Loads a palette entry as display values; the sRGB palette texture decodes to linear on load.
fn palette_color(index: u32, slot: u32) -> vec4<f32> {
    let color = textureLoad(palette_texture, vec2<i32>(i32(index), i32(slot)), 0);
    return vec4<f32>(linear_to_srgb(color.rgb), color.a);
}

@vertex
fn vertex(vertex: FieldBackgroundVertex) -> FieldBackgroundVertexOutput {
    var out: FieldBackgroundVertexOutput;
    let mesh_world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    let world_from_local = mesh_world_from_local;
    let world_position =
        mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    let view_position = position_world_to_view(world_position.xyz);
    let plane_depth = max(-view_position.z, 0.0001);

    let projection = field_background_material.tile_projection_params;
    let tile_count = max(u32(projection.y), 1u);
    let tile_index = min(mesh_functions::get_tag(vertex.instance_index), tile_count - 1u);
    let tile_index_i32 = i32(tile_index);
    let quad = textureLoad(tile_data_texture, vec2<i32>(0, tile_index_i32), 0);
    let field_x = quad.x + vertex.position.x * quad.z;
    let field_y = quad.y + vertex.position.y * quad.w;
    let orthographic_view_x = field_x * plane_depth / projection.x;
    let orthographic_view_y = field_y * plane_depth / projection.x;
    let depth_params = textureLoad(tile_data_texture, vec2<i32>(3, tile_index_i32), 0);
    let submitted_renderer_depth = clamp(depth_params.x, 0.0, 1.0);
    let reverse_z_depth = 1.0 - submitted_renderer_depth;

    let clip_position = view.clip_from_view * vec4<f32>(
        orthographic_view_x,
        orthographic_view_y,
        view_position.z,
        1.0,
    );
    out.position = vec4<f32>(
        clip_position.x,
        clip_position.y,
        reverse_z_depth * clip_position.w,
        clip_position.w,
    );
    out.uv = vertex.uv;
    out.source_params = textureLoad(tile_data_texture, vec2<i32>(1, tile_index_i32), 0);
    out.color_params = textureLoad(tile_data_texture, vec2<i32>(2, tile_index_i32), 0);

    return out;
}

@fragment
fn fragment(in: FieldBackgroundVertexOutput) -> @location(0) vec4<f32> {
    let source_dimensions = textureDimensions(source_texture);
    let palette_dimensions = textureDimensions(palette_texture);
    let source = in.source_params;
    let source_width = max(u32(source.z), 1u);
    let source_height = max(u32(source.w), 1u);
    let source_left = u32(source.x);
    let source_top = u32(source.y);
    let local_u = clamp(in.uv.x, 0.0, 1.0);
    let local_v = clamp(in.uv.y, 0.0, 1.0);
    let local_x = min(u32(floor(local_u * f32(source_width))), source_width - 1u);
    let local_y = min(u32(floor(local_v * f32(source_height))), source_height - 1u);

    let texel_x = clamp(
        i32(source_left + local_x),
        0,
        i32(source_dimensions.x) - 1,
    );
    let texel_y = clamp(
        i32(source_top + local_y),
        0,
        i32(source_dimensions.y) - 1,
    );
    let indexed_pixel = textureLoad(source_texture, vec2<i32>(texel_x, texel_y), 0);
    var color = vec4<f32>(0.0);
    if in.color_params.w < 0.0 {
        let pixel_tag = indexed_pixel.a;
        if pixel_tag == BASE_PIXEL_TRANSPARENT {
            discard;
        } else if pixel_tag == BASE_PIXEL_PALETTED {
            let palette_index = min(indexed_pixel.r, palette_dimensions.x - 1u);
            let palette_slot = min(indexed_pixel.g, palette_dimensions.y - 1u);
            color = palette_color(palette_index, palette_slot);
        } else {
            // Direct pixels come from an integer texture and already hold display values.
            color = vec4<f32>(
                vec3<f32>(
                    f32(indexed_pixel.r),
                    f32(indexed_pixel.g),
                    f32(indexed_pixel.b),
                ) / 255.0,
                1.0,
            );
        }
    } else {
        let palette_index = min(indexed_pixel.r, palette_dimensions.x - 1u);
        let palette_slot = min(
            u32(in.color_params.w),
            palette_dimensions.y - 1u,
        );
        color = palette_color(palette_index, palette_slot);
    }

    let blend_operation = in.color_params.x;
    if blend_operation > 1.5 {
        color = vec4<f32>(color.rgb * 0.25, color.a);
    }

    let alpha_multiplier = in.color_params.y;
    let output_operation = in.color_params.z;
    color.a = color.a * alpha_multiplier;

    if output_operation > 0.5 && output_operation < 1.5 {
        return vec4<f32>(color.rgb * color.a, 0.0);
    }

    if color.a < 0.5 && output_operation < 0.5 {
        discard;
    }

    return color;
}
