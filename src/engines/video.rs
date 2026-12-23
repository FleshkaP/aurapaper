use std::num::NonZero;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::core::commands::EngineTelemetry;
use crate::core::types::FitMode;

use super::{D3D11DeviceInfo, EngineFrame, PixelFormat, WallpaperEngine};

#[cfg(windows)]
use super::D3D11FrameRef;

struct SharedVideoState {
    #[cfg(windows)]
    gpu_frame: Option<D3D11FrameRef>,
    width: u32,
    height: u32,
    format: PixelFormat,
    buf: Vec<u8>,
    frame_seq: u64,
}

pub struct VideoEngine {
    fit_mode: FitMode,
    speed_x100: Arc<AtomicU32>,
    volume_x100: Arc<AtomicU32>,
    target_fps: Arc<AtomicU32>,
    loop_playback: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    latest: Arc<Mutex<SharedVideoState>>,
    #[cfg(windows)]
    local_gpu_frame: Option<D3D11FrameRef>,
    local_buf: Vec<u8>,
    local_width: u32,
    local_height: u32,
    local_format: PixelFormat,
    last_uploaded_seq: u64,
    worker: Option<JoinHandle<()>>,
}

impl VideoEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        path: &str,
        speed: f32,
        fit_mode: FitMode,
        loop_playback: bool,
        volume: f32,
        max_size: (u32, u32),
        target_fps: u32,
        prefer_nv12: bool,
        dxgi_mgr: D3D11DeviceInfo,
        telemetry: Arc<Mutex<EngineTelemetry>>,
    ) -> Result<Self, String> {
        if !Path::new(path).exists() {
            return Err(format!(
                "Файл «{path}» не найден. Нажмите «+ Добавить файл» и выберите своё видео."
            ));
        }

        let speed_x100 = Arc::new(AtomicU32::new((speed.clamp(0.25, 2.5) * 100.0) as u32));
        let volume_x100 = Arc::new(AtomicU32::new((volume.clamp(0.0, 1.0) * 100.0) as u32));
        let fps_atomic = Arc::new(AtomicU32::new(target_fps.clamp(10, 144)));
        let loop_flag = Arc::new(AtomicBool::new(loop_playback));
        let paused = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let latest = Arc::new(Mutex::new(SharedVideoState {
            #[cfg(windows)]
            gpu_frame: None,
            width: 2,
            height: 2,
            format: PixelFormat::Bgra,
            buf: Vec::new(),
            frame_seq: 0,
        }));

        let path_owned = path.to_owned();
        let speed_bg = Arc::clone(&speed_x100);
        let volume_bg = Arc::clone(&volume_x100);
        let fps_bg = Arc::clone(&fps_atomic);
        let loop_bg = Arc::clone(&loop_flag);
        let paused_bg = Arc::clone(&paused);
        let stop_bg = Arc::clone(&stop);
        let latest_bg = Arc::clone(&latest);

        let worker = thread::spawn(move || {
            run_mf_decoder(
                &path_owned,
                max_size,
                prefer_nv12,
                dxgi_mgr,
                speed_bg,
                volume_bg,
                fps_bg,
                loop_bg,
                paused_bg,
                stop_bg,
                latest_bg,
                telemetry,
            );
        });

        Ok(Self {
            fit_mode,
            speed_x100,
            volume_x100,
            target_fps: fps_atomic,
            loop_playback: loop_flag,
            paused,
            stop,
            latest,
            #[cfg(windows)]
            local_gpu_frame: None,
            local_buf: Vec::new(),
            local_width: 2,
            local_height: 2,
            local_format: PixelFormat::Bgra,
            last_uploaded_seq: 0,
            worker: Some(worker),
        })
    }
}

impl Drop for VideoEngine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        #[cfg(windows)]
        {
            self.local_gpu_frame = None;
            if let Ok(mut shared) = self.latest.lock() {
                shared.gpu_frame = None;
            }
        }
    }
}

impl WallpaperEngine for VideoEngine {
    fn update(&mut self, _dt: f32, paused: bool) -> EngineFrame<'_> {
        self.paused.store(paused, Ordering::Relaxed);

        let mut dirty = false;
        if let Ok(mut shared) = self.latest.try_lock() {
            if shared.frame_seq != self.last_uploaded_seq {
                #[cfg(windows)]
                {
                    if shared.gpu_frame.is_some() {
                        self.local_gpu_frame = shared.gpu_frame.take();
                    } else {
                        self.local_gpu_frame = None;
                        self.local_width = shared.width;
                        self.local_height = shared.height;
                        self.local_format = shared.format;
                        std::mem::swap(&mut self.local_buf, &mut shared.buf);
                    }
                }
                #[cfg(not(windows))]
                {
                    self.local_width = shared.width;
                    self.local_height = shared.height;
                    self.local_format = shared.format;
                    std::mem::swap(&mut self.local_buf, &mut shared.buf);
                }
                self.last_uploaded_seq = shared.frame_seq;
                dirty = true;
            }
        }

        #[cfg(windows)]
        if self.local_gpu_frame.is_some() {
            return EngineFrame::GpuTexture {
                frame: self.local_gpu_frame.as_ref(),
                dirty,
                fit_mode: self.fit_mode,
            };
        }

        EngineFrame::Texture {
            width: self.local_width,
            height: self.local_height,
            data: &self.local_buf,
            format: self.local_format,
            dirty,
            fit_mode: self.fit_mode,
        }
    }

    fn update_params(&mut self, speed: f32, fit_mode: FitMode, loop_playback: bool, volume: f32) {
        self.speed_x100
            .store((speed.clamp(0.25, 2.5) * 100.0) as u32, Ordering::Relaxed);
        self.volume_x100
            .store((volume.clamp(0.0, 1.0) * 100.0) as u32, Ordering::Relaxed);
        self.loop_playback.store(loop_playback, Ordering::Relaxed);
        self.fit_mode = fit_mode;
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    fn set_target_fps(&mut self, fps: u32) {
        self.target_fps.store(fps.clamp(10, 144), Ordering::Relaxed);
    }
}

fn set_status(telemetry: &Arc<Mutex<EngineTelemetry>>, msg: Option<String>) {
    if let Ok(mut t) = telemetry.lock() {
        t.notice = msg;
    }
}

struct AudioOutput {
    _sink: rodio::MixerDeviceSink,
    player: rodio::Player,
    channels: u16,
    sample_rate: u32,
}

impl AudioOutput {
    fn open(channels: u16, sample_rate: u32, volume: f32) -> Option<Self> {
        let mut sink = rodio::DeviceSinkBuilder::open_default_sink().ok()?;
        sink.log_on_drop(false);
        let player = rodio::Player::connect_new(sink.mixer());
        player.set_volume(volume);
        Some(Self {
            _sink: sink,
            player,
            channels,
            sample_rate,
        })
    }

    fn push_f32(&self, samples: Vec<f32>) {
        if samples.is_empty() || self.player.len() > 14 {
            return;
        }
        if let (Some(ch), Some(sr)) = (NonZero::new(self.channels), NonZero::new(self.sample_rate)) {
            self.player
                .append(rodio::buffer::SamplesBuffer::new(ch, sr, samples));
        }
    }
}

fn compute_capped_size(src_w: u32, src_h: u32, max_w: u32, max_h: u32) -> Option<(u32, u32)> {
    if src_w == 0 || src_h == 0 || max_w == 0 || max_h == 0 {
        return None;
    }
    if src_w <= max_w && src_h <= max_h {
        return None;
    }
    let scale = (max_w as f64 / src_w as f64).min(max_h as f64 / src_h as f64);
    let out_w = ((src_w as f64 * scale).round() as u32 & !1).max(2);
    let out_h = ((src_h as f64 * scale).round() as u32 & !1).max(2);
    Some((out_w, out_h))
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_mf_decoder(
    path: &str,
    max_size: (u32, u32),
    prefer_nv12: bool,
    dxgi_mgr: D3D11DeviceInfo,
    speed_x100: Arc<AtomicU32>,
    volume_x100: Arc<AtomicU32>,
    target_fps: Arc<AtomicU32>,
    loop_playback: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    latest: Arc<Mutex<SharedVideoState>>,
    telemetry: Arc<Mutex<EngineTelemetry>>,
) {
    use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, IMFDXGIBuffer, IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS,
        MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
        MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX,
        MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SOURCE_READER_D3D_MANAGER,
        MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_VERSION, MFAudioFormat_Float,
        MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Audio,
        MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_NV12, MFVideoFormat_RGB32,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::{GUID, Interface, PCWSTR};

    use crate::render::d3d11::SendableCom;

    const MF_SOURCE_READER_ANY_STREAM: u32 = 0xFFFF_FFFE;
    const FLAG_EOS: u32 = 2;
    const FLAG_TYPE_CHANGED: u32 = 0x20;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        if let Err(e) = MFStartup(MF_VERSION, 0) {
            set_status(&telemetry, Some(format!("Ошибка Media Foundation: {e}")));
            return;
        }

        let init_res: Result<
            (
                IMFSourceReader,
                u32,
                Option<u32>,
                PixelFormat,
                u32,
                u32,
                i32,
                f32,
                bool,
                bool,
                u16,
                u32,
            ),
            String,
        > = (|| {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 3).map_err(|e| format!("MFCreateAttributes: {e}"))?;
            let attrs = attrs.ok_or_else(|| "Пустые атрибуты MF".to_string())?;
            if let Some(ref mgr) = dxgi_mgr {
                let _ = attrs.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &mgr.0);
            }
            let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
            let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let reader = MFCreateSourceReaderFromURL(PCWSTR::from_raw(wide.as_ptr()), &attrs)
                .map_err(|_| {
                    "Не удалось открыть видео (поддерживаются MP4/MOV/WMV/AVI)".to_string()
                })?;

            let mut video_idx = None;
            let mut audio_idx = None;
            let mut native_dims: Option<(u32, u32)> = None;

            for i in 0..8u32 {
                let Ok(mt) = reader.GetNativeMediaType(i, 0) else {
                    break;
                };
                if let Ok(major) = mt.GetGUID(&MF_MT_MAJOR_TYPE) {
                    if major == MFMediaType_Video && video_idx.is_none() {
                        video_idx = Some(i);
                        if let Ok(fs) = mt.GetUINT64(&MF_MT_FRAME_SIZE) {
                            native_dims = Some(((fs >> 32) as u32, (fs & 0xFFFF_FFFF) as u32));
                        }
                    } else if major == MFMediaType_Audio && audio_idx.is_none() {
                        audio_idx = Some(i);
                    }
                }
            }

            let v_idx =
                video_idx.ok_or_else(|| "В файле не найдена видеодорожка".to_string())?;

            for i in 0..8u32 {
                let keep = Some(i) == video_idx || Some(i) == audio_idx;
                let _ = reader.SetStreamSelection(i, keep);
            }

            let scaled_dims = native_dims
                .and_then(|(nw, nh)| compute_capped_size(nw, nh, max_size.0, max_size.1));

            let configure_video_type =
                |sub_guid: &GUID, dims: Option<(u32, u32)>| -> Result<(), String> {
                    let vt = MFCreateMediaType().map_err(|e| format!("MFCreateMediaType: {e}"))?;
                    vt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                        .map_err(|e| format!("SetGUID major: {e}"))?;
                    vt.SetGUID(&MF_MT_SUBTYPE, sub_guid)
                        .map_err(|e| format!("SetGUID subtype: {e}"))?;
                    if let Some((sw, sh)) = dims {
                        let _ = vt.SetUINT64(&MF_MT_FRAME_SIZE, ((sw as u64) << 32) | (sh as u64));
                    }
                    reader
                        .SetCurrentMediaType(v_idx, None, &vt)
                        .map_err(|e| format!("SetCurrentMediaType: {e}"))
                };

            // На D3D11 DXGI: нативный NV12 идёт без копий, а VideoProcessorBlt точно переводит цвет на GPU
            let want_nv12 = dxgi_mgr.is_some() || prefer_nv12;
            let pix_fmt = if want_nv12 {
                if configure_video_type(&MFVideoFormat_NV12, scaled_dims).is_ok()
                    || configure_video_type(&MFVideoFormat_NV12, None).is_ok()
                {
                    PixelFormat::Nv12
                } else {
                    if configure_video_type(&MFVideoFormat_RGB32, scaled_dims).is_err() {
                        configure_video_type(&MFVideoFormat_RGB32, None)?;
                    }
                    PixelFormat::Bgra
                }
            } else {
                if configure_video_type(&MFVideoFormat_RGB32, scaled_dims).is_err() {
                    configure_video_type(&MFVideoFormat_RGB32, None)?;
                }
                PixelFormat::Bgra
            };

            let cur_v = reader
                .GetCurrentMediaType(v_idx)
                .map_err(|e| format!("GetCurrentMediaType video: {e}"))?;
            let frame_size = cur_v
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .map_err(|e| format!("Нет размера кадра: {e}"))?;
            let width = (frame_size >> 32) as u32;
            let height = (frame_size & 0xFFFF_FFFF) as u32;
            let default_stride = match pix_fmt {
                PixelFormat::Nv12 => width as i32,
                PixelFormat::Bgra => (width * 4) as i32,
            };
            let stride = cur_v
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|v| v as i32)
                .unwrap_or(default_stride);

            let yuv_bt601 = cur_v.GetUINT32(&MF_MT_YUV_MATRIX).ok() == Some(2);
            let full_range = cur_v.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).ok() == Some(1);

            let fps = cur_v
                .GetUINT64(&MF_MT_FRAME_RATE)
                .ok()
                .map(|fr| {
                    let num = (fr >> 32) as f32;
                    let den = (fr & 0xFFFF_FFFF) as f32;
                    if den > 0.0 {
                        (num / den).clamp(1.0, 240.0)
                    } else {
                        30.0
                    }
                })
                .unwrap_or(30.0);

            let mut active_audio_idx = None;
            let mut channels = 2u16;
            let mut sample_rate = 44100u32;

            if let Some(a_idx) = audio_idx {
                if let Ok(a_type) = MFCreateMediaType() {
                    if a_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).is_ok()
                        && a_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).is_ok()
                        && reader.SetCurrentMediaType(a_idx, None, &a_type).is_ok()
                    {
                        if let Ok(cur_a) = reader.GetCurrentMediaType(a_idx) {
                            channels = cur_a
                                .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
                                .unwrap_or(2)
                                .clamp(1, 8) as u16;
                            sample_rate = cur_a
                                .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                                .unwrap_or(44100)
                                .clamp(8000, 192000);
                            active_audio_idx = Some(a_idx);
                        }
                    }
                }
            }

            Ok((
                reader,
                v_idx,
                active_audio_idx,
                pix_fmt,
                width,
                height,
                stride,
                fps,
                yuv_bt601,
                full_range,
                channels,
                sample_rate,
            ))
        })();

        let (
            reader,
            v_idx,
            a_idx_opt,
            pix_fmt,
            mut width,
            mut height,
            mut stride,
            fps,
            mut yuv_bt601,
            mut full_range,
            channels,
            sample_rate,
        ) = match init_res {
            Ok(ok) => ok,
            Err(err) => {
                set_status(&telemetry, Some(err));
                let _ = MFShutdown();
                return;
            }
        };

        set_status(&telemetry, None);

        let initial_vol = (volume_x100.load(Ordering::Relaxed) as f32 / 100.0).clamp(0.0, 1.0);
        let mut audio_out: Option<AudioOutput> = if a_idx_opt.is_some() && initial_vol > 0.005 {
            AudioOutput::open(channels, sample_rate, initial_vol)
        } else {
            None
        };

        let mut base_pts_100ns: Option<i64> = None;
        let mut media_elapsed_sec = 0.0f64;
        let mut last_emitted_pts = -1.0f64;
        let mut last_wall = Instant::now();
        let mut was_paused = false;
        let mut last_vol = initial_vol;
        let mut last_speed = 1.0f32;
        let mut work_buf = Vec::new();

        while !stop.load(Ordering::Relaxed) {
            let is_paused = paused.load(Ordering::Relaxed);
            if is_paused {
                if !was_paused {
                    if let Some(a) = &audio_out {
                        a.player.pause();
                    }
                    was_paused = true;
                }
                thread::sleep(Duration::from_millis(80));
                last_wall = Instant::now();
                continue;
            }

            if was_paused {
                if let Some(a) = &audio_out {
                    a.player.play();
                }
                was_paused = false;
                last_wall = Instant::now();
            }

            let vol = (volume_x100.load(Ordering::Relaxed) as f32 / 100.0).clamp(0.0, 1.0);
            let speed = (speed_x100.load(Ordering::Relaxed) as f32 / 100.0).clamp(0.25, 2.5);
            let cap_fps = target_fps.load(Ordering::Relaxed).clamp(10, 144) as f64;

            if a_idx_opt.is_some() && vol > 0.005 && audio_out.is_none() {
                audio_out = AudioOutput::open(channels, sample_rate, vol);
                last_vol = vol;
            }

            if let Some(a) = &audio_out {
                if (vol - last_vol).abs() > 0.005 {
                    if vol <= 0.005 {
                        a.player.pause();
                        a.player.clear();
                    } else {
                        if last_vol <= 0.005 {
                            a.player.play();
                        }
                        a.player.set_volume(vol);
                    }
                    last_vol = vol;
                }
                if (speed - last_speed).abs() > 0.01 {
                    a.player.set_speed(speed);
                    last_speed = speed;
                }
            }

            let mut stream_index: u32 = 0;
            let mut flags: u32 = 0;
            let mut ts_100ns: i64 = 0;
            let mut sample = None;

            if reader
                .ReadSample(
                    MF_SOURCE_READER_ANY_STREAM,
                    0,
                    Some(&mut stream_index),
                    Some(&mut flags),
                    Some(&mut ts_100ns),
                    Some(&mut sample),
                )
                .is_err()
            {
                break;
            }

            if (flags & FLAG_EOS) != 0 {
                if loop_playback.load(Ordering::Relaxed) {
                    if let Ok(zero) = PROPVARIANT::try_from(&VARIANT::from(0i64)) {
                        if reader.SetCurrentPosition(&GUID::zeroed(), &zero).is_ok() {
                            if let Some(a) = &audio_out {
                                a.player.clear();
                                if vol > 0.005 {
                                    a.player.play();
                                }
                            }
                            base_pts_100ns = None;
                            media_elapsed_sec = 0.0;
                            last_emitted_pts = -1.0;
                            last_wall = Instant::now();
                            continue;
                        }
                    }
                }
                break;
            }

            if (flags & FLAG_TYPE_CHANGED) != 0 && stream_index == v_idx {
                if let Ok(cur_v) = reader.GetCurrentMediaType(v_idx) {
                    if let Ok(fs) = cur_v.GetUINT64(&MF_MT_FRAME_SIZE) {
                        width = ((fs >> 32) as u32).max(1);
                        height = ((fs & 0xFFFF_FFFF) as u32).max(1);
                        let def_stride = match pix_fmt {
                            PixelFormat::Nv12 => width as i32,
                            PixelFormat::Bgra => (width * 4) as i32,
                        };
                        stride = cur_v
                            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                            .map(|v| v as i32)
                            .unwrap_or(def_stride);
                        yuv_bt601 = cur_v.GetUINT32(&MF_MT_YUV_MATRIX).ok() == Some(2);
                        full_range =
                            cur_v.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).ok() == Some(1);
                    }
                }
            }

            let Some(sample) = sample else {
                continue;
            };

            if Some(stream_index) == a_idx_opt {
                if vol > 0.005 {
                    if let Some(a) = &audio_out {
                        if let Ok(buffer) = sample.ConvertToContiguousBuffer() {
                            let mut ptr: *mut u8 = std::ptr::null_mut();
                            let mut len: u32 = 0;
                            if buffer.Lock(&mut ptr, None, Some(&mut len)).is_ok() {
                                let sample_count = (len as usize) / std::mem::size_of::<f32>();
                                let mut f32_samples = vec![0.0f32; sample_count];
                                std::ptr::copy_nonoverlapping(
                                    ptr as *const f32,
                                    f32_samples.as_mut_ptr(),
                                    sample_count,
                                );
                                let _ = buffer.Unlock();
                                a.push_f32(f32_samples);
                            }
                        }
                    }
                }
                continue;
            }

            if stream_index != v_idx {
                continue;
            }

            let base = *base_pts_100ns.get_or_insert(ts_100ns);
            let pts_sec = ((ts_100ns - base).max(0) as f64) / 10_000_000.0;

            let now = Instant::now();
            media_elapsed_sec += now.duration_since(last_wall).as_secs_f64() * (speed as f64);
            last_wall = now;

            if pts_sec > media_elapsed_sec {
                let wait_sec = ((pts_sec - media_elapsed_sec) / speed as f64)
                    .min(1.0 / fps as f64 * 2.0 + 0.05);
                if wait_sec > 0.001 {
                    thread::sleep(Duration::from_secs_f64(wait_sec));
                    let after = Instant::now();
                    media_elapsed_sec +=
                        after.duration_since(last_wall).as_secs_f64() * (speed as f64);
                    last_wall = after;
                }
            } else if media_elapsed_sec - pts_sec > 0.25 {
                media_elapsed_sec = pts_sec;
            }

            if last_emitted_pts >= 0.0
                && ((pts_sec - last_emitted_pts) / speed as f64) < (0.88 / cap_fps)
            {
                continue;
            }

            // 1. Быстрый путь: Zero-Copy прямо из видеопамяти GPU
            if dxgi_mgr.is_some() {
                if let Ok(buf0) = sample.GetBufferByIndex(0) {
                    if let Ok(dxgi_buf) = buf0.cast::<IMFDXGIBuffer>() {
                        let mut tex: Option<ID3D11Texture2D> = None;
                        if dxgi_buf
                            .GetResource(
                                &ID3D11Texture2D::IID,
                                (&mut tex as *mut Option<ID3D11Texture2D>)
                                    .cast::<*mut std::ffi::c_void>(),
                            )
                            .is_ok()
                        {
                            let subresource = dxgi_buf.GetSubresourceIndex().unwrap_or(0);
                            if let Some(texture) = tex {
                                let gpu_ref = D3D11FrameRef {
                                    texture: SendableCom(texture),
                                    _sample: SendableCom(sample),
                                    subresource,
                                    width,
                                    height,
                                    is_yuv: pix_fmt == PixelFormat::Nv12,
                                    yuv_bt601,
                                    full_range,
                                };
                                last_emitted_pts = pts_sec;
                                if let Ok(mut shared) = latest.lock() {
                                    shared.gpu_frame = Some(gpu_ref);
                                    shared.width = width;
                                    shared.height = height;
                                    shared.format = pix_fmt;
                                    shared.frame_seq = shared.frame_seq.wrapping_add(1);
                                }
                                continue;
                            }
                        }
                    }
                }
            }

            // 2. Запасной путь, если кодек отдал буфер в RAM
            let Ok(buffer) = sample.ConvertToContiguousBuffer() else {
                continue;
            };

            let target_len = frame_byte_len(pix_fmt, width, height);
            work_buf.resize(target_len, 0);

            let copied = match pix_fmt {
                PixelFormat::Nv12 => copy_nv12_buffer(&buffer, width, height, stride, &mut work_buf),
                PixelFormat::Bgra => copy_bgra_buffer(&buffer, width, height, stride, &mut work_buf),
            };

            if !copied {
                continue;
            }

            last_emitted_pts = pts_sec;

            if let Ok(mut shared) = latest.lock() {
                shared.gpu_frame = None;
                shared.width = width;
                shared.height = height;
                shared.format = pix_fmt;
                std::mem::swap(&mut shared.buf, &mut work_buf);
                shared.frame_seq = shared.frame_seq.wrapping_add(1);
            }
        }

        let _ = MFShutdown();
    }
}

fn frame_byte_len(fmt: PixelFormat, width: u32, height: u32) -> usize {
    let w = width as usize;
    let h = height as usize;
    match fmt {
        PixelFormat::Bgra => w * h * 4,
        PixelFormat::Nv12 => {
            let uv_w = w.div_ceil(2);
            let uv_h = h.div_ceil(2);
            w * h + uv_w * uv_h * 2
        }
    }
}

#[cfg(windows)]
unsafe fn copy_nv12_buffer(
    buffer: &windows::Win32::Media::MediaFoundation::IMFMediaBuffer,
    width: u32,
    height: u32,
    stride: i32,
    dst: &mut [u8],
) -> bool {
    use windows::Win32::Media::MediaFoundation::IMF2DBuffer;
    use windows::core::Interface;

    let w = width as usize;
    let h = height as usize;
    let uv_w = w.div_ceil(2);
    let uv_h = h.div_ceil(2);
    let uv_row_bytes = uv_w * 2;
    let y_len = w * h;

    unsafe {
        if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
            let mut scan0: *mut u8 = std::ptr::null_mut();
            let mut pitch: i32 = 0;
            if buf2d.Lock2D(&mut scan0, &mut pitch).is_ok() {
                if pitch == w as i32 && w % 2 == 0 {
                    std::ptr::copy_nonoverlapping(
                        scan0,
                        dst.as_mut_ptr(),
                        y_len + uv_row_bytes * uv_h,
                    );
                } else if pitch > 0 {
                    let p = pitch as usize;
                    for y in 0..h {
                        std::ptr::copy_nonoverlapping(
                            scan0.add(y * p),
                            dst.as_mut_ptr().add(y * w),
                            w,
                        );
                    }
                    let uv_src = scan0.add(h * p);
                    for y in 0..uv_h {
                        std::ptr::copy_nonoverlapping(
                            uv_src.add(y * p),
                            dst.as_mut_ptr().add(y_len + y * uv_row_bytes),
                            uv_row_bytes,
                        );
                    }
                } else {
                    let _ = buf2d.Unlock2D();
                    return false;
                }
                let _ = buf2d.Unlock2D();
                return true;
            }
        }

        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len: u32 = 0;
        if buffer.Lock(&mut ptr, None, Some(&mut len)).is_ok() {
            let p = (stride.unsigned_abs() as usize).max(w);
            if (len as usize) >= p * (h + uv_h.saturating_sub(1)) + uv_row_bytes {
                if p == w && w % 2 == 0 {
                    std::ptr::copy_nonoverlapping(
                        ptr,
                        dst.as_mut_ptr(),
                        y_len + uv_row_bytes * uv_h,
                    );
                } else {
                    for y in 0..h {
                        std::ptr::copy_nonoverlapping(
                            ptr.add(y * p),
                            dst.as_mut_ptr().add(y * w),
                            w,
                        );
                    }
                    let uv_src = ptr.add(h * p);
                    for y in 0..uv_h {
                        std::ptr::copy_nonoverlapping(
                            uv_src.add(y * p),
                            dst.as_mut_ptr().add(y_len + y * uv_row_bytes),
                            uv_row_bytes,
                        );
                    }
                }
                let _ = buffer.Unlock();
                return true;
            }
            let _ = buffer.Unlock();
        }
        false
    }
}

#[cfg(windows)]
unsafe fn copy_bgra_buffer(
    buffer: &windows::Win32::Media::MediaFoundation::IMFMediaBuffer,
    width: u32,
    height: u32,
    stride: i32,
    dst: &mut [u8],
) -> bool {
    use windows::Win32::Media::MediaFoundation::IMF2DBuffer;
    use windows::core::Interface;

    let row_bytes = (width as usize) * 4;
    let h = height as usize;

    unsafe {
        if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
            let mut scan0: *mut u8 = std::ptr::null_mut();
            let mut pitch: i32 = 0;
            if buf2d.Lock2D(&mut scan0, &mut pitch).is_ok() {
                if pitch == row_bytes as i32 {
                    std::ptr::copy_nonoverlapping(scan0, dst.as_mut_ptr(), row_bytes * h);
                } else {
                    for y in 0..h {
                        let src = scan0.offset(y as isize * pitch as isize);
                        std::ptr::copy_nonoverlapping(
                            src,
                            dst.as_mut_ptr().add(y * row_bytes),
                            row_bytes,
                        );
                    }
                }
                let _ = buf2d.Unlock2D();
                return true;
            }
        }

        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len: u32 = 0;
        if buffer.Lock(&mut ptr, None, Some(&mut len)).is_ok() {
            let abs_stride = stride.unsigned_abs().max(width * 4) as usize;
            if (len as usize) >= abs_stride * (h.saturating_sub(1)) + row_bytes {
                if stride == row_bytes as i32 {
                    std::ptr::copy_nonoverlapping(ptr, dst.as_mut_ptr(), row_bytes * h);
                } else {
                    for y in 0..h {
                        let src_y = if stride < 0 { h - 1 - y } else { y };
                        let src = ptr.add(src_y * abs_stride);
                        std::ptr::copy_nonoverlapping(
                            src,
                            dst.as_mut_ptr().add(y * row_bytes),
                            row_bytes,
                        );
                    }
                }
                let _ = buffer.Unlock();
                return true;
            }
            let _ = buffer.Unlock();
        }
        false
    }
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
fn run_mf_decoder(
    _path: &str,
    _max_size: (u32, u32),
    _prefer_nv12: bool,
    _dxgi_mgr: D3D11DeviceInfo,
    _speed_x100: Arc<AtomicU32>,
    _volume_x100: Arc<AtomicU32>,
    _target_fps: Arc<AtomicU32>,
    _loop_playback: Arc<AtomicBool>,
    _paused: Arc<AtomicBool>,
    _stop: Arc<AtomicBool>,
    _latest: Arc<Mutex<SharedVideoState>>,
    telemetry: Arc<Mutex<EngineTelemetry>>,
) {
    set_status(
        &telemetry,
        Some("Видео-декодер Windows Media Foundation доступен только на Windows".into()),
    );
}