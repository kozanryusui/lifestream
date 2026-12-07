// Fade overlay shader.
//
// The overlay is rendered as a 2x2 quad whose vertex positions already
// live in NDC space. The vertex stage bypasses the camera projection
// for horizontal and vertical placement and maps the quad onto the covered
// region of the viewport, regardless of camera scaling, viewport size, or
// wide-screen aspect ratios.
// Bevy sorts the overlay in the transparent 2D phase using the entity
// transform z. Project that same depth so opaque UI meshes cannot reject
// an overlay assigned to a higher layer.
//
// The CPU-side material writes the per-frame overlay color into the
// `color` uniform and the covered viewport region in NDC into `region`.
// The fragment stage emits that color; the
// blend mode (alpha or additive) is selected by the pipeline through
// the `Material2d::specialize` hook on `FadeOverlayMaterial`.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::functions::{get_world_from_local, mesh2d_position_world_to_clip};

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
};

struct FadeOverlayUniform {
    color: vec4<f32>,
    region: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> overlay: FadeOverlayUniform;

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    // The mesh is built as a 2x2 quad centered on the origin, so its corners
    // are the NDC extremes (-1, -1) to (+1, +1). Only depth uses the camera
    // projection, matching the depth written by opaque UI bars and gauges in
    // this camera pass.
    let world_position = get_world_from_local(vertex.instance_index) * vec4<f32>(vertex.position, 1.0);
    let clip_position = mesh2d_position_world_to_clip(world_position);
    // The quad corners map onto the covered region, which is the whole
    // viewport unless the owner restricts it.
    let corner = vertex.position.xy * 0.5 + vec2<f32>(0.5, 0.5);
    let ndc = mix(overlay.region.xy, overlay.region.zw, corner);
    out.position = vec4<f32>(ndc * clip_position.w, clip_position.z, clip_position.w);
    out.world_position = world_position;
    out.world_normal = vec3<f32>(0.0, 0.0, 1.0);
    out.uv = vertex.position.xy * 0.5 + vec2<f32>(0.5, 0.5);
    return out;
}

@fragment
fn fragment(_input: VertexOutput) -> @location(0) vec4<f32> {
    return overlay.color;
}
