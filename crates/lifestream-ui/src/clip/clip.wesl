// Window clip support shared by the UI materials.
//
// Clipped meshes carry a mesh tag with their clip slot. Slot zero leaves the
// mesh unclipped. Each slot stores left, right, bottom and top bounds in UI
// world coordinates; fragments outside the bounds are discarded.

import bevy_sprite_render::mesh2d::functions as mesh_functions;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @if(VERTEX_UVS)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_COLORS)
    @location(4) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @if(VERTEX_COLORS)
    @location(4) color: vec4<f32>,
    @location(5) @interpolate(flat) clip_slot: u32,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(16)
var<storage, read> clip_rects: array<vec4<f32>>;

// Transforms a UI mesh vertex and forwards its clip slot.
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    out.world_position = mesh_functions::mesh2d_position_local_to_world(
        world_from_local,
        vec4<f32>(vertex.position, 1.0),
    );
    out.position = mesh_functions::mesh2d_position_world_to_clip(out.world_position);
    @if(VERTEX_UVS)
    out.uv = vertex.uv;
    @if(VERTEX_COLORS)
    out.color = vertex.color;
    out.clip_slot = mesh_functions::get_tag(vertex.instance_index);
    return out;
}

// Reports whether a fragment lies outside its window clip rectangle.
fn outside(in: VertexOutput) -> bool {
    if in.clip_slot == 0u || in.clip_slot >= arrayLength(&clip_rects) {
        return false;
    }
    let rect = clip_rects[in.clip_slot];
    return in.world_position.x < rect.x
        || in.world_position.x > rect.y
        || in.world_position.y < rect.z
        || in.world_position.y > rect.w;
}
