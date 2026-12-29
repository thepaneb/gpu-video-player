
pub const BLIT_WGSL: &str = r#"
struct Params {
    src_size: vec2<f32>,
    dst_size: vec2<f32>,
    mode: u32,
    _pad: u32,
};

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> params: Params;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(3.0, 1.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 2.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(2.0, 0.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(positions[vid], 0.0, 1.0);
    out.uv = uvs[vid];
    return out;
}

fn sample_tex(coord: vec2<i32>) -> vec4<f32> {
    let c = clamp(coord, vec2<i32>(0), vec2<i32>(i32(params.src_size.x) - 1, i32(params.src_size.y) - 1));
    return textureLoad(tex, c, 0);
}

fn cubic_weights(x: f32, mode: u32) -> vec4<f32> {
    // mode 2 = Catmull-Rom, 3 = Mitchell, 4 = B-Spline
    let x2 = x * x;
    let x3 = x2 * x;
    var b: f32 = 0.0;
    var c: f32 = 0.5; // Catmull-Rom
    if (mode == 3u) { b = 1.0/3.0; c = 1.0/3.0; } // Mitchell
    if (mode == 4u) { b = 1.0; c = 0.0; } // B-Spline

    let p0 = ((12.0 - 9.0*b - 6.0*c)*x3 + (-18.0 + 12.0*b + 6.0*c)*x2 + (6.0 - 2.0*b)) / 6.0;
    let p1 = ((-b - 6.0*c)*x3 + (6.0*b + 30.0*c)*x2 + (-12.0*b - 48.0*c)*x + (8.0*b + 24.0*c)) / 6.0;
    // Use standard Mitchell-Netravali form split into 4 taps
    let t = x;
    let t2 = t*t;
    let t3 = t2*t;
    let w0 = (-1.0/6.0*b - c)*t3 + (0.5*b + 2.0*c)*t2 + (-0.5*b - c)*t + (1.0/6.0*b);
    let w1 = (1.0 - 1.0/3.0*b - c + 1.0)*0.0; // placeholder
    // easier explicit form:
    let a0 = (1.0/6.0)*( ( -b - 6.0*c )*t3 + ( 6.0*b + 30.0*c )*t2 + ( -12.0*b - 48.0*c )*t + ( 8.0*b + 24.0*c ) );
    // recompute cleanly
    let w_0 = ((-b - 6.0*c) * (1.0+t)*(1.0+t)*(1.0+t) + (6.0*b + 30.0*c)*(1.0+t)*(1.0+t) + (-12.0*b - 48.0*c)*(1.0+t) + (8.0*b + 24.0*c)) / 6.0;
    let w_1 = ((12.0 - 9.0*b - 6.0*c) * (t)*(t)*(t) + (-18.0 + 12.0*b + 6.0*c)*(t)*(t) + (6.0 - 2.0*b)) / 6.0;
    let s = 1.0 - t;
    let w_2 = ((12.0 - 9.0*b - 6.0*c) * (s)*(s)*(s) + (-18.0 + 12.0*b + 6.0*c)*(s)*(s) + (6.0 - 2.0*b)) / 6.0;
    let w_3 = ((-b - 6.0*c) * (1.0+s)*(1.0+s)*(1.0+s) + (6.0*b + 30.0*c)*(1.0+s)*(1.0+s) + (-12.0*b - 48.0*c)*(1.0+s) + (8.0*b + 24.0*c)) / 6.0;
    return vec4<f32>(w_0, w_1, w_2, w_3);
}

fn cubic_sample(uv: vec2<f32>, mode: u32) -> vec4<f32> {
    let pos = uv * params.src_size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(pos));
    let f = fract(pos);
    let wx = cubic_weights(f.x, mode);
    let wy = cubic_weights(f.y, mode);
    var color = vec4<f32>(0.0);
    for (var j: i32 = -1; j <= 2; j = j + 1) {
        let row = sample_tex(base + vec2<i32>(-1, j)) * wx.x
                + sample_tex(base + vec2<i32>( 0, j)) * wx.y
                + sample_tex(base + vec2<i32>( 1, j)) * wx.z
                + sample_tex(base + vec2<i32>( 2, j)) * wx.w;
        var wyj: f32 = 0.0;
        if (j == -1) { wyj = wy.x; }
        else if (j == 0) { wyj = wy.y; }
        else if (j == 1) { wyj = wy.z; }
        else { wyj = wy.w; }
        color = color + row * wyj;
    }
    return clamp(color, vec4<f32>(0.0), vec4<f32>(1.0));
}

fn sinc(x: f32) -> f32 {
    let ax = abs(x);
    if (ax < 0.0001) { return 1.0; }
    let px = 3.14159265359 * x;
    return sin(px) / px;
}

fn lanczos(x: f32, a: f32) -> f32 {
    let ax = abs(x);
    if (ax >= a) { return 0.0; }
    return sinc(x) * sinc(x / a);
}

fn lanczos_sample(uv: vec2<f32>, a: f32) -> vec4<f32> {
    let pos = uv * params.src_size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(pos));
    let f = fract(pos);
    let lo = i32(-a) + 1;
    let hi = i32(a);
    var color = vec4<f32>(0.0);
    var wsum: f32 = 0.0;
    for (var j: i32 = lo; j <= hi; j = j + 1) {
        let wy = lanczos(f.y - f32(j), a);
        for (var i: i32 = lo; i <= hi; i = i + 1) {
            let wx = lanczos(f.x - f32(i), a);
            let w = wx * wy;
            color = color + sample_tex(base + vec2<i32>(i, j)) * w;
            wsum = wsum + w;
        }
    }
    if (abs(wsum) > 0.00001) { color = color / wsum; }
    return clamp(color, vec4<f32>(0.0), vec4<f32>(1.0));
}

fn hermite(t: f32) -> f32 {
    let t2 = t * t;
    return t2 * (3.0 - 2.0 * t);
}

fn hermite_sample(uv: vec2<f32>) -> vec4<f32> {
    // smoothstep between bilinear taps
    let pos = uv * params.src_size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(pos));
    let f = fract(pos);
    let fx = hermite(f.x);
    let fy = hermite(f.y);
    let c00 = sample_tex(base + vec2<i32>(0,0));
    let c10 = sample_tex(base + vec2<i32>(1,0));
    let c01 = sample_tex(base + vec2<i32>(0,1));
    let c11 = sample_tex(base + vec2<i32>(1,1));
    let top = mix(c00, c10, fx);
    let bot = mix(c01, c11, fx);
    return mix(top, bot, fy);
}

fn spline16_sample(uv: vec2<f32>) -> vec4<f32> {
    let pos = uv * params.src_size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(pos));
    let f = fract(pos);
    let wx = spline16_weights(f.x);
    let wy = spline16_weights(f.y);
    var color = vec4<f32>(0.0);
    for (var j: i32 = -1; j <= 2; j = j + 1) {
        let row = sample_tex(base + vec2<i32>(-1, j)) * wx.x
                + sample_tex(base + vec2<i32>( 0, j)) * wx.y
                + sample_tex(base + vec2<i32>( 1, j)) * wx.z
                + sample_tex(base + vec2<i32>( 2, j)) * wx.w;
        var wyj: f32 = 0.0;
        if (j == -1) { wyj = wy.x; } else if (j == 0) { wyj = wy.y; } else if (j == 1) { wyj = wy.z; } else { wyj = wy.w; }
        color = color + row * wyj;
    }
    return clamp(color, vec4<f32>(0.0), vec4<f32>(1.0));
}

fn spline36_weight(x: f32) -> f32 {
    let ax = abs(x);
    if (ax < 1.0) {
        return ((13.0/11.0)*ax - (453.0/209.0))*ax*ax + 1.0;
    } else if (ax < 2.0) {
        return ((-6.0/11.0)*(ax-1.0) + (270.0/209.0))*(ax-1.0)*(ax-1.0) - (156.0/209.0)*(ax-1.0) - 3.0/209.0;
    } else if (ax < 3.0) {
        return ((1.0/11.0)*(ax-2.0) - (45.0/209.0))*(ax-2.0)*(ax-2.0) + (26.0/209.0)*(ax-2.0) - 1.0/209.0;
    }
    return 0.0;
}

fn spline36_sample(uv: vec2<f32>) -> vec4<f32> {
    let pos = uv * params.src_size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(pos));
    let f = fract(pos);
    var color = vec4<f32>(0.0);
    var wsum: f32 = 0.0;
    for (var j: i32 = -2; j <= 3; j = j + 1) {
        let wy = spline36_weight(f.y - f32(j));
        for (var i: i32 = -2; i <= 3; i = i + 1) {
            let wx = spline36_weight(f.x - f32(i));
            let w = wx * wy;
            color = color + sample_tex(base + vec2<i32>(i, j)) * w;
            wsum = wsum + w;
        }
    }
    if (abs(wsum) > 0.00001) { color = color / wsum; }
    return clamp(color, vec4<f32>(0.0), vec4<f32>(1.0));
}

fn spline16_weights(x: f32) -> vec4<f32> {
    // x is frac in [0,1], weights for taps at -1,0,1,2
    let x1 = 1.0 + x;
    let x2 = x;
    let x3 = 1.0 - x;
    let x4 = 2.0 - x;
    let w0 = ((-1.0/3.0)*x1 + 1.0) * x1 * x1 - (2.0/3.0);
    let w1 = ((1.0)*x2 - 2.0) * x2 * x2 + (4.0/3.0);
    let w2 = ((1.0)*x3 - 2.0) * x3 * x3 + (4.0/3.0);
    let w3 = ((-1.0/3.0)*x4 + 1.0) * x4 * x4 - (2.0/3.0);
    // fallback to a simple spline approximation
    let a = -1.0/3.0;
    let t = x;
    let w_0 = a*t*t*t - 2.0*a*t*t + a*t;
    let w_1 = (a+2.0)*t*t*t - (a+3.0)*t*t + 1.0;
    let s = 1.0 - t;
    let w_2 = (a+2.0)*s*s*s - (a+3.0)*s*s + 1.0;
    let w_3 = a*s*s*s - 2.0*a*s*s + a*s;
    return vec4<f32>(w_0, w_1, w_2, w_3);
}

fn nearest_sample(uv: vec2<f32>) -> vec4<f32> {
    let pos = uv * params.src_size;
    let coord = vec2<i32>(clamp(floor(pos), vec2<f32>(0.0), params.src_size - vec2<f32>(1.0)));
    return textureLoad(tex, coord, 0);
}

fn sharpen_sample(uv: vec2<f32>) -> vec4<f32> {
    // bilinear upscale + simple CAS-like sharpen
    let base = textureSample(tex, samp, uv);
    let p = vec2<i32>(floor(uv * params.src_size));
    let b = sample_tex(p + vec2<i32>(0,-1)).rgb;
    let d = sample_tex(p + vec2<i32>(-1,0)).rgb;
    let f = sample_tex(p + vec2<i32>(1,0)).rgb;
    let h = sample_tex(p + vec2<i32>(0,1)).rgb;
    let e = base.rgb;
    let mn = min(min(min(b,d), min(f,h)), e);
    let mx = max(max(max(b,d), max(f,h)), e);
    let w = max(vec3<f32>(0.0), min(mn, vec3<f32>(1.0) - mx) / max(mx, vec3<f32>(0.0001)));
    let w2 = sqrt(w) * (-0.2);
    let outc = (b*w2 + d*w2 + f*w2 + h*w2 + e) / (vec3<f32>(1.0) + 4.0*w2);
    return vec4<f32>(clamp(outc, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

fn lum(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.299, 0.587, 0.114)); }

fn anime4k_lite(uv: vec2<f32>) -> vec4<f32> {
    // Simplified Anime4K-style: bilinear base + gradient push
    let base = textureSample(tex, samp, uv).rgb;
    let p = vec2<i32>(floor(uv * params.src_size));
    let a = sample_tex(p + vec2<i32>(-1,-1)).rgb;
    let b = sample_tex(p + vec2<i32>(0,-1)).rgb;
    let c = sample_tex(p + vec2<i32>(1,-1)).rgb;
    let d = sample_tex(p + vec2<i32>(-1,0)).rgb;
    let e = base;
    let f = sample_tex(p + vec2<i32>(1,0)).rgb;
    let g = sample_tex(p + vec2<i32>(-1,1)).rgb;
    let h = sample_tex(p + vec2<i32>(0,1)).rgb;
    let i = sample_tex(p + vec2<i32>(1,1)).rgb;
    // gradient
    let gx = (-1.0*lum(a) + 1.0*lum(c) - 2.0*lum(d) + 2.0*lum(f) - 1.0*lum(g) + 1.0*lum(i));
    let gy = (-1.0*lum(a) - 2.0*lum(b) - 1.0*lum(c) + 1.0*lum(g) + 2.0*lum(h) + 1.0*lum(i));
    let grad = sqrt(gx*gx + gy*gy);
    // local min/max clamp
    let mn = min(min(min(a,b),min(c,d)), min(min(f,g),min(h,i)));
    let mx = max(max(max(a,b),max(c,d)), max(max(f,g),max(h,i)));
    let blur = (a+b+c+d+e+f+g+h+i) / 9.0;
    let edge = e + (e - blur) * clamp(grad * 1.5, 0.0, 0.8);
    let outc = clamp(edge, mn, mx);
    return vec4<f32>(clamp(mix(base, outc, 0.75), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

fn xbr_lite(uv: vec2<f32>) -> vec4<f32> {
    // Simplified xBR-like edge-directed interpolation
    let pos = uv * params.src_size - vec2<f32>(0.5);
    let base = vec2<i32>(floor(pos));
    let f = fract(pos);
    let a = sample_tex(base + vec2<i32>(0,-1)).rgb;
    let b = sample_tex(base + vec2<i32>(1,-1)).rgb;
    let c = sample_tex(base + vec2<i32>(-1,0)).rgb;
    let d = sample_tex(base + vec2<i32>(0,0)).rgb;
    let e = sample_tex(base + vec2<i32>(1,0)).rgb;
    let fpx = sample_tex(base + vec2<i32>(2,0)).rgb;
    let g = sample_tex(base + vec2<i32>(-1,1)).rgb;
    let h = sample_tex(base + vec2<i32>(0,1)).rgb;
    let i = sample_tex(base + vec2<i32>(1,1)).rgb;
    let j = sample_tex(base + vec2<i32>(2,1)).rgb;
    let k = sample_tex(base + vec2<i32>(0,2)).rgb;
    let l = sample_tex(base + vec2<i32>(1,2)).rgb;

    let wd1 = abs(lum(d)-lum(i)) + abs(lum(h)-lum(e)) + abs(lum(h)-lum(b)) + abs(lum(e)-lum(k)) + 4.0*abs(lum(e)-lum(h));
    let wd2 = abs(lum(c)-lum(h)) + abs(lum(d)-lum(l)) + abs(lum(d)-lum(a)) + abs(lum(g)-lum(e)) + 4.0*abs(lum(d)-lum(e));

    var outc = mix(mix(d, e, f.x), mix(h, i, f.x), f.y); // bilinear base
    if (wd1 < wd2) {
        let edge = mix(e, h, 0.5);
        let t = clamp((wd2 - wd1) * 2.0, 0.0, 1.0);
        let cond = (1.0 - f.x) + (1.0 - f.y);
        if (cond < 1.5) { outc = mix(outc, edge, t * 0.6); }
    } else if (wd2 < wd1) {
        let edge = mix(d, i, 0.5);
        let t = clamp((wd1 - wd2) * 2.0, 0.0, 1.0);
        let cond = f.x + f.y;
        if (cond < 1.5) { outc = mix(outc, edge, t * 0.6); }
    }
    return vec4<f32>(clamp(outc, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    if (params.mode == 0u) { return nearest_sample(uv); }
    if (params.mode == 1u) { return textureSample(tex, samp, uv); }
    if (params.mode == 2u || params.mode == 3u || params.mode == 4u) { return cubic_sample(uv, params.mode); }
    if (params.mode == 5u) { return lanczos_sample(uv, 2.0); }
    if (params.mode == 6u) { return lanczos_sample(uv, 3.0); }
    if (params.mode == 7u) { return lanczos_sample(uv, 4.0); }
    if (params.mode == 8u) { return hermite_sample(uv); }
    if (params.mode == 9u) { return spline16_sample(uv); }
    if (params.mode == 10u) { return spline36_sample(uv); }
    if (params.mode == 11u) { return sharpen_sample(uv); }
    if (params.mode == 12u) { return anime4k_lite(uv); }
    if (params.mode == 13u) { return xbr_lite(uv); }
    return textureSample(tex, samp, uv);
}
"#;

pub const FSR_EASU_WGSL: &str = r#"
struct Params {
    src_size: vec2<f32>,
    dst_size: vec2<f32>,
    mode: u32,
    _pad: u32,
};
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> params: Params;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, };
@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(vec2<f32>(-1.0,-3.0), vec2<f32>(-1.0,1.0), vec2<f32>(3.0,1.0));
    var uvs = array<vec2<f32>, 3>(vec2<f32>(0.0,2.0), vec2<f32>(0.0,0.0), vec2<f32>(2.0,0.0));
    var out: VsOut; out.pos = vec4<f32>(positions[vid], 0.0, 1.0); out.uv = uvs[vid]; return out;
}
fn load_rgb(p: vec2<i32>) -> vec3<f32> {
    let c = clamp(p, vec2<i32>(0), vec2<i32>(i32(params.src_size.x)-1, i32(params.src_size.y)-1));
    return textureLoad(tex, c, 0).rgb;
}
fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.299, 0.587, 0.114)); }
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let p = uv * params.src_size - vec2<f32>(0.5);
    let ip = vec2<i32>(floor(p));
    let f = fract(p);
    let a = load_rgb(ip + vec2<i32>(-1,-1)); let b = load_rgb(ip + vec2<i32>(0,-1)); let c = load_rgb(ip + vec2<i32>(1,-1));
    let d = load_rgb(ip + vec2<i32>(-1, 0)); let e = load_rgb(ip + vec2<i32>(0, 0)); let f_ = load_rgb(ip + vec2<i32>(1,0)); let g = load_rgb(ip + vec2<i32>(2,0));
    let h = load_rgb(ip + vec2<i32>(-1, 1)); let i = load_rgb(ip + vec2<i32>(0, 1)); let j = load_rgb(ip + vec2<i32>(1,1)); let k = load_rgb(ip + vec2<i32>(2,1));
    let l = load_rgb(ip + vec2<i32>( 0, 2)); let m = load_rgb(ip + vec2<i32>(1, 2));
    let la=luma(a); let lc=luma(c); let ld=luma(d); let le=luma(e); let lf=luma(f_); let lg=luma(g);
    let lh=luma(h); let li=luma(i); let lj=luma(j); let lk=luma(k); let ll=luma(l); let lm=luma(m);
    let dir_x = (lc + lg + lk + lm) - (la + ld + lh + ll);
    let dir_y = (ll + li + lj + lm) - (la + luma(b) + lc + lk);
    let dir = vec2<f32>(dir_x, dir_y);
    let len = max(abs(dir.x) + abs(dir.y), 0.0001);
    let ndir = dir / len;
    let pp = f - vec2<f32>(0.5);
    let w00 = (1.0-f.x)*(1.0-f.y); let w10 = f.x*(1.0-f.y); let w01 = (1.0-f.x)*f.y; let w11 = f.x*f.y;
    var color = e*w00 + f_*w10 + i*w01 + j*w11;
    let neg = clamp(-dot(pp, ndir) * 2.0, 0.0, 1.0);
    let posw = clamp(dot(pp, ndir) * 2.0, 0.0, 1.0);
    let edge_color_neg = (d + e + h + i) * 0.25;
    let edge_color_pos = (f_ + g + j + k) * 0.25;
    let lob = 0.5 * (neg * edge_color_neg + posw * edge_color_pos);
    let amount = clamp(len * 0.15, 0.0, 0.5);
    color = mix(color, color * 0.5 + lob, amount);
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

pub const FSR_RCAS_WGSL: &str = r#"
struct Params {
    src_size: vec2<f32>,
    dst_size: vec2<f32>,
    sharpness: f32,
    _pad: u32,
};
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> params: Params;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, };
@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(vec2<f32>(-1.0,-3.0), vec2<f32>(-1.0,1.0), vec2<f32>(3.0,1.0));
    var uvs = array<vec2<f32>, 3>(vec2<f32>(0.0,2.0), vec2<f32>(0.0,0.0), vec2<f32>(2.0,0.0));
    var out: VsOut; out.pos = vec4<f32>(positions[vid], 0.0, 1.0); out.uv = uvs[vid]; return out;
}
fn load_rgb(p: vec2<i32>) -> vec3<f32> {
    let dims = vec2<i32>(textureDimensions(tex));
    let c = clamp(p, vec2<i32>(0), dims - vec2<i32>(1,1));
    return textureLoad(tex, c, 0).rgb;
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // Use actual pixel position so this works with viewports (split view).
    let p = vec2<i32>(floor(in.pos.xy));
    let b = load_rgb(p + vec2<i32>(0,-1));
    let d = load_rgb(p + vec2<i32>(-1,0));
    let e = load_rgb(p);
    let f = load_rgb(p + vec2<i32>(1,0));
    let h = load_rgb(p + vec2<i32>(0,1));
    let mn = min(min(min(b,d), min(f,h)), e);
    let mx = max(max(max(b,d), max(f,h)), e);
    let sharp = clamp(params.sharpness, 0.0, 1.0);
    let w = max(vec3<f32>(0.0), min(mn, vec3<f32>(1.0) - mx) / max(mx, vec3<f32>(0.0001)));
    let w2 = sqrt(w) * (-0.5 * (1.0 - sharp * 0.8));
    let color = (b*w2 + d*w2 + f*w2 + h*w2 + e) / (vec3<f32>(1.0) + 4.0*w2);
    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;


pub const UI_WGSL: &str = r#"
struct UiParams {
    rect: vec4<f32>,   // x,y,w,h in NDC-ish (0..1 screen space)
    color: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: UiParams;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, };
@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
    );
    // two triangles
    var idx = array<u32, 6>(0u,1u,2u,2u,1u,3u);
    let c = corners[idx[vid]];
    let x = p.rect.x + c.x * p.rect.z;
    let y = p.rect.y + c.y * p.rect.w;
    // convert 0..1 screen to clip
    let cx = x * 2.0 - 1.0;
    let cy = 1.0 - y * 2.0;
    var out: VsOut;
    out.pos = vec4<f32>(cx, cy, 0.0, 1.0);
    out.uv = c;
    return out;
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return p.color;
}
"#;
