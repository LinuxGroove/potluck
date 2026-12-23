// The world behind a menu, softened and a little darker (`render::MenuBlur`):
// two rings of taps round each pixel, as wide as the window is tall allows.

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct MenuBlur {
    amount: f32,
    _a: f32,
    _b: f32,
    _c: f32,
};

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> blur: MenuBlur;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(screen_texture));
    let texel = 1.0 / size;
    let r = blur.amount * size.y / 1080.0 * 3.5;
    let centre = textureSample(screen_texture, screen_sampler, in.uv);
    // a lamp's glow is far brighter than the sky, so a few taps of it would
    // show as separate white blobs: every tap is held to a plain white
    var sum = vec4<f32>(min(centre.rgb, vec3<f32>(1.0)), centre.a) * 0.16;
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * 0.785398;
        let inner = vec2<f32>(cos(a), sin(a)) * r;
        let outer = vec2<f32>(cos(a + 0.392699), sin(a + 0.392699)) * r * 2.1;
        sum += vec4<f32>(min(textureSample(screen_texture, screen_sampler, in.uv + inner * texel).rgb, vec3<f32>(1.0)), 1.0) * 0.07;
        sum += vec4<f32>(min(textureSample(screen_texture, screen_sampler, in.uv + outer * texel).rgb, vec3<f32>(1.0)), 1.0) * 0.035;
    }
    let dim = 1.0 - 0.14 * blur.amount;
    let soft = max(sum.rgb * dim, vec3<f32>(0.0));
    // so smooth, a night sky's steps would show as bands: a still grain of
    // about one step of the screen's own hides them
    let grain = fract(52.9829189 * fract(dot(floor(in.position.xy), vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    return vec4<f32>(max(soft + grain * 2.2 / 255.0 * pow(soft, vec3<f32>(0.545)), vec3<f32>(0.0)), centre.a);
}
