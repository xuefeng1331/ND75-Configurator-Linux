// What glows is spread around, and the finished picture is laid over the window.

@group(0) @binding(0) var<uniform> shot: Shot;
@group(0) @binding(1) var from_: texture_2d<f32>;
@group(0) @binding(2) var soft: sampler;
@group(0) @binding(3) var glow: texture_2d<f32>;

struct Full {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn full(@builtin(vertex_index) i: u32) -> Full {
    let uv = vec2f(f32(i & 1u) * 2.0, f32(i >> 1u) * 2.0);
    return Full(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

/// Only what gives light: that part is kept in the picture's fourth number.
@fragment
fn pick(v: Full) -> @location(0) vec4f {
    let px = 1.0 / vec2f(textureDimensions(from_));
    var sum = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let c = textureSample(from_, soft, v.uv + (vec2f(f32(i & 1), f32(i >> 1)) * 2.0 - 1.0) * px);
        sum += min(c.rgb, vec3f(4.0)) * min(c.a, 1.0);
    }
    return vec4f(sum * 0.25, 1.0);
}

fn smear(uv: vec2f, step_: vec2f) -> vec4f {
    let by = step_ / vec2f(textureDimensions(from_));
    var sum = vec3f(0.0);
    var all = 0.0;
    for (var i = -4; i <= 4; i++) {
        let w = exp(-f32(i * i) / 7.0);
        sum += textureSample(from_, soft, uv + by * f32(i)).rgb * w;
        all += w;
    }
    return vec4f(sum / all, 1.0);
}

@fragment
fn smear_x(v: Full) -> @location(0) vec4f {
    return smear(v.uv, vec2f(1.3, 0.0));
}
@fragment
fn smear_y(v: Full) -> @location(0) vec4f {
    return smear(v.uv, vec2f(0.0, 1.3));
}
@fragment
fn wide_x(v: Full) -> @location(0) vec4f {
    return smear(v.uv, vec2f(3.6, 0.0));
}
@fragment
fn wide_y(v: Full) -> @location(0) vec4f {
    return smear(v.uv, vec2f(0.0, 3.6)) + vec4f(textureSample(from_, soft, v.uv).rgb * 0.5, 0.0);
}

@fragment
fn finish(v: Full) -> @location(0) vec4f {
    let tilted = shot.show.w;
    var c = textureSample(from_, soft, v.uv).rgb;
    c += textureSample(glow, soft, v.uv).rgb * mix(0.35, 0.95, tilted);
    let off = (v.uv - vec2f(0.5, 0.52)) * vec2f(1.15, 1.25);
    c *= mix(1.0, 1.0 - smoothstep(0.25, 0.95, length(off)) * 0.7, tilted);
    c += grain(v.at.xy) * 0.012;
    return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), shot.show.z);
}
