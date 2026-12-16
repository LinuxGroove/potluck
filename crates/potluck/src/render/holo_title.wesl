// A hologram title's picture (`render::holo`): the lettering with scanlines,
// a beam that sweeps down, a little colour fringe and, now and then, a row
// that slips sideways. Drawn over what's behind it, a touch darkened under
// the letters so they read by day, and glowing over that.

import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::globals};

struct Title {
    // the colour of the beam and glow
    tint: vec4<f32>,
    // 1 when calm (no glitch or flicker, gentler scanlines), the brightness,
    // how much it darkens what's behind it
    params: vec4<f32>,
};

@group(3) @binding(0) var<uniform> title: Title;
@group(3) @binding(1) var tex: texture_2d<f32>;
@group(3) @binding(2) var samp: sampler;

fn h21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let calm = title.params.x;
    let t = globals.time;
    let uv = in.uv;
    var dx = 0.0;
    var fl = 1.0;
    if (calm < 0.5) {
        let row = floor(uv.y * 36.0);
        let slot = floor(t * 7.0);
        if (h21(vec2<f32>(row, slot)) > 0.992) {
            dx = (h21(vec2<f32>(row, slot + 3.0)) - 0.5) * 0.06;
        }
        fl = 1.0 - 0.18 * step(0.985, h21(vec2<f32>(floor(t * 12.0), 5.0)));
    }
    let off = 0.0025;
    let sr = textureSample(tex, samp, uv + vec2<f32>(dx + off, 0.0));
    let sg = textureSample(tex, samp, uv + vec2<f32>(dx, 0.0));
    let sb = textureSample(tex, samp, uv + vec2<f32>(dx - off, 0.0));
    let a = max(max(sr.a, sg.a), sb.a);
    if (a <= 0.003) {
        discard;
    }
    // each channel weighted by its own coverage, so the fringe is coloured
    let rgb = vec3<f32>(sr.r * sr.a, sg.g * sg.a, sb.b * sb.a) / a;
    let scan = 0.84 + 0.16 * sin(uv.y * 260.0 - t * 9.0 * (1.0 - calm * 0.8));
    let beam = exp(-abs(uv.y - fract(t * 0.27 * (1.0 - 0.5 * calm))) * 26.0) * 0.55 * a;
    let lit = (rgb * scan * 1.25 + title.tint.rgb * beam) * title.params.y * fl;
    // premultiplied: the letters' light, over a darkening that's less than the light
    return vec4<f32>(lit * a, a * title.params.z);
}
