// Everything that is not glass: fills, strokes, shadows, text, icons, images.

struct Shape {
    rect: vec4f,
    uv: vec4f,          // texture coords, or gradient direction in xy
    color: vec4f,
    color2: vec4f,
    radius: vec2f,
    stroke: f32,
    soft: f32,
    clip: vec4f,
    kind: u32,
    mask: u32,
    power: f32,
    pad: f32,
    extra: vec4f,       // two more shapes of a liquid
    extra2: vec4f,
};

@group(0) @binding(3) var<storage, read> shapes: array<Shape>;
@group(1) @binding(0) var glyphs: texture_2d<f32>;
@group(1) @binding(1) var sprites: texture_2d<f32>;
@group(2) @binding(0) var image: texture_2d<f32>;

const RRECT: u32 = 0u;
const GLYPH: u32 = 1u;
const SPRITE: u32 = 2u;
const IMAGE: u32 = 3u;
const ARC: u32 = 4u;
const LINE: u32 = 5u;
// The inside of glass drawn at half resolution: premultiplied, scaled up.
const HALF: u32 = 6u;
// Up to four round rectangles that run together: uv, color2, extra, extra2.
// rect is only the part to draw, and its edges are cut hard.
const LIQUID: u32 = 7u;
// One row of a pour: rows of different width in one piece. uv is the row,
// color2 how wide the ones above and below are and how far it has run into
// them, extra and extra2 two more drops it runs into. rect ends at the joints.
// stroke is 1 when the straight side is the right one.
const POUR: u32 = 8u;

fn drop_distance(p: vec2f, r: vec4f, radius: f32) -> f32 {
    let h = (r.zw - r.xy) * 0.5;
    let c = min(radius, min(h.x, h.y));
    let q = abs(p - (r.xy + r.zw) * 0.5) - h + c;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - c;
}

fn melt(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn liquid_distance(p: vec2f, a: vec4f, b: vec4f, c: vec4f, e: vec4f, look: vec2f) -> f32 {
    var d = drop_distance(p, a, look.x);
    if (b.z > b.x) { d = melt(d, drop_distance(p, b, look.x), look.y); }
    if (c.z > c.x) { d = melt(d, drop_distance(p, c, look.x), look.y); }
    if (e.z > e.x) { d = melt(d, drop_distance(p, e, look.x), look.y); }
    return d;
}

// Half a row, `t` inwards from its own end, `j` inwards from the joint.
fn pour_half(u: f32, t: f32, j: f32, w: f32, next: vec2f, r: f32) -> f32 {
    let q = vec2f(abs(u - w * 0.5) - w * 0.5, -t) + r;
    let alone = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
    if (next.y <= 0.0) { return alone; }
    let more = next.x - w;
    let c = max(min(r * 0.82, abs(more) * 0.5), 0.01);
    var side = u - w;
    if (more > 0.0) {
        // It flares out to the wider one.
        if (u > w + c) { side = j; }
        else if (j < c) { side = c - length(vec2f(u - w - c, j - c)); }
    } else if (more < 0.0) {
        if (u > next.x + c) {
            let k = vec2f(u - w, -j) + c;
            side = length(max(k, vec2f(0.0))) + min(max(k.x, k.y), 0.0) - c;
        } else {
            side = max(side, c - length(vec2f(u - next.x - c, j + c)));
        }
    }
    return mix(alone, max(side, -u), next.y);
}

fn pour_distance(p: vec2f, s: Shape) -> f32 {
    let a = s.uv;
    let w = a.z - a.x;
    let r = min(s.radius.x, min(w, a.w - a.y) * 0.5);
    let u = select(p.x - a.x, a.z - p.x, s.stroke > 0.5);
    var d = 0.0;
    if (p.y < (a.y + a.w) * 0.5) {
        d = pour_half(u, p.y - a.y, p.y - s.rect.y, w, s.color2.xz, r);
    } else {
        d = pour_half(u, a.w - p.y, s.rect.w - p.y, w, s.color2.yw, r);
    }
    if (s.extra.z > s.extra.x) { d = melt(d, drop_distance(p, s.extra, s.radius.x), s.radius.y); }
    if (s.extra2.z > s.extra2.x) { d = melt(d, drop_distance(p, s.extra2, s.radius.x), s.radius.y); }
    return d;
}

fn body_distance(p: vec2f, s: Shape) -> f32 {
    if (s.kind == POUR) { return pour_distance(p, s); }
    return liquid_distance(p, s.uv, s.color2, s.extra, s.extra2, s.radius);
}

struct VOut {
    @builtin(position) pos: vec4f,
    @location(0) p: vec2f,
    @location(1) t: vec2f,
    @location(2) @interpolate(flat) i: u32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    let s = shapes[ii];
    let c = quad_corner(vi);
    var lo = s.rect.xy;
    var hi = s.rect.zw;
    if (s.kind == LINE) {
        let r = s.stroke + 1.0;
        lo = min(s.rect.xy, s.rect.zw) - r;
        hi = max(s.rect.xy, s.rect.zw) + r;
    } else if (s.kind == RRECT || s.kind == ARC) {
        let e = s.soft * 2.5 + 1.0;
        lo -= e;
        hi += e;
    }
    var o: VOut;
    o.p = mix(lo, hi, c);
    o.t = mix(s.uv.xy, s.uv.zw, c);
    o.pos = to_ndc(o.p);
    o.i = ii;
    return o;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4f {
    let s = shapes[in.i];
    let p = in.p;
    var cov = 1.0;
    var color = s.color;
    let center = (s.rect.xy + s.rect.zw) * 0.5;
    let half = (s.rect.zw - s.rect.xy) * 0.5;

    if (s.kind == HALF) {
        let t = textureSampleLevel(image, samp, in.t, 0.0);
        return t * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
    }
    if (s.kind == LIQUID || s.kind == POUR) {
        let d = body_distance(p, s);
        if (d > 1.0) {
            return vec4f(0.0);
        }
        var fill = s.color;
        let rim = s.power;
        if (s.pad != 0.0 && d > -rim - 1.0) {
            let dx = body_distance(p + vec2f(1.0, 0.0), s) - d;
            let dy = body_distance(p + vec2f(0.0, 1.0), s) - d;
            // Inside a thin bridge the field is flat. That is no rim.
            let steep = length(vec2f(dx, dy));
            let edge = smoothstep(0.35, 0.85, steep);
            // Light from above, a bit from the left.
            let up = dot(vec2f(dx, dy) / max(steep, 1e-4), vec2f(-0.35, -0.937));
            if (s.pad > 0.0) {
                let light = s.pad * edge * edge_aa(-d - rim) * (0.38 + 0.62 * max(up, 0.0) + 0.22 * max(-up, 0.0));
                let a = fill.a + light * (1.0 - fill.a);
                fill = vec4f(mix(fill.rgb, vec3f(1.0), 1.0 - fill.a / max(a, 1e-4)), a);
            } else {
                let deep = smoothstep(-rim, 0.0, d);
                fill = vec4f(fill.rgb * (1.0 + s.pad * edge * deep * max(-up, 0.0)), fill.a);
            }
        }
        let a = fill.a * edge_aa(d) * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
        return vec4f(fill.rgb * a, a);
    }
    if (s.kind == GLYPH) {
        cov = textureSampleLevel(glyphs, samp, in.t, 0.0).r;
    } else if (s.kind == SPRITE) {
        let t = textureSampleLevel(sprites, samp, in.t, 0.0);
        color = vec4f(t.rgb / max(t.a, 1e-4), t.a * s.color.a);
    } else if (s.kind == LINE) {
        let a = s.rect.xy;
        let ab = s.rect.zw - a;
        let h = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-5), 0.0, 1.0);
        let d = length(p - a - ab * h) - s.stroke;
        cov = edge_aa(d);
    } else if (s.kind == ARC) {
        // radius.x = start angle, radius.y = sweep, round caps
        let q = p - center;
        let rr = min(half.x, half.y) - s.stroke;
        var ang = atan2(q.y, q.x) - s.radius.x;
        ang = ang - floor(ang / 6.2831853) * 6.2831853;
        var d: f32;
        if (ang <= s.radius.y) {
            d = abs(length(q) - rr) - s.stroke;
        } else {
            let e0 = vec2f(cos(s.radius.x), sin(s.radius.x)) * rr;
            let e = s.radius.x + s.radius.y;
            let e1 = vec2f(cos(e), sin(e)) * rr;
            d = min(length(q - e0), length(q - e1)) - s.stroke;
        }
        cov = edge_aa(d);
        // The round cap before the start keeps the start color.
        var at = clamp(ang / max(s.radius.y, 1e-3), 0.0, 1.0);
        if (ang > s.radius.y && 6.2831853 - ang < ang - s.radius.y) {
            at = 0.0;
        }
        color = mix(s.color, s.color2, at);
    } else {
        let d = sd_squircle(p - center, half, s.radius, s.power).x;
        if (s.stroke > 0.0) {
            cov = edge_aa(abs(d + s.stroke * 0.5) - s.stroke * 0.5);
        } else if (s.soft > 0.0) {
            cov = 1.0 / (1.0 + exp(d / (s.soft * 0.42)));
        } else {
            cov = edge_aa(d);
        }
        if (s.kind == IMAGE) {
            let texels = abs(s.uv.zw - s.uv.xy) * vec2f(textureDimensions(image));
            let ratio = texels / max(half * 2.0, vec2f(1.0));
            let lod = max(log2(max(max(ratio.x, ratio.y), 0.001)), 0.0);
            let t = textureSampleLevel(image, samp, in.t, lod);
            color = vec4f(t.rgb * s.color.rgb, t.a * s.color.a);
        } else {
            let t = clamp(dot((p - s.rect.xy) / max(half * 2.0, vec2f(1.0)), s.uv.xy), 0.0, 1.0);
            color = mix(s.color, s.color2, t);
        }
    }

    let a = color.a * cov * clip_coverage(s.clip, p) * mask_coverage(s.mask, p);
    return vec4f(color.rgb * a, a);
}
