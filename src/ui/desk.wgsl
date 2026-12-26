// The perforated plate the keyboard lies on, in soft light from above. Shared by the page and the loading screen.
// Places are in key units from the middle of the keyboard, so both draw every hole in the same spot.

struct Room {
    /// The opening in the window's case: left, top, width, height, in pixels.
    stage: vec4f,
    /// The middle of the keyboard and its key unit in pixels, and how much of a keyboard lies there, 0 to 1.
    board: vec4f,
    /// Half the keyboard's size in key units, pixels per window unit, the opening's corner in pixels.
    half: vec4f,
    /// The colour of the case around the opening.
    metal: vec4f,
}

fn box_at(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

/// Finer than the screen can show, so the dark has no steps in it, and the metal looks blasted.
fn grain(at: vec2f) -> f32 {
    return fract(sin(dot(floor(at), vec2f(12.9898, 78.233))) * 43758.5453) - 0.5;
}

/// `q` is the place, `px` the size of a pixel there, `lit` how much light there is.
fn desk(room: Room, q: vec2f, px: f32, lit: f32) -> vec3f {
    let u = room.board.z;
    let mid = (room.stage.xy + room.stage.zw * vec2f(0.5, 0.42) - room.board.xy) / u;
    let far = (q - mid) / (room.stage.zw * vec2f(0.62, 0.72) / u);
    let pool = exp(-dot(far, far) * 1.5) * lit;
    let metal = mix(vec3f(0.058, 0.058, 0.060), vec3f(0.196, 0.196, 0.201), pool);

    // Two square grids of holes, one in the middle of the other.
    let pitch = 0.84;
    let a = q - pitch * round(q / pitch);
    let b = q - pitch * (floor(q / pitch) + 0.5);
    let d = select(b, a, dot(a, a) < dot(b, b));
    let r = 0.118;
    let away = length(d);
    // The near wall of a hole catches the light, the far one lies in its own shadow.
    let inside = metal * mix(0.42, 0.78, smoothstep(-0.1 * r, 1.1 * r, d.y));
    // Only under a keyboard: elsewhere words lie on the desk.
    let holes = room.board.w;
    var c = mix(metal, inside, holes * (1.0 - smoothstep(r - 0.7 * px, r + 0.7 * px, away)));
    c += holes * pool * 0.035 * exp(-pow((away - r - px) / max(0.016, px), 2.0)) * max(d.y / max(away, 0.001), 0.0);

    // The keyboard's shadow: tight under it, wide below.
    let tight = exp(-max(box_at(q - vec2f(0.0, 0.10), room.half.xy, 0.34), 0.0) * 5.0);
    let wide = exp(-max(box_at(q - vec2f(0.0, 0.55), room.half.xy - 0.1, 0.5), 0.0) * 1.25);
    return c * (1.0 - room.board.w * (1.0 - (1.0 - 0.55 * tight) * (1.0 - 0.55 * wide)));
}
