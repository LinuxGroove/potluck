// People's parts (`render::RimMaterial`): the standard material, lit as
// usual, then brightened toward their edges, where a face turns away from
// the eye. The rim takes its strength from the light already on the part,
// so it reads as a soft halo by day and never glows in the dark.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(pbr_input.material.flags, pbr_input.material.alpha_cutoff, pbr_input.material.base_color);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    let facing = saturate(dot(pbr_input.N, pbr_input.V));
    let rim = pow(1.0 - facing, 3.0);
    out.color = vec4(out.color.rgb * (1.0 + 4.0 * rim), out.color.a);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
