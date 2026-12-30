struct Push {
    view_projection: mat4x4f,
    vertical: f32,
    padding: f32,
    viewport: vec2f,
}

struct VertexOutput {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) edge: f32,
    @location(2) half_width: f32,
}

var<immediate> push: Push;

const NEAR: f32 = 0.001;
const FEATHER: f32 = 1.0;

fn flipped(ndc: vec2f, w: f32) -> vec4f {
    return vec4f(ndc.x * w, ndc.y * w * push.vertical, w * 0.5, w);
}

@vertex
fn vs_main(
    @location(0) position: vec3f,
    @location(1) other: vec3f,
    @location(2) color: vec4f,
    @location(3) side: f32,
    @location(4) width: f32,
) -> VertexOutput {
    var near = push.view_projection * vec4f(position, 1.0);

    if side == 0.0 {
        return VertexOutput(flipped(near.xy / near.w, near.w), color, 0.0, 0.0);
    }

    var far = push.view_projection * vec4f(other, 1.0);

    if near.w < NEAR && far.w < NEAR {
        return VertexOutput(vec4f(0.0, 0.0, 2.0, 1.0), color, 0.0, 0.0);
    }

    if near.w < NEAR {
        near = mix(near, far, (NEAR - near.w) / (far.w - near.w));
    }

    if far.w < NEAR {
        far = mix(far, near, (NEAR - far.w) / (near.w - far.w));
    }

    let start = near.xy / near.w;
    let delta = (far.xy / far.w - start) * push.viewport;
    let length = length(delta);
    let direction = select(vec2f(1.0, 0.0), delta / length, length > 0.0001);
    let normal = vec2f(-direction.y, direction.x);
    let half_width = width * 0.5;
    let extent = half_width + FEATHER;
    let offset = normal * side * extent * 2.0 / push.viewport;

    let span = position - other;
    let reversed = span.x < 0.0 || (span.x == 0.0 && (span.y < 0.0 || (span.y == 0.0 && span.z < 0.0)));
    let orientation = select(1.0, -1.0, reversed);

    return VertexOutput(flipped(start + offset, near.w), color, side * orientation * extent, half_width);
}

@fragment
fn fs_main(vert: VertexOutput) -> @location(0) vec4f {
    if vert.half_width <= 0.0 {
        return vert.color;
    }

    let coverage = clamp(vert.half_width + 0.5 - abs(vert.edge), 0.0, 1.0);

    return vert.color * coverage;
}
