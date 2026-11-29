// Each shape is one instance: a quad around it, shaded by its gradient, its edges smoothed over a
// pixel. Colours are blended premultiplied, in the same (non-linear) space as a 2D canvas.

struct Globals {
    // The screen, in the logical pixels shapes are placed in.
    size: vec2<f32>,
    // One device pixel, in logical pixels: how wide edges blur.
    pixel: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> globals: Globals;

struct Shape {
    @location(0) a: vec2<f32>,
    @location(1) b: vec2<f32>,
    @location(2) color_a: vec4<f32>,
    @location(3) color_b: vec4<f32>,
    @location(4) width: f32,
    @location(5) alpha: f32,
    @location(6) kind: u32,
};

struct Fragment {
    @builtin(position) position: vec4<f32>,
    // Circle: from the centre. Line: along the line from a, and across it.
    @location(0) local: vec2<f32>,
    // Circle: (radius, unused). Line: (length, width).
    @location(1) extent: vec2<f32>,
    @location(2) color_a: vec4<f32>,
    @location(3) color_b: vec4<f32>,
    @location(4) alpha: f32,
    @location(5) @interpolate(flat) kind: u32,
};

const CORNERS = array<vec2<f32>, 6>(
    vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
    vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0),
);

@vertex
fn vertex(@builtin(vertex_index) index: u32, shape: Shape) -> Fragment {
    let corner = CORNERS[index];
    let margin = globals.pixel;
    var out: Fragment;
    var at: vec2<f32>;
    if shape.kind == 0u {
        let reach = shape.width + margin;
        out.local = corner * reach;
        out.extent = vec2(shape.width, 0.0);
        at = shape.a + out.local;
    } else {
        let span = shape.b - shape.a;
        let len = length(span);
        let along = select(vec2(1.0, 0.0), span / len, len > 0.0);
        let across = vec2(-along.y, along.x);
        let half = max(shape.width, margin) * 0.5 + margin;
        // Along from just before a to just past b; across, out to either side.
        let local = vec2(mix(-margin, len + margin, corner.x * 0.5 + 0.5), corner.y * half);
        out.local = local;
        out.extent = vec2(len, shape.width);
        at = shape.a + along * local.x + across * local.y;
    }
    out.position = vec4(at.x / globals.size.x * 2.0 - 1.0, 1.0 - at.y / globals.size.y * 2.0, 0.0, 1.0);
    out.color_a = shape.color_a;
    out.color_b = shape.color_b;
    out.alpha = shape.alpha;
    out.kind = shape.kind;
    return out;
}

fn premultiplied(color: vec4<f32>) -> vec4<f32> {
    return vec4(color.rgb * color.a, color.a);
}

// How much of a pixel lies inside an edge [distance] in from it.
fn inside(distance: f32) -> f32 {
    return clamp(distance / globals.pixel + 0.5, 0.0, 1.0);
}

@fragment
fn fragment(in: Fragment) -> @location(0) vec4<f32> {
    var t: f32;
    var coverage: f32;
    if in.kind == 0u {
        let radius = in.extent.x;
        let d = length(in.local);
        t = clamp(d / max(radius, 1e-6), 0.0, 1.0);
        coverage = inside(radius - d);
    } else {
        let len = in.extent.x;
        let width = in.extent.y;
        let drawn = max(width, globals.pixel);
        t = clamp(in.local.x / max(len, 1e-6), 0.0, 1.0);
        // A line thinner than a pixel shows as a fainter one-pixel line.
        coverage = inside(drawn * 0.5 - abs(in.local.y)) * min(width / globals.pixel, 1.0)
            * inside(in.local.x) * inside(len - in.local.x);
    }
    let color = mix(premultiplied(in.color_a), premultiplied(in.color_b), t);
    return color * in.alpha * coverage;
}
