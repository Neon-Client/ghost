struct Push {
    tile_uv: vec2f,
    grid: vec2i,
    cull_radius: i32,
    vertical: f32,
    texel: vec2f,
    inv_resolution: vec2f,
    scatter: f32,
    core_intensity: f32,
    bloom_intensity: f32,
    cutout: f32,
}

struct VertexOutput {
    @builtin(position) position: vec4f,
}

var<immediate> push: Push;

@group(0) @binding(0)
var source: texture_2d<f32>;

@group(0) @binding(1)
var detail: texture_2d<f32>;

@group(0) @binding(2)
var mask: texture_2d<f32>;

@group(0) @binding(3)
var linear_sampler: sampler;

@group(0) @binding(4)
var coverage: texture_2d<f32>;

const LUMA_WEIGHTS: vec3f = vec3f(0.2126, 0.7152, 0.0722);

fn linear_to_srgb(color: vec3f) -> vec3f {
    let clamped = max(color, vec3f(0.0));
    let low = clamped * 12.92;
    let high = 1.055 * pow(clamped, vec3f(1.0 / 2.4)) - 0.055;

    return select(high, low, clamped <= vec3f(0.0031308));
}

fn tent_sample(uv: vec2f, texel: vec2f) -> vec3f {
    var halo = textureSampleLevel(source, linear_sampler, uv, 0.0).rgb * 4.0;

    halo += (
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-1.0, 0.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(1.0, 0.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(0.0, -1.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(0.0, 1.0), 0.0).rgb
    ) * 2.0;

    halo +=
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-1.0, -1.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(1.0, -1.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-1.0, 1.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(1.0, 1.0), 0.0).rgb;

    return halo * 0.0625;
}

fn tone_map_bloom(hdr: vec3f) -> vec3f {
    let luma = dot(hdr, LUMA_WEIGHTS);
    let peak = max(hdr.r, max(hdr.g, hdr.b));
    let energy = max(luma, peak * 0.65);

    var desat = energy / (energy + 2.2);
    desat *= desat;

    let shaped = mix(hdr, vec3f(energy), desat * 0.88);

    return clamp(
        (shaped * (2.51 * shaped + 0.03)) / (shaped * (2.43 * shaped + 0.59) + 0.14),
        vec3f(0.0),
        vec3f(1.0),
    );
}

@vertex
fn vs_tiles(@builtin(vertex_index) index: u32) -> VertexOutput {
    let tile = i32(index / 6u);
    let vertex = index % 6u;
    let cell = vec2i(tile % push.grid.x, tile / push.grid.x);

    var covered = false;

    for (var y = -push.cull_radius; y <= push.cull_radius; y++) {
        for (var x = -push.cull_radius; x <= push.cull_radius; x++) {
            let neighbour = cell + vec2i(x, y);

            if all(neighbour >= vec2i(0)) && all(neighbour < push.grid) {
                covered = covered || textureLoad(coverage, neighbour, 0).r > 0.0;
            }
        }
    }

    if !covered {
        return VertexOutput(vec4f(2.0, 2.0, 2.0, 1.0));
    }

    let corner_index = select(vertex, vertex - 2u, vertex >= 3u);
    let corner = vec2f(f32(corner_index & 1u), f32(corner_index >> 1u));
    let uv = (vec2f(cell) + corner) * push.tile_uv;

    return VertexOutput(vec4f(uv.x * 2.0 - 1.0, (uv.y * 2.0 - 1.0) * push.vertical, 0.0, 1.0));
}

@fragment
fn fs_downsample(vert: VertexOutput) -> @location(0) vec4f {
    let uv = vert.position.xy * push.inv_resolution;
    let texel = push.texel;

    var color = textureSampleLevel(source, linear_sampler, uv, 0.0).rgb * 0.125;

    color += (
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-2.0, -2.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(2.0, -2.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-2.0, 2.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(2.0, 2.0), 0.0).rgb
    ) * 0.03125;

    color += (
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(0.0, -2.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-2.0, 0.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(2.0, 0.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(0.0, 2.0), 0.0).rgb
    ) * 0.0625;

    color += (
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-1.0, -1.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(1.0, -1.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(-1.0, 1.0), 0.0).rgb +
        textureSampleLevel(source, linear_sampler, uv + texel * vec2f(1.0, 1.0), 0.0).rgb
    ) * 0.125;

    return vec4f(color, 1.0);
}

@fragment
fn fs_upsample(vert: VertexOutput) -> @location(0) vec4f {
    let uv = vert.position.xy * push.inv_resolution;
    let halo = tent_sample(uv, push.texel);
    let blended = mix(textureSampleLevel(detail, linear_sampler, uv, 0.0).rgb, halo, push.scatter);

    return vec4f(blended, 1.0);
}

@fragment
fn fs_bloom_resolve(vert: VertexOutput) -> @location(0) vec4f {
    let uv = vert.position.xy * push.inv_resolution;
    var cutout_alpha = 1.0;

    if push.cutout > 0.5 {
        let mask_val = textureSampleLevel(mask, linear_sampler, uv, 0.0).a;
        cutout_alpha = 1.0 - smoothstep(0.8, 1.0, mask_val);

        if cutout_alpha <= 0.001 {
            return vec4f(0.0);
        }
    }

    let core = textureLoad(detail, vec2i(vert.position.xy), 0).rgb * push.core_intensity;
    let centre = textureSampleLevel(source, linear_sampler, uv, 0.0).rgb * push.bloom_intensity;

    if max(max(core.r, core.g), max(core.b, max(centre.r, max(centre.g, centre.b)))) <= 0.0001 {
        return vec4f(0.0);
    }

    let bloom = tent_sample(uv, push.texel) * push.bloom_intensity;
    let hdr = (core + bloom) * cutout_alpha;

    if max(hdr.r, max(hdr.g, hdr.b)) <= 0.0005 {
        return vec4f(0.0);
    }

    var mapped_srgb = linear_to_srgb(tone_map_bloom(hdr));
    var alpha = max(mapped_srgb.r, max(mapped_srgb.g, mapped_srgb.b));

    if alpha <= 0.002 {
        return vec4f(0.0);
    }

    let ign = fract(52.9829189 * fract(dot(vert.position.xy, vec2f(0.06711056, 0.00583715))));
    let dither = (ign - 0.5) / 255.0;

    mapped_srgb = clamp(mapped_srgb + dither * smoothstep(0.004, 0.02, alpha), vec3f(0.0), vec3f(1.0));
    alpha = max(mapped_srgb.r, max(mapped_srgb.g, mapped_srgb.b));

    return vec4f(mapped_srgb, alpha);
}

@fragment
fn fs_composite(vert: VertexOutput) -> @location(0) vec4f {
    let uv = vert.position.xy * push.inv_resolution;
    let sample = textureSampleLevel(source, linear_sampler, uv, 0.0);

    if sample.a <= 0.0 {
        discard;
    }

    return sample * push.core_intensity;
}
