// Puts the scene on a see-through window: the sheet with its rounded corners,
// and around it a shadow and nothing else.

struct Place {
    window: vec2f,      // size of the real window
    at: vec2f,          // where the scene goes in it
    size: vec2f,        // size of the scene
    radius: vec2f,
    body: vec4f,        // the sheet, in the scene
    power: f32,
    shadow: f32,
    soft: f32,
    drop: f32,
    desk: vec4f,        // where the picture of the desktop starts, and whether it is cut out
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(1) @binding(0) var<uniform> P: Place;
@group(2) @binding(0) var desktop: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    let c = vec2f(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let q = (P.at + c * P.size) / P.window * 2.0 - 1.0;
    return vec4f(q.x, -q.y, 0.0, 1.0);
}

// The distance of sd_squircle in common.wgsl.
fn outside(p: vec2f) -> f32 {
    let half = (P.body.zw - P.body.xy) * 0.5;
    let r = max(min(P.radius, half), vec2f(0.001));
    let q = abs(p - (P.body.xy + P.body.zw) * 0.5) - (half - r);
    if (q.x > 0.0 && q.y > 0.0) {
        let n = P.power;
        let u = q / r;
        let l = pow(pow(u.x, n) + pow(u.y, n), 1.0 / n);
        let k = pow(l, 1.0 - n);
        let g = vec2f(pow(u.x, n - 1.0), pow(u.y, n - 1.0)) * k / r;
        return (l - 1.0) / max(length(g), 1e-5);
    }
    let e = q - r;
    return max(e.x, e.y);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = pos.xy - P.at;
    if (P.desk.z > 0.5) {
        // Everything is drawn on a picture of the desktop. Where that did not
        // change, the real desktop shows. The mix is right for every share,
        // as both only differ where something was drawn.
        let c = textureLoad(src, vec2i(p), 0).rgb;
        let most = vec2i(textureDimensions(desktop)) - 1;
        let d = textureLoad(desktop, clamp(vec2i(floor(p + P.desk.xy)), vec2i(0), most), 0).rgb;
        let far = abs(c - d);
        let a = smoothstep(0.004, 0.016, max(far.x, max(far.y, far.z)));
        return vec4f(c * a, a);
    }
    let cover = smoothstep(0.72, -0.72, outside(p));
    let away = outside(p - vec2f(0.0, P.drop));
    // Reaches nothing at the end of the scene, so it has no visible border.
    let e = min(min(p.x, p.y), min(P.size.x - p.x, P.size.y - p.y));
    let shade = P.shadow / (1.0 + exp(away / max(P.soft * 0.42, 0.1))) * smoothstep(0.0, P.soft, e);
    let c = textureLoad(src, vec2i(p), 0).rgb;
    let n = fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))) - 0.5;
    let rgb = clamp(c + n / 255.0, vec3f(0.0), vec3f(1.0));
    return vec4f(rgb * cover, cover + shade * (1.0 - cover));
}
