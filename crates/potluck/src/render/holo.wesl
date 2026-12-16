// Holographic gates (`render::holo`): the shimmering opening of a gate in
// one of three styles, the soft glow on the floor in front of it, the motes
// rising from it, and the rings of runes turning behind a glyph gate. All
// are flat quads drawn with additive blending; each frame costs nothing on
// the CPU, as the time comes from the engine's globals.

import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::globals};

struct Holo {
    // the body colour, and which picture (0 rift, 1 glyph, 2 voxel, 3 floor
    // glow, 4 motes, 5 rune ring)
    c1: vec4<f32>,
    // the rim colour, and 1 for calm (no flicker or glitch, gentler motion)
    c2: vec4<f32>,
    // the quad's size in blocks, 1 on Low (fewer octaves), a seed
    size: vec4<f32>,
    // a ring's turn per second and its seed, the brightness
    extra: vec4<f32>,
};

@group(3) @binding(0) var<uniform> holo: Holo;

const PI: f32 = 3.14159265;

fn fmod2(x: vec2<f32>, y: vec2<f32>) -> vec2<f32> {
    return x - y * floor(x / y);
}

fn fmod1(x: f32, y: f32) -> f32 {
    return x - y * floor(x / y);
}

fn h21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(h21(i), h21(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(h21(i + vec2<f32>(0.0, 1.0)), h21(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm(p0: vec2<f32>, octaves: i32) -> f32 {
    var p = p0;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < octaves; i++) {
        s += a * vnoise(p);
        p *= 2.03;
        a *= 0.5;
    }
    return s;
}

// a ring of runes turning, in a quad whose middle is the ring's
fn ring(uv: vec2<f32>, t: f32) -> vec2<f32> {
    let p = (uv - vec2<f32>(0.5)) * 2.0;
    let r = length(p);
    if (r > 1.0) {
        return vec2<f32>(0.0);
    }
    let turn = 2.0 * PI;
    let ang = atan2(p.y, p.x) + t * holo.extra.x * turn / 6.28318;
    var v = 0.0;
    var line = 0.0;
    // thin circles at both edges of the band, and a faint glow round the outer
    line += smoothstep(0.012, 0.0, abs(r - 0.965));
    line += smoothstep(0.010, 0.0, abs(r - 0.79)) * 0.8;
    line += exp(-abs(r - 0.965) * 38.0) * 0.35;
    if (r > 0.80 && r < 0.955) {
        let n = 30.0;
        let x = ang / turn * n;
        let cell = floor(x);
        let u = fract(x) - 0.5;
        let w = (r - 0.80) / 0.155 - 0.5;
        let k = h21(vec2<f32>(cell, holo.extra.y));
        let k2 = h21(vec2<f32>(cell * 1.7, holo.extra.y + 3.0));
        let k3 = h21(vec2<f32>(cell * 2.3, holo.extra.y + 9.0));
        var s = 0.0;
        if (k < 0.62) { s = max(s, step(abs(u), 0.08) * step(abs(w), 0.36)); }
        if (k2 < 0.5) { s = max(s, step(abs(w + (k3 - 0.5) * 0.5), 0.08) * step(abs(u), 0.30)); }
        if (k3 < 0.4) { s = max(s, step(abs(u - w), 0.09) * step(abs(w), 0.34)); }
        if (k3 > 0.8) { s = max(s, step(length(vec2<f32>(u, w - 0.25)), 0.12)); }
        if (s > 0.0 && abs(u) < 0.45) {
            v = s * (0.65 + 0.35 * k);
        }
    }
    return vec2<f32>(v, min(line, 1.0));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let mode = i32(holo.c1.w + 0.5);
    let calm = holo.c2.w;
    let t = globals.time;
    let size = holo.size.xy;
    let c1 = holo.c1.xyz;
    let c2 = holo.c2.xyz;
    let gain = holo.extra.z;
    let m = in.uv * size;

    if (mode == 3) {
        // the glow on the ground, round and soft
        let p = (in.uv - vec2<f32>(0.5)) * 2.0;
        let r = length(p);
        let pulse = 1.0 + (1.0 - calm) * 0.12 * sin(t * 1.7 + holo.size.w);
        let g = pow(clamp(1.0 - r, 0.0, 1.0), 2.0) * pulse;
        return vec4<f32>(mix(c1, c2, 0.25) * 1.1 * gain * g * 0.5, 0.0);
    }
    if (mode == 4) {
        // motes rising: a few columns each of its own speed
        var glow = 0.0;
        for (var i = 0; i < 4; i++) {
            let fi = f32(i);
            let dens = 0.8 + fi * 0.19;
            let cx = floor(m.x * dens);
            let rnd = h21(vec2<f32>(cx, fi * 7.3 + holo.size.w));
            let rnd2 = h21(vec2<f32>(cx + 17.0, fi * 3.1 + holo.size.w));
            let speed = (0.10 + 0.16 * rnd) * (1.0 - 0.4 * calm);
            let life = fract(t * speed + rnd2);
            let x = (cx + 0.2 + 0.6 * rnd2 + sin(t * 0.7 + rnd * 6.28) * 0.14) / dens;
            let y = life * size.y;
            let d = length(vec2<f32>(m.x - x, m.y - y));
            let fade = sin(life * PI);
            glow += smoothstep(0.075 - 0.02 * fi * 0.3, 0.0, d) * fade;
            glow += exp(-d * 9.0) * 0.12 * fade;
        }
        glow = clamp(glow, 0.0, 1.0);
        return vec4<f32>(mix(c2, vec3<f32>(1.0), 0.35) * 1.6 * gain * glow * 0.9, 0.0);
    }
    if (mode == 5) {
        let r = ring(in.uv, t);
        let a = clamp(r.x * 0.9 + r.y * 0.7, 0.0, 1.0);
        return vec4<f32>(mix(c1, vec3<f32>(1.0), 0.15) * (1.0 + r.x * 0.6) * gain * a * 0.8, 0.0);
    }

    // the opening itself: how far from the nearest edge
    var ed = min(min(m.x, size.x - m.x), m.y);
    if (mode == 1) {
        // an arch: the top is a half circle
        let radius = size.x * 0.5;
        let cy = max(size.y - radius, 0.0);
        if (m.y > cy) {
            let d = length(m - vec2<f32>(radius, cy));
            if (d > radius) {
                discard;
            }
            ed = min(ed, radius - d);
        }
    } else {
        ed = min(ed, size.y - m.y);
    }

    let octaves = select(5, 3, holo.size.z > 0.5);
    var col = vec3<f32>(0.0);
    var a = 0.0;
    if (mode == 0) {
        var p = vec2<f32>(m.x * 0.55, m.y * 0.33 - t * 0.5);
        p.x += sin(m.y * 1.2 + t * 0.9) * 0.45;
        let n = fbm(p + fbm(p * 1.7 + vec2<f32>(0.0, t * 0.15), octaves) * 1.5, octaves);
        let s = smoothstep(0.35, 0.85, n);
        col = mix(c1 * 0.22, c1 * 1.25, s) + c2 * pow(smoothstep(0.6, 1.0, n), 3.0) * 1.4;
        a = 0.5 + 0.45 * n;
    } else if (mode == 1) {
        let q = m * 1.15;
        let r = vec2<f32>(1.0, 1.73);
        let hh = r * 0.5;
        let a1 = fmod2(q, r) - hh;
        let b1 = fmod2(q - hh, r) - hh;
        var gv = b1;
        if (dot(a1, a1) < dot(b1, b1)) {
            gv = a1;
        }
        let id = q - gv;
        let p2 = abs(gv);
        let d = max(dot(p2, normalize(vec2<f32>(1.0, 1.73))), p2.x);
        let line = smoothstep(0.40, 0.48, d);
        let sy = fmod1(t * 2.4 * (1.0 - 0.5 * calm), size.y + 2.0) - 1.0;
        let beam = exp(-abs(m.y - sy) * 2.6);
        let cell = step(0.92, fract(h21(id) + t * 0.25)) * (1.0 - line);
        col = c1 * (0.10 + line * (0.65 + beam * 1.6)) + c1 * beam * 0.45 + c2 * cell * 0.9;
        a = 0.30 + line * 0.5 + beam * 0.5 + cell * 0.35;
    } else {
        let g = floor(m * 2.0);
        let loc = fract(m * 2.0) - 0.5;
        let bx = step(max(abs(loc.x), abs(loc.y)), 0.42);
        let sp = 0.12 + 0.3 * h21(vec2<f32>(g.x, 7.0));
        let v = fract(g.y / (size.y * 2.0) - t * sp * (1.0 - 0.5 * calm) + h21(vec2<f32>(g.x, 3.0)));
        let br = pow(1.0 - v, 3.0);
        col = mix(c1 * 0.28, c2 * 1.6, br);
        a = bx * (0.28 + 0.7 * br);
    }

    let rim = exp(-ed * 3.2);
    col += c2 * rim * 1.1;
    a = max(a, rim * 0.85);
    // scanlines, slower and fainter when calm
    col *= 0.88 + (0.12 - 0.06 * calm) * sin(m.y * 40.0 - t * 6.0 * (1.0 - 0.8 * calm));
    let fl = 1.0 - 0.22 * (1.0 - calm) * step(0.985, h21(vec2<f32>(floor(t * 12.0), 1.0)));
    // premultiplied: the light of it, over a darkening of what's behind
    let alpha = clamp(a * fl, 0.0, 1.0);
    return vec4<f32>(col * fl * gain * alpha, alpha * holo.extra.w);
}
