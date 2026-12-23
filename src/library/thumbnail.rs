use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};

use crate::config::settings::thumb_cache_dir;
use crate::core::types::{WallpaperItem, WallpaperKind};

const THUMB_W: u32 = 320;
const THUMB_H: u32 = 180;

pub struct ThumbnailCache {
    textures: HashMap<u64, egui::TextureHandle>,
    loading: HashSet<u64>,
    failed: HashSet<u64>,
    tx: Sender<(u64, Option<egui::ColorImage>)>,
    rx: Receiver<(u64, Option<egui::ColorImage>)>,
}

impl ThumbnailCache {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            textures: HashMap::new(),
            loading: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut updated = false;
        while let Ok((id, maybe_img)) = self.rx.try_recv() {
            self.loading.remove(&id);
            if let Some(color_img) = maybe_img {
                let tex = ctx.load_texture(
                    format!("wall_thumb_{id}"),
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                self.textures.insert(id, tex);
                updated = true;
            } else {
                self.failed.insert(id);
            }
        }
        if updated {
            ctx.request_repaint();
        }
    }

    pub fn texture(&mut self, item: &WallpaperItem) -> Option<&egui::TextureHandle> {
        if self.textures.contains_key(&item.id) {
            return self.textures.get(&item.id);
        }
        if self.loading.contains(&item.id) || self.failed.contains(&item.id) {
            return None;
        }

        self.loading.insert(item.id);
        let id = item.id;
        let kind = item.kind;
        let path = item.file_path.clone();
        let tx = self.tx.clone();

        thread::spawn(move || {
            let img = generate_thumbnail(kind, &path);
            let _ = tx.send((id, img));
        });

        None
    }
}

fn cache_path_for(file_path: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    file_path.hash(&mut hasher);
    thumb_cache_dir().join(format!("{:016x}.png", hasher.finish()))
}

fn generate_thumbnail(kind: WallpaperKind, file_path: &str) -> Option<egui::ColorImage> {
    if kind == WallpaperKind::Shader {
        return match file_path {
            "builtin://neon_horizon" => Some(render_neon_horizon_thumb()),
            "builtin://ocean_waves" => Some(render_ocean_waves_thumb()),
            _ => None,
        };
    }

    let cached = cache_path_for(file_path);
    if cached.exists() {
        if let Ok(img) = image::open(&cached) {
            return Some(dynamic_to_color_image(img));
        }
    }

    let rgba = match kind {
        WallpaperKind::Image => {
            if !Path::new(file_path).exists() {
                return None;
            }
            let dyn_img = image::open(file_path).ok()?;
            fit_blur_thumbnail(&dyn_img, THUMB_W, THUMB_H)
        }
        WallpaperKind::Video => {
            if !Path::new(file_path).exists() {
                return None;
            }
            let frame = extract_video_frame(file_path)?;
            fit_blur_thumbnail(&DynamicImage::ImageRgba8(frame), THUMB_W, THUMB_H)
        }
        WallpaperKind::Shader | WallpaperKind::Web => return None,
    };

    let _ = rgba.save(&cached);
    Some(rgba_to_color_image(&rgba))
}

fn fit_blur_thumbnail(src: &DynamicImage, dst_w: u32, dst_h: u32) -> RgbaImage {
    let (sw, sh) = src.dimensions();
    let sw = sw.max(1) as f32;
    let sh = sh.max(1) as f32;
    let src_aspect = sw / sh;
    let dst_aspect = dst_w as f32 / dst_h as f32;

    // Если пропорции почти совпадают — просто заполняем 16:9
    if (src_aspect - dst_aspect).abs() < 0.12 {
        return src.resize_to_fill(dst_w, dst_h, FilterType::Triangle).to_rgba8();
    }

    // Иначе рисуем размытый затемнённый фон + целую картинку по центру
    let bg_small = src
        .resize_to_fill(36, 20, FilterType::Triangle)
        .to_rgba8();
    let mut canvas = DynamicImage::ImageRgba8(bg_small)
        .resize_exact(dst_w, dst_h, FilterType::Triangle)
        .to_rgba8();
    for px in canvas.pixels_mut() {
        px.0[0] = (px.0[0] as f32 * 0.42) as u8;
        px.0[1] = (px.0[1] as f32 * 0.42) as u8;
        px.0[2] = (px.0[2] as f32 * 0.42) as u8;
        px.0[3] = 255;
    }

    let fg = src.resize(dst_w, dst_h, FilterType::Triangle).to_rgba8();
    let ox = ((dst_w - fg.width()) / 2) as i64;
    let oy = ((dst_h - fg.height()) / 2) as i64;
    image::imageops::overlay(&mut canvas, &fg, ox, oy);
    canvas
}

fn rgba_to_color_image(img: &RgbaImage) -> egui::ColorImage {
    let size = [img.width() as usize, img.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

fn dynamic_to_color_image(img: DynamicImage) -> egui::ColorImage {
    rgba_to_color_image(&img.to_rgba8())
}

fn render_neon_horizon_thumb() -> egui::ColorImage {
    let mut img = RgbaImage::new(THUMB_W, THUMB_H);
    let horizon_y = (THUMB_H as f32 * 0.56) as u32;

    for y in 0..THUMB_H {
        for x in 0..THUMB_W {
            let u = x as f32 / THUMB_W as f32;
            let v = y as f32 / THUMB_H as f32;
            let aspect = THUMB_W as f32 / THUMB_H as f32;
            let px = (u - 0.5) * aspect;
            let py = 0.5 - v;

            let mut r;
            let mut g;
            let mut b;

            if y < horizon_y {
                let sky_t = ((py + 0.06) / 0.6).clamp(0.0, 1.0);
                r = 90.0 * (1.0 - sky_t) + 8.0 * sky_t;
                g = 16.0 * (1.0 - sky_t) + 6.0 * sky_t;
                b = 95.0 * (1.0 - sky_t) + 28.0 * sky_t;

                let d = ((px).powi(2) + (py - 0.12).powi(2)).sqrt();
                if d < 0.21 {
                    let stripe = ((py - 0.05) * 90.0).sin() + (py - 0.02) * 3.5;
                    if stripe >= 0.0 {
                        let st = ((py + 0.05) * 2.5).clamp(0.0, 1.0);
                        r = 255.0;
                        g = 60.0 * (1.0 - st) + 215.0 * st;
                        b = 140.0 * (1.0 - st) + 65.0 * st;
                    }
                } else {
                    let glow = (-d * 6.0).exp() * 0.45;
                    r += 240.0 * glow;
                    g += 55.0 * glow;
                    b += 150.0 * glow;
                }
            } else {
                let depth = (v - 0.56).max(0.01);
                let gx = (u - 0.5) / depth * 0.4;
                let gz = 0.2 / depth;
                let line = if (gx.fract().abs() < 0.07) || (gz.fract().abs() < 0.09) {
                    (depth / 0.22).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                r = 8.0 + 40.0 * line;
                g = 5.0 + 220.0 * line;
                b = 20.0 + 255.0 * line;
            }

            let h_glow = (-((y as f32 - horizon_y as f32).abs()) * 0.18).exp();
            r = (r + 255.0 * h_glow * 0.7).min(255.0);
            g = (g + 85.0 * h_glow * 0.7).min(255.0);
            b = (b + 200.0 * h_glow * 0.7).min(255.0);

            img.put_pixel(x, y, Rgba([r as u8, g as u8, b as u8, 255]));
        }
    }
    rgba_to_color_image(&img)
}

fn render_ocean_waves_thumb() -> egui::ColorImage {
    let mut img = RgbaImage::new(THUMB_W, THUMB_H);
    for y in 0..THUMB_H {
        for x in 0..THUMB_W {
            let u = (x as f32 / THUMB_W as f32) * (THUMB_W as f32 / THUMB_H as f32);
            let v = y as f32 / THUMB_H as f32;

            let mut w = 0.0f32;
            for i in 1..=4 {
                let fi = i as f32;
                let p_x = u * 2.4 * fi + 0.5 * fi;
                let p_y = v * 2.4 * fi - 0.3 * fi;
                w += (p_x + p_y.cos()).sin() / fi;
            }
            let caustics = (w * 0.35 + 0.5).clamp(0.0, 1.0).powi(3);
            let grad = (1.0 - v * 0.85).clamp(0.0, 1.0);
            let r = (5.0 * (1.0 - grad) + 8.0 * grad + 60.0 * caustics).min(255.0) as u8;
            let g = (22.0 * (1.0 - grad) + 90.0 * grad + 200.0 * caustics).min(255.0) as u8;
            let b = (42.0 * (1.0 - grad) + 115.0 * grad + 205.0 * caustics).min(255.0) as u8;
            img.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    rgba_to_color_image(&img)
}

#[cfg(windows)]
fn extract_video_frame(path: &str) -> Option<RgbaImage> {
    use windows::Win32::Media::MediaFoundation::{
        IMF2DBuffer, IMFAttributes, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
        MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_VERSION,
        MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Video,
        MFShutdown, MFStartup, MFVideoFormat_RGB32,
    };
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{Interface, PCWSTR};

    const FIRST_VIDEO_STREAM: u32 = 0xFFFF_FFFC;
    const FLAG_EOS: u32 = 2;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if MFStartup(MF_VERSION, 0).is_err() {
            return None;
        }

        let result = (|| -> Option<RgbaImage> {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 1).ok()?;
            let attrs = attrs?;
            let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let reader = MFCreateSourceReaderFromURL(PCWSTR::from_raw(wide.as_ptr()), &attrs).ok()?;

            let out_type = MFCreateMediaType().ok()?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .ok()?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .ok()?;
            reader
                .SetCurrentMediaType(FIRST_VIDEO_STREAM, None, &out_type)
                .ok()?;

            let cur_type = reader.GetCurrentMediaType(FIRST_VIDEO_STREAM).ok()?;
            let frame_size = cur_type.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
            let width = (frame_size >> 32) as u32;
            let height = (frame_size & 0xFFFF_FFFF) as u32;
            if width == 0 || height == 0 {
                return None;
            }
            let default_stride = cur_type
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|v| v as i32)
                .unwrap_or((width * 4) as i32);

            let mut best_rgba: Option<Vec<u8>> = None;

            for attempt in 0..12 {
                let mut flags: u32 = 0;
                let mut sample = None;
                if reader
                    .ReadSample(
                        FIRST_VIDEO_STREAM,
                        0,
                        None,
                        Some(&mut flags),
                        None,
                        Some(&mut sample),
                    )
                    .is_err()
                {
                    break;
                }
                if (flags & FLAG_EOS) != 0 {
                    break;
                }
                let Some(sample) = sample else {
                    continue;
                };
                let Ok(buffer) = sample.ConvertToContiguousBuffer() else {
                    continue;
                };

                let mut rgba = vec![0u8; (width * height * 4) as usize];
                let mut copied = false;

                if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
                    let mut scan0: *mut u8 = std::ptr::null_mut();
                    let mut pitch: i32 = 0;
                    if buf2d.Lock2D(&mut scan0, &mut pitch).is_ok() {
                        for y in 0..height {
                            let row = scan0.offset(y as isize * pitch as isize);
                            let dst_off = (y * width * 4) as usize;
                            for x in 0..width as usize {
                                let src = row.add(x * 4);
                                rgba[dst_off + x * 4] = *src.add(2);
                                rgba[dst_off + x * 4 + 1] = *src.add(1);
                                rgba[dst_off + x * 4 + 2] = *src;
                                rgba[dst_off + x * 4 + 3] = 255;
                            }
                        }
                        let _ = buf2d.Unlock2D();
                        copied = true;
                    }
                }

                if !copied {
                    let mut ptr: *mut u8 = std::ptr::null_mut();
                    let mut len: u32 = 0;
                    if buffer.Lock(&mut ptr, None, Some(&mut len)).is_ok() {
                        let abs_stride = default_stride.unsigned_abs().max(width * 4) as usize;
                        if (len as usize) >= abs_stride * (height as usize - 1) + width as usize * 4
                        {
                            for y in 0..height as usize {
                                let src_y = if default_stride < 0 {
                                    height as usize - 1 - y
                                } else {
                                    y
                                };
                                let row = ptr.add(src_y * abs_stride);
                                let dst_off = y * (width as usize) * 4;
                                for x in 0..width as usize {
                                    let src = row.add(x * 4);
                                    rgba[dst_off + x * 4] = *src.add(2);
                                    rgba[dst_off + x * 4 + 1] = *src.add(1);
                                    rgba[dst_off + x * 4 + 2] = *src;
                                    rgba[dst_off + x * 4 + 3] = 255;
                                }
                            }
                            copied = true;
                        }
                        let _ = buffer.Unlock();
                    }
                }

                if copied {
                    // Пропускаем совсем чёрные первые кадры fade-in, если есть кадр светлее
                    let avg_luma: u64 = rgba
                        .chunks_exact(4)
                        .step_by(32)
                        .map(|c| c[0] as u64 + c[1] as u64 + c[2] as u64)
                        .sum();
                    best_rgba = Some(rgba);
                    if avg_luma > 400 || attempt >= 6 {
                        break;
                    }
                }
            }

            best_rgba.and_then(|raw| RgbaImage::from_raw(width, height, raw))
        })();

        let _ = MFShutdown();
        result
    }
}

#[cfg(not(windows))]
fn extract_video_frame(_path: &str) -> Option<RgbaImage> {
    None
}