struct BlitUniforms {
    src_w: f32,
    src_h: f32,
    dst_w: f32,
    dst_h: f32,
    fit_mode: u32,
    is_nv12: u32,
    target_is_srgb: u32,
    _pad0: u32,
};

@group(0) @binding(0) var<uniform> params: BlitUniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var y_tex: texture_2d<f32>;
@group(0) @binding(4) var uv_tex: texture_2d<f32>;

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

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn sample_color(uv: vec2<f32>) -> vec3<f32> {
    let cuv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    if (params.is_nv12 == 0u) {
        return textureSampleLevel(tex, samp, cuv, 0.0).rgb;
    }

    let y_val = (textureSampleLevel(y_tex, samp, cuv, 0.0).r - 16.0 / 255.0) * (255.0 / 219.0);
    let uv_val = textureSampleLevel(uv_tex, samp, cuv, 0.0).rg - vec2<f32>(128.0 / 255.0);
    let u = uv_val.x * (255.0 / 224.0);
    let v = uv_val.y * (255.0 / 224.0);

    // BT.709 YUV -> sRGB
    let r = y_val + 1.5748 * v;
    let g = y_val - 0.187324 * u - 0.468124 * v;
    let b = y_val + 1.8556 * u;
    let srgb = clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0));

    if (params.target_is_srgb != 0u) {
        return srgb_to_linear(srgb);
    }
    return srgb;
}

fn fill_uv(uv: vec2<f32>, src_aspect: f32, dst_aspect: f32) -> vec2<f32> {
    let centered = uv - vec2<f32>(0.5, 0.5);
    if (dst_aspect > src_aspect) {
        return centered * vec2<f32>(1.0, src_aspect / dst_aspect) + 0.5;
    }
    return centered * vec2<f32>(dst_aspect / src_aspect, 1.0) + 0.5;
}

fn fit_uv(uv: vec2<f32>, src_aspect: f32, dst_aspect: f32) -> vec2<f32> {
    let centered = uv - vec2<f32>(0.5, 0.5);
    if (dst_aspect > src_aspect) {
        return centered * vec2<f32>(dst_aspect / src_aspect, 1.0) + 0.5;
    }
    return centered * vec2<f32>(1.0, src_aspect / dst_aspect) + 0.5;
}

fn sample_blurred_bg(uv: vec2<f32>, src_aspect: f32, dst_aspect: f32) -> vec4<f32> {
    let base_uv = fill_uv(uv, src_aspect, dst_aspect);
    var acc = sample_color(base_uv);
    let r1 = 0.028;
    let r2 = 0.055;
    for (var i = 0; i < 6; i++) {
        let a = f32(i) * 1.04719755;
        let dir = vec2<f32>(cos(a), sin(a));
        acc += sample_color(base_uv + dir * r1);
        acc += sample_color(base_uv + dir * r2);
    }
    let blurred = acc / 13.0;
    return vec4<f32>(blurred * 0.45, 1.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let src_size = max(vec2<f32>(params.src_w, params.src_h), vec2<f32>(1.0));
    let dst_size = max(vec2<f32>(params.dst_w, params.dst_h), vec2<f32>(1.0));
    let src_aspect = src_size.x / src_size.y;
    let dst_aspect = dst_size.x / dst_size.y;

    let centered = in.uv - vec2<f32>(0.5, 0.5);
    var sample_uv = in.uv;

    if (params.fit_mode == 0u) {
        sample_uv = fill_uv(in.uv, src_aspect, dst_aspect);
    } else if (params.fit_mode == 1u || params.fit_mode == 4u) {
        sample_uv = fit_uv(in.uv, src_aspect, dst_aspect);
    } else if (params.fit_mode == 3u) {
        sample_uv = centered * (dst_size / src_size) + 0.5;
    }

    let inside = sample_uv.x >= 0.0 && sample_uv.x <= 1.0
        && sample_uv.y >= 0.0 && sample_uv.y <= 1.0;

    if (inside) {
        return vec4<f32>(sample_color(sample_uv), 1.0);
    }

    if (params.fit_mode == 4u) {
        return sample_blurred_bg(in.uv, src_aspect, dst_aspect);
    }

    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}