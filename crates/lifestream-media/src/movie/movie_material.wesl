import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_view,
};

struct MovieVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

struct MovieVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var y_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var y_sampler: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var u_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(3)
var u_sampler: sampler;

@group(constants::MATERIAL_BIND_GROUP) @binding(4)
var v_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(5)
var v_sampler: sampler;

// Movie rectangle in normalized device coordinates: (min_x, min_y, max_x, max_y), Y up.
@group(constants::MATERIAL_BIND_GROUP) @binding(6)
var<uniform> screen_rect: vec4<f32>;

const LIMITED_LUMA_BLACK: f32 = 16.0 / 255.0;
const LIMITED_CHROMA_CENTER: f32 = 128.0 / 255.0;
const LIMITED_LUMA_SCALE: f32 = 255.0 / 219.0;
const BT601_CR_TO_R: f32 = 1.5960268;
const BT601_CB_TO_B: f32 = 2.0172321;
const BT601_CR_TO_G: f32 = 0.81296766;
const BT601_CB_TO_G: f32 = 0.3917623;

@vertex
fn vertex(vertex: MovieVertex) -> MovieVertexOutput {
    var out: MovieVertexOutput;
    let mesh_world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    let world_position =
        mesh_functions::mesh_position_local_to_world(mesh_world_from_local, vec4<f32>(vertex.position, 1.0));
    let view_position = position_world_to_view(world_position.xyz);
    let depth_position = view.clip_from_view * vec4<f32>(0.0, 0.0, view_position.z, 1.0);

    // Unit quad corners at -0.5..0.5 map to the rectangle corners.
    let ndc = mix(screen_rect.xy, screen_rect.zw, vertex.position.xy + vec2<f32>(0.5));
    out.position = vec4<f32>(
        ndc.x * depth_position.w,
        ndc.y * depth_position.w,
        depth_position.z,
        depth_position.w,
    );
    out.uv = vertex.uv;

    return out;
}

fn yuv420_to_srgb(uv: vec2<f32>) -> vec3<f32> {
    let y_sample = textureSample(y_texture, y_sampler, uv).r;
    let u_sample = textureSample(u_texture, u_sampler, uv).r;
    let v_sample = textureSample(v_texture, v_sampler, uv).r;
    let y = (y_sample - LIMITED_LUMA_BLACK) * LIMITED_LUMA_SCALE;
    let cb = u_sample - LIMITED_CHROMA_CENTER;
    let cr = v_sample - LIMITED_CHROMA_CENTER;

    return clamp(
        vec3<f32>(
            y + BT601_CR_TO_R * cr,
            y - BT601_CB_TO_G * cb - BT601_CR_TO_G * cr,
            y + BT601_CB_TO_B * cb,
        ),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
}

@fragment
fn fragment(mesh: MovieVertexOutput) -> @location(0) vec4<f32> {
    // The window cameras composite display values, so the decoded sRGB frame is written as is.
    return vec4<f32>(yuv420_to_srgb(mesh.uv), 1.0);
}
