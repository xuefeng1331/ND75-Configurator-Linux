// The loading screen: the keyboard as a real solid thing, drawn from a list of triangles, a list of lines of light and
// the light under each cap. Colours are what goes to the screen; more than 1 makes them glow.

struct Part {
    /// How far from its place, and how much of it is solid already.
    away: vec4f,
    /// The light under it.
    lamp: vec4f,
    /// How freshly it landed, how bright its lines are, and how it leans.
    now: vec4f,
    center: vec4f,
}

struct Shot {
    room: Room,
    /// The keyboard's middle in the window, a key unit's size, how much bigger near things are.
    cam: vec4f,
    /// Cosine and sine of the tilt and of the turn.
    turn: vec4f,
    /// The window's size, pixels per window unit, seconds since the start.
    view: vec4f,
    /// Seconds since all was read, the light in the room, how solid the picture is, how far from straight above.
    show: vec4f,
    lamp: vec4f,
    accent: vec4f,
    /// How far the first light has come, and the ring that runs over the desk: how far, how strong.
    wave: vec4f,
    openings: array<vec4f, 8>,
    parts: array<Part, 86>,
}

const CAPS = 80.0;
const PLATE = 81.0;
const CABLE = 84.0;
const GUIDE = 85.0;
/// Where the cable goes in.
const PORT = vec2f(-5.2, -3.5);

@group(0) @binding(0) var<uniform> shot: Shot;
@group(0) @binding(1) var ink: texture_2d<f32>;
@group(0) @binding(2) var soft: sampler;

/// From key units around the keyboard's middle (right, near, up) to the window.
fn place(p: vec3f) -> vec4f {
    let a = vec2f(p.x * shot.turn.z - p.y * shot.turn.w, p.x * shot.turn.w + p.y * shot.turn.z);
    let down = a.y * shot.turn.x - p.z * shot.turn.y;
    let close = a.y * shot.turn.y + p.z * shot.turn.x;
    let w = 1.0 - close * shot.cam.w;
    let c = shot.cam.xy / shot.view.xy * 2.0 - 1.0;
    let v = 2.0 * vec2f(a.x, down) * shot.cam.z / shot.view.xy;
    return vec4f(c.x * w + v.x, -(c.y * w + v.y), 0.5 * w - 0.012 * close, w);
}

fn moved(p: vec3f, part: Part) -> vec3f {
    let d = p - part.center.xyz;
    let lean = part.now.zw;
    return p + part.away.xyz + vec3f(-lean.x * d.z, -lean.y * d.z, lean.x * d.x + lean.y * d.y);
}

// ---- The desk under it.

struct Ground {
    @builtin(position) at: vec4f,
    @location(0) q: vec2f,
}

@vertex
fn ground_corner(@builtin(vertex_index) i: u32) -> Ground {
    let q = (vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0) * vec2f(60.0, 60.0);
    // Its near edge stays in front of the eye, whatever the tilt.
    let p = vec2f(q.x, min(q.y, 24.0));
    return Ground(place(vec3f(p, 0.0)), p);
}

@fragment
fn ground(v: Ground) -> @location(0) vec4f {
    let wide = fwidth(v.q);
    let px = max(wide.x, wide.y);
    let tilted = shot.show.w;
    var c = desk(shot.room, v.q, px, shot.show.y);
    let far = length(v.q * vec2f(0.8, 1.0)) / 15.0;
    c *= mix(1.0, exp(-far * far) * (0.25 + 0.75 * shot.show.y), tilted);

    // Light on metal shows the metal, so it's strongest where that is brightest.
    let takes = 0.10 + 5.0 * c.g;
    let ring = (length(v.q) - shot.wave.y) / 1.3;
    c += shot.lamp.rgb * shot.wave.z * exp(-ring * ring) * takes;
    let out = max(box_at(v.q, shot.room.half.xy, 0.34), 0.0);
    c += shot.lamp.rgb * shot.lamp.a * tilted * 0.55 * exp(-out * 0.75) * takes;
    // While it is only light, it lights the desk a little.
    let first = (1.0 - smoothstep(0.0, 6.0, length(v.q - PORT) - shot.wave.x)) * (1.0 - shot.parts[1].away.w);
    c += shot.accent.rgb * first * 0.10 * exp(-out * 0.5) * takes;
    return vec4f(c, 1.0);
}

// ---- What's solid.

struct Solid {
    @builtin(position) at: vec4f,
    @location(0) home: vec3f,
    @location(1) normal: vec3f,
    @location(2) color: vec3f,
    /// Its part, what it is made of, and where along the part it is.
    @location(3) @interpolate(flat) kind: vec2f,
    @location(4) along: f32,
}

@vertex
fn solid_corner(@location(0) home: vec3f, @location(1) normal: vec3f, @location(2) color: vec3f, @location(3) kind: vec3f) -> Solid {
    let part = shot.parts[u32(kind.x)];
    return Solid(place(moved(home, part)), home, normal, color, kind.xy, kind.z);
}

/// How much of a legend is at `q`: four looks, so small print stays smooth from afar.
fn printed(q: vec2f) -> f32 {
    let size = shot.room.half.xy * 2.0;
    let uv = q / size + 0.5;
    let dx = dpdx(uv) * 0.25;
    let dy = dpdy(uv) * 0.25;
    return 0.25 * (textureSampleLevel(ink, soft, uv + dx + 0.5 * dy, 0.0).r + textureSampleLevel(ink, soft, uv - dx - 0.5 * dy, 0.0).r
        + textureSampleLevel(ink, soft, uv + 0.5 * dx - dy, 0.0).r + textureSampleLevel(ink, soft, uv - 0.5 * dx + dy, 0.0).r);
}

@fragment
fn solid(v: Solid) -> @location(0) vec4f {
    let part = shot.parts[u32(v.kind.x)];
    let tilted = shot.show.w;
    let text = printed(v.home.xy);
    let wide = fwidth(v.home.xy);
    let front = mix(-0.02, 1.16, part.away.w);
    // The edge between what's solid and what's still light, smooth like every other edge.
    let edge = max(fwidth(v.along), 1e-5);
    let made = select(1.0, smoothstep(-0.7 * edge, 0.7 * edge, front - v.along), part.away.w < 1.0);
    if (made <= 0.0 || part.away.w <= 0.0) {
        discard;
    }

    let n = normalize(v.normal);
    let eye = vec3f(shot.turn.w * shot.turn.y, shot.turn.z * shot.turn.y, shot.turn.x);
    let sun = normalize(vec3f(-0.34, -0.52, 0.78));
    let up = smoothstep(0.35, 0.95, n.z);
    // Far sides look up at the light, near ones are in the shade.
    var c = v.color * mix(0.855 - 0.075 * n.y - 0.05 * n.x * tilted, 1.0, up);
    let gloss = pow(max(dot(n, normalize(sun + eye)), 0.0), 26.0);
    var cover = 1.0;

    if (v.kind.y <= 1.0) {
        // What's printed on a cap; on a small one a word runs on down its side.
        let dark = vec3f(0.106, 0.106, 0.110);
        let pale = vec3f(0.902, 0.902, 0.890);
        c = mix(c, select(pale, dark, v.color.g > 0.5), text);
    }
    if (v.kind.y == 1.0) {
        c = mix(c, part.lamp.rgb, 0.05 * part.lamp.a);
        c += gloss * 0.10 * tilted;
    } else if (v.kind.y == 0.0) {
        // Its sides stand in the light that comes up around it.
        c = mix(c, part.lamp.rgb, 0.38 * part.lamp.a);
        let low = 1.0 - smoothstep(0.62, 1.0, v.home.z);
        c += part.lamp.rgb * part.lamp.a * (0.10 + 0.75 * low) * tilted;
    } else if (v.kind.y == 3.0) {
        // The case from above: a plate with openings.
        var hole = 1e3;
        for (var i = 0; i < 6; i++) {
            let o = shot.openings[i];
            hole = min(hole, box_at(v.home.xy - o.xy, o.zw, 0.10));
        }
        for (var i = 6; i < 8; i++) {
            let o = shot.openings[i];
            hole = max(hole, -box_at(v.home.xy - o.xy, o.zw, 0.08));
        }
        let px = max(wide.x, wide.y);
        cover = smoothstep(-0.5 * px, 0.5 * px, hole);
        c += gloss * 0.05 * tilted;
    } else if (v.kind.y == 5.0) {
        // The little screen's glass.
        c += vec3f(0.07) * smoothstep(0.5, -0.6, v.home.x - 7.5 + v.home.y - 1.1) + gloss * 0.25 * tilted;
    } else {
        c += gloss * 0.10 * tilted;
    }

    // Not all of the light in the room is on yet.
    c *= mix(0.42 + 0.58 * shot.show.y, 1.0, 1.0 - tilted);
    // Where lines are just turning into the thing itself.
    if (part.away.w < 1.0) {
        // As wide on the case as on a cap.
        c += shot.accent.rgb * 1.3 * exp(-(front - v.along) * select(110.0, 11.0, v.kind.x < CAPS));
    }
    c += shot.accent.rgb * part.now.x * 0.12;
    return vec4f(c, cover * made);
}

// ---- Lines of light.

struct Line {
    @builtin(position) at: vec4f,
    @location(0) home: vec3f,
    @location(1) @interpolate(linear) across: f32,
    @location(2) along: f32,
    @location(3) @interpolate(flat) kind: vec2f,
}

/// Half as wide as a line's light reaches, in window units.
const REACH = 5.0;

@vertex
fn line_corner(@builtin(vertex_index) i: u32, @location(0) a: vec3f, @location(1) b: vec3f, @location(2) kind: vec4f) -> Line {
    let part = shot.parts[u32(kind.x)];
    let from_ = place(moved(a, part));
    let to = place(moved(b, part));
    let half = shot.view.xy * 0.5;
    let run = (to.xy / to.w - from_.xy / from_.w) * half;
    let dir = run / max(length(run), 0.001);
    let end = f32(i == 1u || i == 2u || i == 4u);
    let side = select(-1.0, 1.0, i == 2u || i == 4u || i == 5u);
    var at = mix(from_, to, end);
    let out = (vec2f(-dir.y, dir.x) * side * REACH + dir * (end * 2.0 - 1.0) * 0.5) / half;
    at = vec4f(at.xy + out * at.w, at.z - 0.0012 * at.w, at.w);
    return Line(at, mix(a, b, end), side * REACH, mix(kind.y, kind.z, end), vec2f(kind.x, kind.w));
}

@fragment
fn line(v: Line) -> @location(0) vec4f {
    let part = shot.parts[u32(v.kind.x)];
    let time = shot.view.w;
    var bright = part.now.y * v.kind.y;
    if (v.kind.x == CABLE) {
        // Light runs up the cable, a tail behind it.
        bright *= 0.10 + 1.5 * exp(-fract(time * 1.9 - v.along * 1.6) * 7.0);
    } else {
        // The first light wakes line after line, brightest at its front.
        let front = shot.wave.x - length(v.home.xy - PORT);
        bright *= smoothstep(0.0, 0.8, front) + 1.8 * exp(-abs(front - 0.8) * 1.1) * step(0.0, front);
        if (v.kind.x == GUIDE) {
            bright *= step(0.5, fract(v.home.z * 2.2 - time * 0.9));
        } else {
            // What's solid already has no lines any more, but for the moment it lands.
            bright *= smoothstep(-0.04, 0.02, v.along - mix(-0.02, 1.16, part.away.w));
            bright += part.now.x * 0.6 * v.kind.y;
        }
    }
    let core = exp(-v.across * v.across / 0.75) + 0.13 * exp(-v.across * v.across / 7.0);
    let c = (shot.accent.rgb + 0.35 * part.now.x) * bright * core;
    return vec4f(c, max(c.r, max(c.g, c.b)));
}

// ---- The light under a cap, on the plate.

struct Halo {
    @builtin(position) at: vec4f,
    @location(0) q: vec2f,
    @location(1) @interpolate(flat) half: vec2f,
    @location(2) @interpolate(flat) lamp: vec4f,
}

@vertex
fn halo_corner(@builtin(vertex_index) i: u32, @location(0) box: vec4f, @location(1) part: f32) -> Halo {
    let corner = vec2f(f32(i == 1u || i == 2u || i == 4u), f32(i == 2u || i == 4u || i == 5u)) * 2.0 - 1.0;
    let q = corner * (box.zw + 0.45);
    let lamp = shot.parts[u32(part)].lamp;
    return Halo(place(vec3f(box.xy + q, 0.52)), q, box.zw, lamp);
}

@fragment
fn halo(v: Halo) -> @location(0) vec4f {
    let d = max(box_at(v.q, v.half, 0.09), 0.0);
    let c = v.lamp.rgb * v.lamp.a * (0.62 * exp(-d / 0.055) + 0.30 * exp(-d / 0.15));
    return vec4f(c, max(c.r, max(c.g, c.b)));
}
