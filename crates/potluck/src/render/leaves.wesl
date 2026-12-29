// Leaves and plants with the sun behind them (`render::LeafMaterial`): the standard
// material, then brighter and yellower the more nearly the eye looks toward
// the sun, as light comes through a leaf. It scales the light already there,
// so what's in shade stays in shade.
//
// And the wind, for the main pass, the depth passes and shadows alike: plants
// and leaf bunches lean with a wave that rolls across the land, a little more
// in gusts. How far a corner moves is in its color's alpha (`mesh::SURF`).
import bevy_render::globals::Globals;
import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings as view_bindings,
};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

// Where a corner is at a time, from where it stands and its color's alpha.
fn swayed(at: vec3<f32>, a: f32, time: f32) -> vec3<f32> {
    if a <= 1.0 {
        return at;
    }
    let wave = cos(dot(vec2(0.13, 0.06), at.xz) - 1.3 * time) + 0.6 + 0.4 * sin(0.21 * time) * cos(0.13 * time);
    if a < 2.0 {
        return at + vec3(0.91, 0.0, 0.41) * (a - 1.0) * wave;
    }
    // the surf, in and out from the shore it faces
    var out = vec3(1.0, 0.0, 0.0);
    if a > 4.5 {
        out = vec3(0.0, 0.0, -1.0);
    } else if a > 3.5 {
        out = vec3(0.0, 0.0, 1.0);
    } else if a > 2.5 {
        out = vec3(-1.0, 0.0, 0.0);
    }
    return at + out * 0.07 * wave;
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(packed, packed.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(packed.instance_index);
    var at = v.position;
    @if(PREPASS_PIPELINE)
    let time = globals.time;
    @else
    let time = view_bindings::globals.time;
    @if(VERTEX_COLORS) {
        at = swayed(v.position, v.color.a, time);
        out.color = vec4(v.color.rgb, 1.0);
    }
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(at, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    @if(VERTEX_UVS_A)
    out.uv = v.uv;
    @if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
    @if(VERTEX_NORMALS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, packed.instance_index);
    @if(VERTEX_TANGENTS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, v.tangent, packed.instance_index);
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
        // where it was a frame ago
        var before = v.position;
        @if(VERTEX_COLORS)
        before = swayed(v.position, v.color.a, time - globals.delta_time);
        out.previous_world_position = mesh_functions::mesh_position_local_to_world(mesh_functions::get_previous_world_from_local(packed.instance_index), vec4(before, 1.0));
    }
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = packed.instance_index;
    return out;
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(pbr_input.material.flags, pbr_input.material.alpha_cutoff, pbr_input.material.base_color);
    var out: FragmentOutput;
    let sun = view_bindings::lights.directional_lights[0].direction_to_light.xyz;
    // the share of the light that comes through from behind. The sun is only
    // ever on one side, so where that's the back, the normal is turned to
    // take that share of it from the front: the standard material would light
    // each leaf twice, shadows and all, for the same picture
    let through = pbr_input.material.thickness;
    if through > 0.0 {
        let facing = dot(pbr_input.N, sun);
        if facing < 0.0 {
            pbr_input.N = normalize(pbr_input.N - sun * facing * (1.0 + through / (1.0 - through)));
            pbr_input.world_normal = -pbr_input.world_normal;
        }
        pbr_input.material.base_color = vec4(pbr_input.material.base_color.rgb * (1.0 - through), pbr_input.material.base_color.a);
        // the sky's light comes from both sides
        pbr_input.diffuse_occlusion *= 1.0 + 0.8 * through / (1.0 - through);
    }
    out.color = apply_pbr_lighting(pbr_input);
    let toward = saturate(dot(-pbr_input.V, sun));
    // grass takes less than leaves, or it leaves the ground it grows from
    let much = 0.18 + 3.0 * through;
    out.color = vec4(out.color.rgb * (vec3(1.0) + vec3(1.05, 1.0, 0.2) * much * toward * toward * toward), out.color.a);
    // now and then a leaf seen edge on lights as no number at all, and bloom
    // would spread that over the whole picture
    let bits = bitcast<vec3<u32>>(out.color.rgb) & vec3(0x7fffffffu);
    if any(bits >= vec3(0x7f800000u)) {
        out.color = vec4(0.0, 0.0, 0.0, out.color.a);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
