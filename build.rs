use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico_path = out_dir.join("aurapaper.ico");
    let ico_bytes = build_ico(&[32, 64]);
    fs::write(&ico_path, ico_bytes).expect("write ico");

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico_path.to_str().expect("ico path"));
    if let Err(e) = res.compile() {
        println!("cargo:warning=winresource skipped: {e}");
    }
}

fn render_icon_rgba(size: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let center = (size as f32 - 1.0) * 0.5;
    let half = size as f32 * 0.3125;
    let corner_r = size as f32 * 0.17;
    let max_px = size as f32 * 0.38;

    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let dx = (x as f32 - center).abs();
            let dy = (y as f32 - center).abs();

            if dx > half && dy > half {
                let dist = (dx - half).hypot(dy - half);
                if dist > corner_r {
                    continue;
                }
            }

            let t = (x + y) as f32 / ((size - 1) * 2) as f32;
            let mut r = (90.0 + t * 130.0) as u8;
            let mut g = (85.0 - t * 20.0) as u8;
            let mut b = (240.0 - t * 80.0) as u8;

            let px = x as f32 - size as f32 * 0.35;
            let py = y as f32 - size as f32 * 0.5;
            if px >= 0.0 && px <= max_px && py.abs() <= (max_px - px) * 0.65 {
                r = 255;
                g = 255;
                b = 255;
            }

            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }
    rgba
}

fn build_ico(sizes: &[u32]) -> Vec<u8> {
    let count = sizes.len() as u16;
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + 16u32 * (sizes.len() as u32);
    let mut images = Vec::with_capacity(sizes.len());

    for &s in sizes {
        let xor_len = s * s * 4;
        let and_len = (s / 8) * s;
        let img_len = 40 + xor_len + and_len;

        out.push(if s >= 256 { 0 } else { s as u8 });
        out.push(if s >= 256 { 0 } else { s as u8 });
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&img_len.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());

        offset += img_len;
        images.push((s, xor_len, and_len));
    }

    for (s, xor_len, and_len) in images {
        let rgba = render_icon_rgba(s);
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(s as i32).to_le_bytes());
        out.extend_from_slice(&((s * 2) as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&xor_len.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());

        for y in (0..s).rev() {
            for x in 0..s {
                let idx = ((y * s + x) * 4) as usize;
                out.push(rgba[idx + 2]);
                out.push(rgba[idx + 1]);
                out.push(rgba[idx]);
                out.push(rgba[idx + 3]);
            }
        }
        out.resize(out.len() + and_len as usize, 0);
    }

    out
}