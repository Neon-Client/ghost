struct Push {
    tile_uv: vec2f,
    grid: vec2i,
    cull_radius: i32,
    vertical: f32,
    resolution: vec2f,
    jump_distance: f32,
    outline_width: f32,
    axis: vec2i,
}

struct VertexOutput {
    @builtin(position) position: vec4f,
}

var<immediate> push: Push;

@group(0) @binding(0)
var source: texture_2d<f32>;

@group(0) @binding(1)
var mask: texture_2d<f32>;

@group(0) @binding(2)
var nearest_sampler: sampler;

@group(0) @binding(3)
var coverage: texture_2d<f32>;

@group(0) @binding(4)
var linear_sampler: sampler;

const INVALID_PX: vec2f = vec2f(1e18, 1e18);
const NO_SEED_DIST_SQ: f32 = 1e35;
const TILE_SIZE: f32 = 32.0;
const COVERAGE_TAPS: i32 = 16;

@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> VertexOutput {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));

    return VertexOutput(vec4f(uv * 2.0 - 1.0, 0.0, 1.0));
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

fn srgb_to_linear(color: vec3f) -> vec3f {
    let low = color / 12.92;
    let high = pow((color + 0.055) / 1.055, vec3f(2.4));

    return select(high, low, color <= vec3f(0.04045));
}

fn sample_texel(tex: texture_2d<f32>, coord: vec2i, inv_size: vec2f) -> vec4f {
    let uv = (vec2f(coord) + 0.5) * inv_size;
    return textureSampleLevel(tex, nearest_sampler, uv, 0.0);
}

fn load_mask_seed_px(tex: texture_2d<f32>, coord: vec2i, inv_size: vec2f) -> vec2f {
    let alpha = sample_texel(tex, coord, inv_size).a;
    if alpha < 0.001 {
        return INVALID_PX;
    }

    let uv = (vec2f(coord) + 0.5) * inv_size;
    return (round(uv * 65535.0) / 65535.0) * push.resolution;
}

fn load_jump_seed_px(coord: vec2i, inv_size: vec2f) -> vec2f {
    let uv = sample_texel(source, coord, inv_size).xy;
    if uv.x == 0.0 && uv.y == 0.0 {
        return INVALID_PX;
    }

    return uv * push.resolution;
}

fn nearer_seed(best: vec3f, seed_px: vec2f, current_px: vec2f) -> vec3f {
    let diff = seed_px - current_px;
    let dist_sq = dot(diff, diff);

    return select(best, vec3f(seed_px, dist_sq), dist_sq < best.z);
}

fn nearest_mask_seed(coord: vec2i) -> vec3f {
    let size = vec2i(push.resolution);
    let inv_size = 1.0 / push.resolution;
    let current_px = vec2f(coord);
    let step_width = max(i32(push.jump_distance), 1);

    var best = vec3f(INVALID_PX, 3.402823e38);

    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let sample_coord = clamp(coord + vec2i(x, y) * step_width, vec2i(0), size - vec2i(1));

            best = nearer_seed(best, load_mask_seed_px(source, sample_coord, inv_size), current_px);
        }
    }

    return best;
}

fn nearest_jump_seed(coord: vec2i) -> vec3f {
    let size = vec2i(push.resolution);
    let inv_size = 1.0 / push.resolution;
    let current_px = vec2f(coord);
    let step_width = max(i32(push.jump_distance), 1);

    var best = vec3f(INVALID_PX, 3.402823e38);

    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let sample_coord = clamp(coord + vec2i(x, y) * step_width, vec2i(0), size - vec2i(1));

            best = nearer_seed(best, load_jump_seed_px(sample_coord, inv_size), current_px);
        }
    }

    return best;
}

fn nearest_thin_seed(coord: vec2i) -> vec3f {
    let size = vec2i(push.resolution);
    let inv_size = 1.0 / push.resolution;
    let current_px = vec2f(coord);

    var best = vec3f(INVALID_PX, 3.402823e38);

    if sample_texel(mask, coord, inv_size).a > 0.0 {
        return best;
    }

    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let sample_coord = clamp(coord + vec2i(x, y), vec2i(0), size - vec2i(1));

            best = nearer_seed(best, load_mask_seed_px(mask, sample_coord, inv_size), current_px);
        }
    }

    return best;
}

fn seed_uv(seed: vec3f) -> vec2f {
    let inv_size = 1.0 / push.resolution;

    return select(seed.xy * inv_size, vec2f(0.0), seed.z > NO_SEED_DIST_SQ);
}

fn evaluate_outline(coord: vec2i, seed: vec3f) -> vec4f {
    if seed.z > NO_SEED_DIST_SQ {
        return vec4f(0.0);
    }

    let inv_size = 1.0 / push.resolution;
    let closest_seed = round(clamp(seed.xy * inv_size, vec2f(0.0), vec2f(1.0)) * 65535.0) / 65535.0;
    let mask_alpha = sample_texel(mask, coord, inv_size).a;
    if mask_alpha > 0.0 || (closest_seed.x == 0.0 && closest_seed.y == 0.0) {
        return vec4f(0.0);
    }

    let uv = (vec2f(coord) + 0.5) * inv_size;
    let dist = length((closest_seed - uv) * push.resolution);
    let result = clamp(push.outline_width - dist + 1.0, 0.0, 1.0);
    let has_seed = step(0.0001, closest_seed.x + closest_seed.y);
    let mask_color = textureSampleLevel(mask, nearest_sampler, closest_seed, 0.0).rgb;

    return vec4f(mask_color, result * has_seed);
}

fn outline_color(shape: vec4f) -> vec4f {
    return vec4f(shape.rgb * shape.a, shape.a);
}

fn emission_color(shape: vec4f) -> vec4f {
    let straight = clamp(shape.rgb, vec3f(0.0), vec3f(1.0));

    return vec4f(srgb_to_linear(straight) * shape.a, shape.a);
}

@fragment
fn fs_coverage(vert: VertexOutput) -> @location(0) vec4f {
    let origin = floor(vert.position.xy) * TILE_SIZE;
    let inv_size = 1.0 / push.resolution;

    var alpha = 0.0;

    for (var y = 0; y < COVERAGE_TAPS; y++) {
        for (var x = 0; x < COVERAGE_TAPS; x++) {
            let uv = (origin + vec2f(vec2i(x, y)) * 2.0 + 1.0) * inv_size;

            alpha += textureSampleLevel(source, linear_sampler, uv, 0.0).a;
        }
    }

    return vec4f(step(1e-6, alpha), 0.0, 0.0, 1.0);
}

@fragment
fn fs_coverage_dilate(vert: VertexOutput) -> @location(0) vec4f {
    let cell = vec2i(vert.position.xy);

    var covered = 0.0;

    for (var offset = -push.cull_radius; offset <= push.cull_radius; offset++) {
        let neighbour = clamp(cell + push.axis * offset, vec2i(0), push.grid - vec2i(1));

        covered = max(covered, textureLoad(source, neighbour, 0).r);
    }

    return vec4f(covered, 0.0, 0.0, 1.0);
}

@fragment
fn fs_jfa_mask(vert: VertexOutput) -> @location(0) vec4f {
    return vec4f(seed_uv(nearest_mask_seed(vec2i(vert.position.xy))), 0.0, 1.0);
}

@fragment
fn fs_jfa_jump(vert: VertexOutput) -> @location(0) vec4f {
    return vec4f(seed_uv(nearest_jump_seed(vec2i(vert.position.xy))), 0.0, 1.0);
}

@fragment
fn fs_jfa_outline(vert: VertexOutput) -> @location(0) vec4f {
    let coord = vec2i(vert.position.xy);

    return outline_color(evaluate_outline(coord, nearest_jump_seed(coord)));
}

@fragment
fn fs_jfa_emission(vert: VertexOutput) -> @location(0) vec4f {
    let coord = vec2i(vert.position.xy);

    return emission_color(evaluate_outline(coord, nearest_jump_seed(coord)));
}

@fragment
fn fs_thin_outline(vert: VertexOutput) -> @location(0) vec4f {
    let coord = vec2i(vert.position.xy);

    return outline_color(evaluate_outline(coord, nearest_thin_seed(coord)));
}

@fragment
fn fs_thin_emission(vert: VertexOutput) -> @location(0) vec4f {
    let coord = vec2i(vert.position.xy);

    return emission_color(evaluate_outline(coord, nearest_thin_seed(coord)));
}
