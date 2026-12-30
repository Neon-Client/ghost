struct Push {
    screen_size: vec2f,
    vertical: f32,
    time: f32,
}

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) pos: vec2f,
    @location(2) world: vec2f,
    @location(3) @interpolate(flat) rect: vec4f,
    @location(4) @interpolate(flat) clip: vec4f,
    @location(5) @interpolate(flat) radii: vec4f,
    @location(6) @interpolate(flat) soft_mask: vec4f,
    @location(7) @interpolate(flat) extra: vec4f,
    @location(8) @interpolate(flat) colors: vec4<u32>,
    @location(9) @interpolate(flat) shading: vec4<u32>,
    @location(10) @interpolate(flat) metrics: vec4f,
    @location(11) @interpolate(flat) kind: u32,
    @location(12) @interpolate(flat) fill_lab: vec3f,
    @location(13) @interpolate(flat) fill_end_lab: vec3f,
}

const KIND_MASK: u32 = 15u;
const KIND_RECTANGLE: u32 = 0u;
const KIND_CIRCLE: u32 = 1u;
const KIND_TRIANGLE: u32 = 2u;
const KIND_GLYPH: u32 = 3u;
const KIND_FILLET: u32 = 4u;
const KIND_MERGED: u32 = 5u;
const KIND_IMAGE: u32 = 6u;
const GRADIENT_LINEAR: u32 = 0u;
const GRADIENT_FLOWING: u32 = 1u;
const GRADIENT_CLASSIC: u32 = 2u;
const GRADIENT_HUE: u32 = 3u;
const GRADIENT_SPAN: u32 = 4u;
const DITHER_FLAG: u32 = 16u;
const GLYPH_CACHED_FLAG: u32 = 32u;

const PI: f32 = 3.14159265359;
const SQUIRCLE_POWER: f32 = 3.0;
const SQUIRCLE_MIN_RADIUS: f32 = 2.0;
const CAPSULE_TOLERANCE: f32 = 0.01;
const SHADOW_SAMPLES: u32 = 6u;

const GLYPH_TEXTURE_SHIFT: u32 = 12u;
const GLYPH_TEXTURE_MASK: u32 = 4095u;
const GLYPH_MARGIN_PIXELS: f32 = 1.0;
const ATLAS_SIZE: f32 = 4096.0;
const RASTER_COLUMNS: u32 = 4u;
const RASTER_COLUMN_STEP: f32 = 0.25;
const RASTER_ROW_STEP: f32 = 0.0625;
const RASTER_FIRST_OFFSET: f32 = 1.5;

struct RasterOutput {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(flat) region: vec4f,
    @location(2) @interpolate(flat) slot_size: vec2f,
    @location(3) @interpolate(flat) band_offset: u32,
}

struct GlyphSamples {
    x: vec4f,
    y: vec4f,
    min_x: f32,
    min_y: f32,
    max_y: f32,
    inv_px_size_x: f32,
    px_size_x: f32,
}

var<immediate> push: Push;

@group(0) @binding(0)
var glyph_curves: texture_2d<u32>;

@group(0) @binding(1)
var glyph_bands: texture_2d<u32>;

@group(0) @binding(2)
var glyph_atlas: texture_2d<f32>;

@group(0) @binding(3)
var atlas_sampler: sampler;

@group(0) @binding(4)
var backdrop: texture_2d<f32>;

@group(0) @binding(5)
var image_atlas: texture_2d<f32>;

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) rect: vec4f,
    @location(1) clip: vec4f,
    @location(2) radii: vec4f,
    @location(3) fill: u32,
    @location(4) fill_end: u32,
    @location(5) outline: u32,
    @location(6) outline_width: f32,
    @location(7) shadow_color: u32,
    @location(8) shadow_radius: f32,
    @location(9) kind: u32,
    @location(10) soft_mask: vec4f,
    @location(11) extra: vec4f,
    @location(12) rotation: f32,
    @location(13) shadow_end: u32,
    @location(14) gradient: u32,
    @location(15) span: vec2f,
) -> VertexOutput {
    let size = rect.zw;
    let corner = vec2f(f32(vertex_index & 1u), f32(vertex_index >> 1u));

    var local = corner;
    let shape_kind = kind & KIND_MASK;
    if shape_kind == KIND_GLYPH && (kind & GLYPH_CACHED_FLAG) != 0u {
        local = mix(radii.xy, radii.zw, corner);
    } else if shape_kind == KIND_GLYPH {
        let margin = GLYPH_MARGIN_PIXELS / max(size, vec2f(0.0001));
        local = mix(-margin, 1.0 + margin, corner);
    } else if shadow_radius > 0.0 {
        let extent = (shadow_radius * 2.0 + abs(extra.zw)) / max(size, vec2f(0.0001));
        local = mix(-extent, 1.0 + extent, corner);
    } else if (shape_kind != KIND_RECTANGLE && shape_kind != KIND_IMAGE) || any(radii > vec4f(1e-6)) {
        let margin = vec2f(1.0) / max(size, vec2f(0.0001));
        local = mix(-margin, 1.0 + margin, corner);
    }

    let unrotated = rect.xy + local * size;
    let center = rect.xy + 0.5 * size;
    let offset = unrotated - center;
    let rotated = vec2f(
        offset.x * cos(rotation) - offset.y * sin(rotation),
        offset.x * sin(rotation) + offset.y * cos(rotation),
    );
    let world = center + rotated;
    let ndc = vec2f(
        2.0 * world.x / push.screen_size.x - 1.0,
        push.vertical * (1.0 - 2.0 * world.y / push.screen_size.y),
    );

    var fill_lab = vec3f(0.0);
    var fill_end_lab = vec3f(0.0);
    if fill != fill_end {
        fill_lab = srgb_to_oklab(unpack_color(fill).rgb);
        fill_end_lab = srgb_to_oklab(unpack_color(fill_end).rgb);
    }

    return VertexOutput(
        vec4f(ndc, 0.0, 1.0),
        local,
        (local - 0.5) * size,
        world,
        rect,
        clip,
        radii,
        soft_mask,
        extra,
        vec4<u32>(fill, fill_end, outline, 0u),
        vec4<u32>(shadow_color, shadow_end, gradient, 0u),
        vec4f(outline_width, shadow_radius, span),
        kind,
        fill_lab,
        fill_end_lab,
    );
}

@vertex
fn vs_glyph_raster(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) region: vec4f,
    @location(1) slot: vec4f,
    @location(2) band_offset: u32,
) -> RasterOutput {
    let corner = vec2f(f32(vertex_index & 1u), f32(vertex_index >> 1u));
    let pixel = slot.xy + corner * slot.zw;
    let ndc = vec2f(
        2.0 * pixel.x / push.screen_size.x - 1.0,
        push.vertical * (1.0 - 2.0 * pixel.y / push.screen_size.y),
    );

    return RasterOutput(vec4f(ndc, 0.0, 1.0), corner, region, slot.zw, band_offset);
}

@fragment
fn fs_glyph_raster(vert: RasterOutput) -> @location(0) vec4f {
    let region_size = vert.region.zw - vert.region.xy;
    let px_size = region_size / vert.slot_size;
    let center = vert.region.xy + vert.local * region_size;
    let column_px_size = vec2f(px_size.x * RASTER_COLUMN_STEP, px_size.y);

    var coverage = 0.0;
    for (var column = 0u; column < RASTER_COLUMNS; column++) {
        let offset = f32(column) - RASTER_FIRST_OFFSET;
        let column_center = center
            + vec2f(offset * RASTER_COLUMN_STEP, offset * RASTER_ROW_STEP) * px_size;

        coverage += evaluate_glyph(column_center, vert.band_offset, column_px_size);
    }

    return vec4f(coverage * 0.25, 0.0, 0.0, 1.0);
}

@fragment
fn fs_main_gamma(vert: VertexOutput) -> @location(0) vec4f {
    return render(vert);
}

@fragment
fn fs_main_linear(vert: VertexOutput) -> @location(0) vec4f {
    let color = render(vert);
    let straight = color.rgb / max(color.a, 1e-5);
    return vec4f(linear_from_gamma(straight) * color.a, color.a);
}

fn render(vert: VertexOutput) -> vec4f {
    let kind = vert.kind & KIND_MASK;
    if kind == KIND_GLYPH {
        return render_glyph(vert);
    }

    if kind == KIND_IMAGE {
        return render_image(vert);
    }

    let half_size = vert.rect.zw * 0.5;
    let radii = clamp(vert.radii, vec4f(0.0), vec4f(255.0));
    let outline_width = vert.metrics.x;
    let shadow_radius = vert.metrics.y;
    let is_rectangle = kind == KIND_RECTANGLE;

    let fill_start = unpack_color(vert.colors.x);
    let fill_end = unpack_color(vert.colors.y);
    let outline_color = unpack_color(vert.colors.z);
    let shadow_color = unpack_color(vert.shading.x);
    let shadow_end = unpack_color(vert.shading.y);
    let gradient = vert.shading.z;

    let has_outline = outline_width > 0.001 && outline_color.a > 0.0;
    let has_shadow = shadow_radius > 0.0 && (shadow_color.a > 0.0 || shadow_end.a > 0.0);

    var fill = fill_start;
    if vert.colors.x != vert.colors.y || gradient == GRADIENT_HUE {
        fill = evaluate_primary_fill(vert, gradient, fill_start, fill_end);

        if (vert.kind & DITHER_FLAG) != 0u {
            fill = vec4f(dither(vert.position.xy, fill.rgb), fill.a);
        }
    }

    var shadow_fill = shadow_color;
    if has_shadow && vert.shading.x != vert.shading.y {
        shadow_fill = evaluate_fill(vert, gradient, shadow_color, shadow_end);
    }

    var distance: f32;
    if kind == KIND_MERGED {
        distance = merged_distance(vert.pos, half_size, vert.extra, vert.radii);
    } else {
        distance = shape_distance(kind, vert.pos, half_size, radii, vert.extra);
    }
    let aa_width = max(fwidth(distance), 1e-4);
    var progress_coverage = 1.0;
    if kind == KIND_CIRCLE && vert.extra.x < 1.0 {
        progress_coverage = circle_progress_coverage(vert.pos, vert.extra.x);
    }

    let sharp_rect = is_rectangle && all(radii <= vec4f(1e-6));
    let outer_coverage = select(sdf_coverage(distance, aa_width), 1.0, sharp_rect && !has_shadow);

    var shape = layer(fill, outer_coverage);
    if has_outline {
        let inner_distance = distance + outline_width;
        let inner_coverage = sdf_coverage(inner_distance, aa_width);
        let outline_coverage = max(outer_coverage - inner_coverage, 0.0);
        shape = layer(fill, inner_coverage) + layer(outline_color, outline_coverage);
    }

    shape = shape * progress_coverage;

    let blur_alpha = f32((vert.kind >> 8u) & 255u) / 255.0;
    if blur_alpha > 0.0 {
        let backdrop_uv = vert.position.xy / push.screen_size;
        let blurred = textureSampleLevel(backdrop, atlas_sampler, backdrop_uv, 0.0).rgb;
        let under = vec4f(blurred, 1.0) * (outer_coverage * progress_coverage * blur_alpha);
        shape = shape + under * (1.0 - shape.a);
    }

    var result = shape;
    if has_shadow {
        let outside_coverage = 1.0 - sdf_coverage(distance, aa_width);
        let shadow_coverage = min(outside_coverage, 1.0 - shape.a);

        if shadow_coverage > 0.0 {
            let sigma = max(shadow_radius * 0.5, 1e-3);
            var opacity: f32;
            if is_rectangle {
                opacity = gaussian_box_coverage(
                    vert.pos - vert.extra.zw,
                    half_size,
                    select_corner_radius(vert.pos, radii),
                    sigma,
                );
            } else if kind == KIND_MERGED {
                opacity = merged_shadow_coverage(vert.pos, half_size, vert.extra, sigma);
            } else {
                opacity = gaussian_edge_coverage(distance, sigma);
            }

            result = shape + layer(shadow_fill, saturate(opacity)) * shadow_coverage;
        }
    }

    let soft_opacity = soft_mask_opacity(vert.soft_mask, vert.world.y);
    let clipped = any(vert.world < vert.clip.xy) || any(vert.world > vert.clip.zw);

    if clipped || soft_opacity <= 0.0 {
        discard;
    }

    return result * soft_opacity;
}

fn render_glyph(vert: VertexOutput) -> vec4f {
    let soft_opacity = soft_mask_opacity(vert.soft_mask, vert.world.y);
    let clipped = any(vert.world < vert.clip.xy) || any(vert.world > vert.clip.zw);

    if clipped || soft_opacity <= 0.0 {
        discard;
    }

    var coverage: f32;
    if (vert.kind & GLYPH_CACHED_FLAG) != 0u {
        coverage = cached_glyph_coverage(vert);
    } else {
        let px_size = 1.0 / max(vert.rect.zw, vec2f(0.0001));
        coverage = evaluate_glyph(vert.local, vert.colors.z, px_size);
    }

    let first = unpack_color(vert.colors.x);
    let second = unpack_color(vert.colors.y);
    var color = first;
    if vert.colors.x != vert.colors.y {
        color = evaluate_primary_fill(vert, vert.shading.z, first, second);
    }

    return layer(color, coverage) * soft_opacity;
}

fn render_image(vert: VertexOutput) -> vec4f {
    let soft_opacity = soft_mask_opacity(vert.soft_mask, vert.world.y);
    let clipped = any(vert.world < vert.clip.xy) || any(vert.world > vert.clip.zw);

    if clipped || soft_opacity <= 0.0 {
        discard;
    }

    let size = vert.extra.zw;
    let texel = vert.extra.xy + clamp(floor(vert.local * size), vec2f(0.0), size - 1.0);
    let sample = textureLoad(image_atlas, vec2<i32>(texel), 0);
    let radii = clamp(vert.radii, vec4f(0.0), vec4f(255.0));
    var coverage = 1.0;

    if any(radii > vec4f(1e-6)) {
        coverage = sdf_coverage(rectangle_sdf(vert.pos, vert.rect.zw * 0.5, radii), 1.0);
    }

    return layer(sample * unpack_color(vert.colors.x), coverage) * soft_opacity;
}

fn gradient_factor(vert: VertexOutput, gradient: u32) -> f32 {
    if gradient == GRADIENT_FLOWING {
        return flowing_noise_factor(vert.position.xy);
    }

    if gradient == GRADIENT_CLASSIC {
        return classic_noise_factor(vert.position.xy);
    }

    if gradient == GRADIENT_SPAN {
        let span = vert.metrics.zw;
        return (vert.world.y - span.x) / max(span.y - span.x, 1e-4);
    }

    return linear_gradient_factor(vert.local, vert.extra.xy);
}

fn evaluate_fill(vert: VertexOutput, gradient: u32, first: vec4f, second: vec4f) -> vec4f {
    if gradient == GRADIENT_HUE {
        return vec4f(hue_color(saturate(vert.local.x)), first.a);
    }

    return mix_oklab(first, second, gradient_factor(vert, gradient));
}

fn evaluate_primary_fill(vert: VertexOutput, gradient: u32, first: vec4f, second: vec4f) -> vec4f {
    if gradient == GRADIENT_HUE {
        return vec4f(hue_color(saturate(vert.local.x)), first.a);
    }

    let t = saturate(gradient_factor(vert, gradient));
    if t <= 0.0 {
        return first;
    }

    if t >= 1.0 {
        return second;
    }

    return vec4f(oklab_to_srgb(mix(vert.fill_lab, vert.fill_end_lab, t)), mix(first.a, second.a, t));
}

fn hue_color(hue: f32) -> vec3f {
    let k = vec3f(5.0, 3.0, 1.0);
    let p = (k + hue * 6.0) % vec3f(6.0);
    return vec3f(1.0) - clamp(min(p, vec3f(4.0) - p), vec3f(0.0), vec3f(1.0));
}

fn flowing_noise_hash(point: vec2f) -> f32 {
    var p = fract(point * vec2f(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

fn flowing_noise(p: vec2f) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);

    let a = flowing_noise_hash(i);
    let b = flowing_noise_hash(i + vec2f(1.0, 0.0));
    let c = flowing_noise_hash(i + vec2f(0.0, 1.0));
    let d = flowing_noise_hash(i + vec2f(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

fn rotate_noise(p: vec2f) -> vec2f {
    return vec2f(0.8 * p.x - 0.6 * p.y, 0.6 * p.x + 0.8 * p.y);
}

fn flowing_noise_fbm(point: vec2f) -> f32 {
    var p = point;
    var value = 0.5 * flowing_noise(p);
    p = rotate_noise(p) * 2.02 + vec2f(0.12, 0.34);
    value += 0.25 * flowing_noise(p);
    p = rotate_noise(p) * 2.03 + vec2f(0.45, 0.17);
    value += 0.125 * flowing_noise(p);
    return value / 0.875;
}

fn flowing_noise_factor(position: vec2f) -> f32 {
    let resolution = push.screen_size;
    let uv = (position - 0.5 * resolution) / max(resolution.y, 1.0);
    let t = push.time * 0.24;
    let p = uv * 6.0;
    let q = vec2f(
        flowing_noise_fbm(p + vec2f(0.0, t)),
        flowing_noise_fbm(p + vec2f(5.2, 1.3 - t * 0.6)),
    );
    let r = vec2f(
        flowing_noise_fbm(p + 1.5 * q + vec2f(1.7, 9.2) + 0.10 * t),
        flowing_noise_fbm(p + 1.5 * q + vec2f(8.3, 2.8) + 0.08 * t),
    );
    let broad = flowing_noise_fbm(p + 3.5 * r);
    let detail = flowing_noise_fbm(p * 1.65 - 1.8 * q + r + vec2f(t * 0.25, -t * 0.18));
    return smoothstep(0.20, 0.80, broad * 0.78 + detail * 0.22);
}

fn mod289_3(x: vec3f) -> vec3f {
    return x - floor(x * (1.0 / 289.0)) * 289.0;
}

fn mod289_4(x: vec4f) -> vec4f {
    return x - floor(x * (1.0 / 289.0)) * 289.0;
}

fn permute(x: vec4f) -> vec4f {
    return mod289_4(((x * 34.0) + 1.0) * x);
}

fn simplex_noise(v: vec3f) -> f32 {
    let c = vec2f(1.0 / 6.0, 1.0 / 3.0);
    let d = vec4f(0.0, 0.5, 1.0, 2.0);

    var i = floor(v + dot(v, c.yyy));
    let x0 = v - i + dot(i, c.xxx);

    let g = step(x0.yzx, x0.xyz);
    let l = 1.0 - g;
    let i1 = min(g.xyz, l.zxy);
    let i2 = max(g.xyz, l.zxy);

    let x1 = x0 - i1 + c.xxx;
    let x2 = x0 - i2 + c.yyy;
    let x3 = x0 - d.yyy;

    i = mod289_3(i);
    let p = permute(
        permute(permute(i.z + vec4f(0.0, i1.z, i2.z, 1.0)) + i.y + vec4f(0.0, i1.y, i2.y, 1.0))
            + i.x + vec4f(0.0, i1.x, i2.x, 1.0),
    );

    let n = 0.142857142857;
    let ns = n * d.wyz - d.xzx;

    let j = p - 49.0 * floor(p * ns.z * ns.z);

    let grid_x = floor(j * ns.z);
    let grid_y = floor(j - 7.0 * grid_x);

    let x = grid_x * ns.x + ns.yyyy;
    let y = grid_y * ns.x + ns.yyyy;
    let h = 1.0 - abs(x) - abs(y);

    let b0 = vec4f(x.xy, y.xy);
    let b1 = vec4f(x.zw, y.zw);

    let s0 = floor(b0) * 2.0 + 1.0;
    let s1 = floor(b1) * 2.0 + 1.0;
    let sh = -step(h, vec4f(0.0));

    let a0 = b0.xzyw + s0.xzyw * sh.xxyy;
    let a1 = b1.xzyw + s1.xzyw * sh.zzww;

    var p0 = vec3f(a0.xy, h.x);
    var p1 = vec3f(a0.zw, h.y);
    var p2 = vec3f(a1.xy, h.z);
    var p3 = vec3f(a1.zw, h.w);

    let norm = 1.79284291400159
        - 0.85373472095314 * vec4f(dot(p0, p0), dot(p1, p1), dot(p2, p2), dot(p3, p3));
    p0 *= norm.x;
    p1 *= norm.y;
    p2 *= norm.z;
    p3 *= norm.w;

    var m = max(0.6 - vec4f(dot(x0, x0), dot(x1, x1), dot(x2, x2), dot(x3, x3)), vec4f(0.0));
    m = m * m;
    return 42.0 * dot(m * m, vec4f(dot(p0, x0), dot(p1, x1), dot(p2, x2), dot(p3, x3)));
}

fn classic_noise_factor(position: vec2f) -> f32 {
    let size = push.screen_size;
    let x = position.x;
    let y = size.y - position.y;
    let noise = simplex_noise(vec3f(x / size.x * 11.0, y / size.y * 11.0, push.time * 0.4));
    return noise * 0.5 + 0.5;
}

fn merged_edges(index: u32) -> vec4f {
    return bitcast<vec4f>(textureLoad(glyph_bands, glyph_texel(index), 0));
}

fn exposed_corner_radii(
    first: u32,
    count: u32,
    index: u32,
    edges: vec4f,
    radius: f32,
) -> vec4f {
    var radii = vec4f(radius);

    if index > 0u {
        let previous = merged_edges(first + index - 1u);

        if previous.w >= edges.y - 0.001 {
            radii.x = clamp(previous.x - edges.x, 0.0, radius);
            radii.y = clamp(edges.z - previous.z, 0.0, radius);
        }
    }

    if index + 1u < count {
        let next = merged_edges(first + index + 1u);

        if edges.w >= next.y - 0.001 {
            radii.z = clamp(edges.z - next.z, 0.0, radius);
            radii.w = clamp(next.x - edges.x, 0.0, radius);
        }
    }

    return radii;
}

fn flush_corner_radii(radii: vec4f, edges: vec4f, size: vec2f, flush: vec4f) -> vec4f {
    var result = radii;

    if flush.x > 0.5 && edges.x <= 0.5 {
        result.x = 0.0;
        result.w = 0.0;
    }

    if flush.y > 0.5 && edges.y <= 0.5 {
        result.x = 0.0;
        result.y = 0.0;
    }

    if flush.z > 0.5 && edges.z >= size.x - 0.5 {
        result.y = 0.0;
        result.z = 0.0;
    }

    if flush.w > 0.5 && edges.w >= size.y - 0.5 {
        result.z = 0.0;
        result.w = 0.0;
    }

    return result;
}

fn merged_distance(pos: vec2f, half_size: vec2f, shape: vec4f, flush: vec4f) -> f32 {
    let first = u32(shape.x);
    let count = u32(shape.y);
    let point = pos + half_size;

    var closest = 1e20;
    var second = 1e20;
    var closest_radius = 0.0;
    var second_radius = 0.0;
    var closest_bounds = vec4f(0.0);
    var second_bounds = vec4f(0.0);

    for (var i = 0u; i < count; i++) {
        let edges = merged_edges(first + i);
        let extent = edges.zw - edges.xy;
        let radius = min(shape.z, min(extent.x, extent.y) * 0.5);
        let center = edges.xy + extent * 0.5;
        var radii = vec4f(radius);
        if shape.w > 0.0 {
            radii = exposed_corner_radii(first, count, i, edges, radius);
        }
        radii = flush_corner_radii(radii, edges, half_size * 2.0, flush);
        let distance = squircle_rect_sdf(point - center, extent * 0.5, radii);

        if distance < closest {
            second = closest;
            second_radius = closest_radius;
            second_bounds = closest_bounds;
            closest = distance;
            closest_radius = radius;
            closest_bounds = edges;
        } else if distance < second {
            second = distance;
            second_radius = radius;
            second_bounds = edges;
        }
    }

    let smoothness = min(shape.w, max(closest_radius, second_radius) * 2.0);
    if count > 1u && smoothness > 0.0001 {
        let blend = max(smoothness - abs(closest - second), 0.0) / smoothness;
        closest -= blend * blend * smoothness * 0.25;
    }

    if count > 1u {
        closest = max(closest, min(closest_bounds.x, second_bounds.x) - point.x);
        closest = max(closest, point.x - max(closest_bounds.z, second_bounds.z));
    }

    return closest;
}

fn merged_shadow_coverage(pos: vec2f, half_size: vec2f, shape: vec4f, sigma: f32) -> f32 {
    let first = u32(shape.x);
    let count = u32(shape.y);
    let point = pos + half_size;
    let reach = 3.0 * sigma;

    var coverage = 0.0;

    for (var i = 0u; i < count; i++) {
        let edges = merged_edges(first + i);
        let extent = edges.zw - edges.xy;
        let local = point - (edges.xy + extent * 0.5);

        if any(abs(local) - extent * 0.5 > vec2f(reach)) {
            continue;
        }

        let radius = min(shape.z, min(extent.x, extent.y) * 0.5);
        var radii = vec4f(radius);
        if shape.w > 0.0 {
            radii = exposed_corner_radii(first, count, i, edges, radius);
        }

        coverage += gaussian_box_coverage(
            local,
            extent * 0.5,
            select_corner_radius(local, radii),
            sigma,
        );
    }

    return saturate(coverage);
}

fn cached_glyph_coverage(vert: VertexOutput) -> f32 {
    let region = vert.radii;
    let atlas_rect = vert.extra;
    let fraction = (vert.local - region.xy) / max(region.zw - region.xy, vec2f(1e-6));
    let half_texel = vec2f(0.5 / ATLAS_SIZE);
    let uv = clamp(
        mix(atlas_rect.xy, atlas_rect.zw, fraction),
        atlas_rect.xy + half_texel,
        atlas_rect.zw - half_texel,
    );

    return textureSampleLevel(glyph_atlas, atlas_sampler, uv, 0.0).r;
}

fn glyph_texel(index: u32) -> vec2i {
    return vec2i(i32(index & GLYPH_TEXTURE_MASK), i32(index >> GLYPH_TEXTURE_SHIFT));
}

fn load_curve(index: u32) -> vec4u {
    return textureLoad(glyph_curves, glyph_texel(index), 0);
}

fn load_band_curve(index: u32) -> vec4u {
    return textureLoad(glyph_curves, glyph_texel(index), 0);
}

fn load_band_word(index: u32) -> u32 {
    let texel = textureLoad(glyph_bands, glyph_texel(index >> 2u), 0);
    return texel[index & 3u];
}

fn unpack_half(bits: u32) -> f32 {
    let sign = select(1.0, -1.0, (bits & 0x8000u) != 0u);
    let exponent = (bits >> 10u) & 31u;
    let mantissa = bits & 1023u;

    if exponent == 0u {
        return sign * f32(mantissa) * 5.9604645e-8;
    }

    return sign * bitcast<f32>(((exponent + 112u) << 23u) | (mantissa << 13u));
}

fn unpack_half2(bits: u32) -> vec2f {
    return vec2f(unpack_half(bits & 0xFFFFu), unpack_half(bits >> 16u));
}

fn unit_interval_mask(value: vec4f) -> vec4f {
    return step(vec4f(0.0), value) * (vec4f(1.0) - step(vec4f(1.0), value));
}

fn curve_winding_contributions(
    sample_x: vec4f,
    sample_y: vec4f,
    x_curve: vec4f,
    y_curve: vec3f,
    bbox: vec2f,
    inv_px_size_x: f32,
) -> vec4f {
    let a = y_curve.y;
    let b = y_curve.z;
    let c = vec4f(y_curve.x) - sample_y;
    let sample_mask = step(vec4f(bbox.x), sample_y)
        * step(sample_y, vec4f(bbox.y))
        * step(sample_x, vec4f(x_curve.w));

    if !any(sample_mask > vec4f(0.0)) {
        return vec4f(0.0);
    }

    if abs(a) < 1e-6 {
        if abs(b) <= 1e-6 {
            return vec4f(0.0);
        }

        let t = -c / b;
        let xt = (x_curve.z * t + x_curve.y) * t + x_curve.x;
        let coverage = clamp((xt - sample_x) * inv_px_size_x + 0.5, vec4f(0.0), vec4f(1.0));
        return coverage * sign(b) * sample_mask * unit_interval_mask(t);
    }

    let disc = b * b - 4.0 * a * c;
    let sqrt_d = sqrt(max(disc, vec4f(0.0)));
    let sgn = select(-1.0, 1.0, b >= 0.0);
    let inverse_a = 1.0 / a;
    let two_a = 2.0 * a;
    let q = -0.5 * (b + sgn * sqrt_d);
    let non_zero_q = abs(q) > vec4f(1e-7);
    let safe_q = select(vec4f(1.0), q, non_zero_q);
    let t1 = q * inverse_a;
    let t2 = c / safe_q;
    let xt1 = (x_curve.z * t1 + x_curve.y) * t1 + x_curve.x;
    let xt2 = (x_curve.z * t2 + x_curve.y) * t2 + x_curve.x;
    let root1 = clamp((xt1 - sample_x) * inv_px_size_x + 0.5, vec4f(0.0), vec4f(1.0))
        * sign(two_a * t1 + b)
        * unit_interval_mask(t1);
    let root2 = clamp((xt2 - sample_x) * inv_px_size_x + 0.5, vec4f(0.0), vec4f(1.0))
        * sign(two_a * t2 + b)
        * unit_interval_mask(t2)
        * select(vec4f(0.0), vec4f(1.0), non_zero_q);

    return (root1 + root2) * sample_mask * step(vec4f(0.0), disc);
}

fn accumulate_curve(
    curve: vec4u,
    samples: GlyphSamples,
    direction: f32,
    winding: ptr<function, vec4f>,
) -> bool {
    let bbox = unpack_half2(curve.w);
    if samples.max_y < bbox.x || samples.min_y > bbox.y {
        return true;
    }

    var c0 = unpack_half2(curve.x);
    var c1 = unpack_half2(curve.y);
    var c2 = unpack_half2(curve.z);
    c0.x *= direction;
    c1.x *= direction;
    c2.x *= direction;

    let max_curve_x_with_aa = max(c0.x, max(c1.x, c2.x)) + samples.px_size_x;
    if samples.min_x > max_curve_x_with_aa {
        return false;
    }

    let curve_a = c0.y - 2.0 * c1.y + c2.y;
    let curve_b = 2.0 * (c1.y - c0.y);
    let x_curve = vec4f(c0.x, 2.0 * (c1.x - c0.x), c0.x - 2.0 * c1.x + c2.x, max_curve_x_with_aa);
    let y_curve = vec3f(c0.y, curve_a, curve_b);

    *winding += curve_winding_contributions(
        samples.x,
        samples.y,
        x_curve,
        y_curve,
        bbox,
        samples.inv_px_size_x,
    );
    return true;
}

fn evaluate_glyph(p: vec2f, header: u32, px_size: vec2f) -> f32 {
    let band_count = load_band_word(header);
    let curve_start = load_band_word(header + 1u);
    let curve_count = load_band_word(header + 2u);

    let sample_y_bias = px_size.y * 1e-4;

    let samples = GlyphSamples(
        vec4f(p.x) + vec4f(-0.375, 0.125, 0.375, -0.125) * px_size.x,
        vec4f(p.y) + vec4f(-0.125, -0.375, 0.125, 0.375) * px_size.y + sample_y_bias,
        p.x - 0.375 * px_size.x,
        p.y - 0.375 * px_size.y + sample_y_bias,
        p.y + 0.375 * px_size.y + sample_y_bias,
        4.0 / px_size.x,
        px_size.x,
    );

    var winding = vec4f(0.0);
    let band_height = 1.0 / f32(band_count);

    if px_size.y > band_height * 0.5 {
        for (var i = curve_start; i < curve_start + curve_count; i++) {
            accumulate_curve(load_curve(i), samples, 1.0, &winding);
        }
    } else {
        let band = min(u32(max(p.y, 0.0) * f32(band_count)), band_count - 1u);
        let entry = header + 3u + band * 3u;
        let list_offset = load_band_word(entry);
        let list_count = load_band_word(entry + 1u);
        let split = bitcast<f32>(load_band_word(entry + 2u));

        let rightward = p.x > split;
        let direction = select(-1.0, 1.0, rightward);
        let ray_samples = GlyphSamples(
            select(-samples.x, samples.x, rightward),
            samples.y,
            select(
                -max(max(samples.x.x, samples.x.y), max(samples.x.z, samples.x.w)),
                samples.min_x,
                rightward,
            ),
            samples.min_y,
            samples.max_y,
            samples.inv_px_size_x,
            samples.px_size_x,
        );

        let first = select(list_offset + list_count, list_offset, rightward);

        for (var i = 0u; i < list_count; i++) {
            if !accumulate_curve(load_band_curve(first + i), ray_samples, direction, &winding) {
                break;
            }
        }
    }

    let sample_coverage = clamp(abs(winding), vec4f(0.0), vec4f(1.0));
    return dot(sample_coverage, vec4f(0.25));
}

fn layer(color: vec4f, coverage: f32) -> vec4f {
    let alpha = color.a * coverage;
    return vec4f(color.rgb * alpha, alpha);
}

fn sdf_coverage(distance: f32, width: f32) -> f32 {
    return clamp(0.5 - distance / width, 0.0, 1.0);
}

fn soft_mask_opacity(mask: vec4f, y: f32) -> f32 {
    let top = saturate((y - mask.x) / max(mask.y - mask.x, 1e-4));
    let bottom = saturate((mask.w - y) / max(mask.w - mask.z, 1e-4));
    return top * bottom;
}

fn shape_distance(
    kind: u32,
    pos: vec2f,
    half_size: vec2f,
    radii: vec4f,
    extra: vec4f,
) -> f32 {
    if kind == KIND_CIRCLE {
        let circle = ellipse_sdf(pos, half_size);
        if extra.y > 0.0 {
            let inner_radius = extra.y * min(half_size.x, half_size.y);
            return max(circle, inner_radius - length(pos));
        }

        return circle;
    }

    if kind == KIND_TRIANGLE {
        return triangle_sdf(pos, half_size);
    }

    let rectangle = rectangle_sdf(pos, half_size, radii);

    if kind == KIND_FILLET {
        let corner = u32(extra.x);
        let center = vec2f(
            select(1.0, -1.0, corner == 0u || corner == 3u),
            select(1.0, -1.0, corner == 0u || corner == 1u),
        ) * half_size;

        return max(rectangle, half_size.x * 2.0 - length(pos - center));
    }

    return rectangle;
}

fn select_corner_radius(p: vec2f, radii: vec4f) -> f32 {
    if p.y < 0.0 {
        return select(radii.y, radii.x, p.x < 0.0);
    }

    return select(radii.z, radii.w, p.x < 0.0);
}

fn superellipse_length(p: vec2f) -> f32 {
    return pow(dot(p * p, p), 1.0 / SQUIRCLE_POWER);
}

fn fast_length(p: vec2f) -> f32 {
    let length_squared = dot(p, p);
    return length_squared * inverseSqrt(max(length_squared, 1e-20));
}

fn rect_sdf(p: vec2f, half_size: vec2f) -> f32 {
    let q = abs(p) - half_size;
    return fast_length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0);
}

fn squircle_rect_sdf(p: vec2f, half_size: vec2f, radii: vec4f) -> f32 {
    let radius = select_corner_radius(p, radii);
    if radius <= 1e-6 {
        return rect_sdf(p, half_size);
    }

    let q = abs(p) - half_size + radius;
    let corner = max(q, vec2f(0.0));
    let corner_length = select(
        fast_length(corner),
        superellipse_length(corner),
        radius > SQUIRCLE_MIN_RADIUS,
    );

    return min(max(q.x, q.y), 0.0) + corner_length - radius;
}

fn capsule_sdf(p: vec2f, half_size: vec2f) -> f32 {
    let radius = min(half_size.x, half_size.y);
    let q = abs(p) - half_size + radius;
    return fast_length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn rectangle_sdf(p: vec2f, half_size: vec2f, radii: vec4f) -> f32 {
    let capsule_radius = min(half_size.x, half_size.y) - CAPSULE_TOLERANCE;
    if all(radii >= vec4f(capsule_radius)) {
        return capsule_sdf(p, half_size);
    }

    if all(radii <= vec4f(1e-6)) {
        return rect_sdf(p, half_size);
    }

    return squircle_rect_sdf(p, half_size, radii);
}

fn ellipse_sdf(p: vec2f, half_size: vec2f) -> f32 {
    if abs(half_size.x - half_size.y) < 1e-4 {
        return fast_length(p) - half_size.x;
    }

    let k0 = p / half_size;
    let k1 = p / (half_size * half_size);
    return (dot(k0, k0) - 1.0) / (2.0 * max(fast_length(k1), 1e-6));
}

fn triangle_sdf(point: vec2f, half_size: vec2f) -> f32 {
    let p = vec2f(abs(point.x), point.y);
    let a = vec2f(0.0, -half_size.y);
    let b = vec2f(half_size.x, half_size.y);

    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    let distance = max(length(pa - ba * h), p.y - half_size.y);

    let inside = p.y > a.y
        && (p.x * (b.y - a.y) < (p.y - a.y) * (b.x - a.x))
        && p.y < b.y;

    return select(distance, -distance, inside);
}

fn circle_progress_coverage(p: vec2f, progress: f32) -> f32 {
    let half_angle = progress * PI;
    let middle = vec2f(sin(half_angle), -cos(half_angle));
    let angle = atan2(middle.x * p.y - middle.y * p.x, dot(middle, p));
    let edge_distance = abs(angle) - half_angle;
    let aa_width = max(fwidth(edge_distance), 0.00001);
    let coverage = clamp(0.5 - edge_distance / aa_width, 0.0, 1.0);

    if progress >= 1.0 {
        return 1.0;
    }

    if progress <= 0.0 {
        return 0.0;
    }

    return coverage;
}

fn linear_gradient_factor(local: vec2f, direction: vec2f) -> f32 {
    if dot(direction, direction) <= 1e-8 {
        return 0.0;
    }

    let centered = local - 0.5;
    let extent = 0.5 * (abs(direction.x) + abs(direction.y));
    let projected = dot(centered, direction);
    return clamp(projected / (2.0 * extent) + 0.5, 0.0, 1.0);
}

fn dither(position: vec2f, rgb: vec3f) -> vec3f {
    let noise = fract(52.9829189 * fract(dot(position, vec2f(0.06711056, 0.00583715))));
    return rgb + ((noise + noise) - 1.0) * (1.0 / 16.0);
}

fn erf_approximation(x: vec2f) -> vec2f {
    let absolute = abs(x);
    let squared = absolute * absolute;
    var series = 1.0 + 0.278393 * absolute + 0.230389 * squared
        + 0.000972 * squared * absolute + 0.078108 * squared * squared;
    series *= series;
    series *= series;
    return sign(x) * (1.0 - 1.0 / series);
}

fn gaussian_cdf(x: f32, sigma: f32) -> f32 {
    return 0.5 + 0.5 * erf_approximation(vec2f(x / (1.41421356237 * sigma))).x;
}

fn gaussian_density(x: f32, sigma: f32) -> f32 {
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (2.50662827463 * sigma);
}

fn blurred_span(x: f32, half_width: f32, sigma: f32) -> f32 {
    let edges = erf_approximation(vec2f(x + half_width, x - half_width) / (1.41421356237 * sigma));
    return 0.5 * (edges.x - edges.y);
}

fn blurred_rounded_row(x: f32, y: f32, half_size: vec2f, corner: f32, sigma: f32) -> f32 {
    let into_corner = min(half_size.y - corner - abs(y), 0.0);
    let half_width = half_size.x - corner + sqrt(max(corner * corner - into_corner * into_corner, 0.0));
    return blurred_span(x, half_width, sigma);
}

fn gaussian_edge_coverage(signed_distance: f32, sigma: f32) -> f32 {
    return saturate(1.0 - gaussian_cdf(signed_distance, sigma));
}

fn gaussian_box_coverage(p: vec2f, half_size: vec2f, corner_radius: f32, sigma: f32) -> f32 {
    let corner = clamp(corner_radius, 0.0, min(half_size.x, half_size.y));

    if corner <= 1e-3 {
        return blurred_span(p.x, half_size.x, sigma) * blurred_span(p.y, half_size.y, sigma);
    }

    let start = clamp(-3.0 * sigma, p.y - half_size.y, p.y + half_size.y);
    let end = clamp(3.0 * sigma, p.y - half_size.y, p.y + half_size.y);
    let step = (end - start) / f32(SHADOW_SAMPLES);

    var offset = start + step * 0.5;
    var coverage = 0.0;

    for (var i = 0u; i < SHADOW_SAMPLES; i++) {
        coverage += blurred_rounded_row(p.x, p.y - offset, half_size, corner, sigma)
            * gaussian_density(offset, sigma)
            * step;
        offset += step;
    }

    return saturate(coverage);
}

fn srgb_to_oklab(color: vec3f) -> vec3f {
    let rgb = linear_from_gamma(color);
    var lms = vec3f(
        dot(rgb, vec3f(0.4122214708, 0.5363325363, 0.0514459929)),
        dot(rgb, vec3f(0.2119034982, 0.6806995451, 0.1073969566)),
        dot(rgb, vec3f(0.0883024619, 0.2817188376, 0.6299787005)),
    );
    lms = sign(lms) * pow(abs(lms), vec3f(1.0 / 3.0));
    return vec3f(
        dot(lms, vec3f(0.2104542553, 0.7936177850, -0.0040720468)),
        dot(lms, vec3f(1.9779984951, -2.4285922050, 0.4505937099)),
        dot(lms, vec3f(0.0259040371, 0.7827717662, -0.8086757660)),
    );
}

fn oklab_to_srgb(lab: vec3f) -> vec3f {
    var lms = vec3f(
        dot(lab, vec3f(1.0, 0.3963377774, 0.2158037573)),
        dot(lab, vec3f(1.0, -0.1055613458, -0.0638541728)),
        dot(lab, vec3f(1.0, -0.0894841775, -1.2914855480)),
    );
    lms = lms * lms * lms;
    let rgb = vec3f(
        dot(lms, vec3f(4.0767416621, -3.3077115913, 0.2309699292)),
        dot(lms, vec3f(-1.2684380046, 2.6097574011, -0.3413193965)),
        dot(lms, vec3f(-0.0041960863, -0.7034186147, 1.7076147010)),
    );
    return gamma_from_linear(saturate(rgb));
}

fn mix_oklab(first: vec4f, second: vec4f, weight: f32) -> vec4f {
    let t = saturate(weight);
    if t <= 0.0 {
        return first;
    }

    if t >= 1.0 {
        return second;
    }

    let rgb = oklab_to_srgb(mix(srgb_to_oklab(first.rgb), srgb_to_oklab(second.rgb), t));
    return vec4f(rgb, mix(first.a, second.a, t));
}

fn unpack_color(color: u32) -> vec4f {
    return vec4f(
        f32(color & 255u),
        f32((color >> 8u) & 255u),
        f32((color >> 16u) & 255u),
        f32((color >> 24u) & 255u),
    ) / 255.0;
}

fn linear_from_gamma(srgb: vec3f) -> vec3f {
    let cutoff = srgb < vec3f(0.04045);
    let lower = srgb / vec3f(12.92);
    let higher = pow((srgb + vec3f(0.055)) / vec3f(1.055), vec3f(2.4));
    return select(higher, lower, cutoff);
}

fn gamma_from_linear(linear: vec3f) -> vec3f {
    let cutoff = linear <= vec3f(0.0031308);
    let lower = linear * 12.92;
    let higher = 1.055 * pow(linear, vec3f(1.0 / 2.4)) - 0.055;
    return select(higher, lower, cutoff);
}
