// The opening in the window's case, with the desk behind it.

@group(0) @binding(0) var<uniform> room: Room;

@vertex
fn corners(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn paint(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let p = at.xy / room.half.z;
    var c = desk(room, (p - room.board.xy) / room.board.z, 1.0 / (room.board.z * room.half.z), 1.0);

    // The case stands over the desk, so its edge throws a shadow in, most of it from the top.
    let half = room.stage.zw * 0.5;
    let mid = room.stage.xy + half;
    let inside = -box_at(p - mid, half, room.half.w);
    let under_top = p.y - room.stage.y;
    c *= 1.0 - 0.42 * exp(-max(inside, 0.0) / 7.0) - 0.30 * exp(-max(under_top, 0.0) / 14.0);
    c += grain(at.xy) * 0.012;

    // The edge itself: dark above, lit below.
    let px = 1.0 / room.half.z;
    let lip = smoothstep(-1.5 * px, -0.5 * px, inside) * (1.0 - smoothstep(-0.5 * px, 0.5 * px, inside));
    let low = smoothstep(0.3, 1.0, (p.y - mid.y) / half.y);
    let metal = room.metal.rgb + lip * mix(-0.05, 0.12, low);
    return vec4f(mix(metal, c, smoothstep(-0.5 * px, 0.5 * px, inside)), 1.0);
}
