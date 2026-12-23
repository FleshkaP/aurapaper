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
    let uv = vec2<f32>(in.uv.x * aspect, in.uv.y);
    let t = u.time * 0.65;

    var w = 0.0;
    for (var i = 1; i <= 5; i++) {
        let fi = f32(i);
        let p = uv * (2.2 * fi) + vec2<f32>(t * (0.35 + 0.1 * fi), -t * 0.22 * fi);
        w += sin(p.x + cos(p.y * 1.3 + t)) / fi;
    }

    let caustics = pow(clamp(w * 0.35 + 0.5, 0.0, 1.0), 3.0);
    let deep = vec3<f32>(0.02, 0.08, 0.16);
    let mid = vec3<f32>(0.03, 0.34, 0.44);
    let bright = vec3<f32>(0.24, 0.84, 0.82);

    var col = mix(deep, mid, clamp(1.0 - in.uv.y * 0.85, 0.0, 1.0));
    col += bright * caustics * 0.72;
    return vec4<f32>(col, 1.0);
}