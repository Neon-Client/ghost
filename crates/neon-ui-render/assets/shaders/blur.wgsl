struct Push {
    param: vec2f,
    direction: vec2f,
    taps: array<vec4f, 4>,
    count: i32,
    flip: f32,
    center_weight: f32,
    padding: f32,
}

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

var<immediate> push: Push;

@group(0) @binding(0)
var source: texture_2d<f32>;

@group(0) @binding(1)
var linear_sampler: sampler;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));

    return VertexOutput(vec4f(uv * 2.0 - 1.0, 0.0, 1.0), uv);
}

@fragment
fn fs_downsample(vert: VertexOutput) -> @location(0) vec4f {
    let uv = vec2f(vert.uv.x, mix(vert.uv.y, 1.0 - vert.uv.y, push.flip));
    let off_a = push.param;
    let off_b = vec2f(push.param.x, -push.param.y);

    let center = textureSampleLevel(source, linear_sampler, uv, 0.0).rgb;
    let s1 = textureSampleLevel(source, linear_sampler, uv - off_a, 0.0).rgb;
    let s2 = textureSampleLevel(source, linear_sampler, uv + off_a, 0.0).rgb;
    let s3 = textureSampleLevel(source, linear_sampler, uv + off_b, 0.0).rgb;
    let s4 = textureSampleLevel(source, linear_sampler, uv - off_b, 0.0).rgb;

    return vec4f((center * 4.0 + s1 + s2 + s3 + s4) * 0.125, 1.0);
}

@fragment
fn fs_upsample(vert: VertexOutput) -> @location(0) vec4f {
    let uv = vec2f(vert.uv.x, mix(vert.uv.y, 1.0 - vert.uv.y, push.flip));
    let off_x = vec2f(push.param.x, 0.0);
    let off_y = vec2f(0.0, push.param.y);

    let center = textureSampleLevel(source, linear_sampler, uv, 0.0).rgb;
    let s1 = textureSampleLevel(source, linear_sampler, uv - off_x - off_y, 0.0).rgb;
    let s2 = textureSampleLevel(source, linear_sampler, uv + off_x - off_y, 0.0).rgb;
    let s3 = textureSampleLevel(source, linear_sampler, uv - off_x + off_y, 0.0).rgb;
    let s4 = textureSampleLevel(source, linear_sampler, uv + off_x + off_y, 0.0).rgb;

    return vec4f(center * 0.4 + (s1 + s2 + s3 + s4) * 0.15, 1.0);
}

@fragment
fn fs_gaussian(vert: VertexOutput) -> @location(0) vec4f {
    let uv = vec2f(vert.uv.x, mix(vert.uv.y, 1.0 - vert.uv.y, push.flip));
    var sum = textureSampleLevel(source, linear_sampler, uv, 0.0).rgb * push.center_weight;

    for (var i = 0; i < push.count; i++) {
        let pair = push.taps[i >> 1u];
        let tap = select(pair.xy, pair.zw, (i & 1) == 1);
        let offset = push.direction * tap.x;

        sum += (textureSampleLevel(source, linear_sampler, uv + offset, 0.0).rgb
            + textureSampleLevel(source, linear_sampler, uv - offset, 0.0).rgb) * tap.y;
    }

    return vec4f(sum, 1.0);
}
