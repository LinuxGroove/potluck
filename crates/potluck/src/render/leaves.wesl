// Leaves and plants with the sun behind them (`render::LeafMaterial`): the standard
// material, then brighter and yellower the more nearly the eye looks toward
// the sun, as light comes through a leaf. It scales the light already there,
// so what's in shade stays in shade.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_view_bindings as view_bindings,
};

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(pbr_input.material.flags, pbr_input.material.alpha_cutoff, pbr_input.material.base_color);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    let sun = view_bindings::lights.directional_lights[0].direction_to_light.xyz;
    let toward = saturate(dot(-pbr_input.V, sun));
    // grass takes less than leaves, or it leaves the ground it grows from
    let much = 0.18 + 3.0 * pbr_input.material.diffuse_transmission;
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
