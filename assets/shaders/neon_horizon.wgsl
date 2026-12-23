struct ShaderUniforms {
    time: f32,
    speed: f32,
    width: f32,
    height: f32,
};

@group(0) @binding(0) var<uniform> u: ShaderUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    var out: VsOut;
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>((x + 1.0) * 0.5, (1.0 - y) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let res = max(vec2<f32>(u.width, u.height), vec2<f32>(1.0));
    let aspect = res.x / res.y;
    var p = vec2<f32>((in.uv.x - 0.5) * aspect, 0.5 - in.uv.y);

    let horizon = -0.05;
    var col = vec3<f32>(0.03, 0.02, 0.08);

    if (p.y >= horizon) {
        let sky_t = clamp((p.y - horizon) / 0.65, 0.0, 1.0);
        col = mix(vec3<f32>(0.36, 0.06, 0.34), vec3<f32>(0.02, 0.02, 0.08), sky_t);

        let sun_pos = vec2<f32>(0.0, 0.14);
        let d = length(p - sun_pos);
        let sun_mask = smoothstep(0.22, 0.21, d);
        let stripe = step(0.0, sin((p.y - 0.05) * 95.0) + (p.y - 0.02) * 3.5);
        let sun_col = mix(
            vec3<f32>(1.0, 0.20, 0.55),
            vec3<f32>(1.0, 0.85, 0.25),
            clamp((p.y + 0.05) * 2.5, 0.0, 1.0)
        );
        col = mix(col, sun_col, sun_mask * stripe);
        col += vec3<f32>(0.95, 0.22, 0.58) * exp(-d * 6.0) * 0.45;
    } else {
        let depth = max(horizon - p.y, 0.004);
        let gx = p.x / depth * 0.65;
        let gz = (0.35 / depth) + u.time * 1.4;

        let fx = abs(fract(gx - 0.5) - 0.5) / max(fwidth(gx), 0.001);
        let fz = abs(fract(gz - 0.5) - 0.5) / max(fwidth(gz), 0.001);
        let line = 1.0 - min(min(fx, fz), 1.0);

        let fog = smoothstep(0.0, 0.28, depth);
        let grid_col = mix(
            vec3<f32>(0.15, 0.90, 1.0),
            vec3<f32>(0.95, 0.20, 0.70),
            sin(u.time * 0.3) * 0.5 + 0.5
        );
        col = vec3<f32>(0.02, 0.01, 0.06) + grid_col * line * fog * 0.9;
    }

    let h_glow = exp(-abs(p.y - horizon) * 85.0);
    col += vec3<f32>(1.0, 0.35, 0.78) * h_glow;

    return vec4<f32>(col, 1.0);
}