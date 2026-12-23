#[cfg(windows)]
mod imp {
    use std::mem::ManuallyDrop;

    use windows::Win32::Foundation::{HMODULE, HWND, RECT};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_WRITE,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_WRITE_DISCARD,
        D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV,
        D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC, D3D11_VIDEO_COLOR,
        D3D11_VIDEO_COLOR_0, D3D11_VIDEO_COLOR_RGBA, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
        D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
        D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_STREAM,
        D3D11_VIDEO_USAGE_PLAYBACK_NORMAL, D3D11_VPIV_DIMENSION_TEXTURE2D,
        D3D11_VPOV_DIMENSION_TEXTURE2D, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
        ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoContext1, ID3D11VideoDevice,
        ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
        ID3D11VideoProcessorOutputView,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_ALPHA_MODE_IGNORE, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
        DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P601, DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709,
        DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
        DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
    };
    use windows::Win32::Graphics::Dxgi::{
        DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
        DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice,
        IDXGIDevice1, IDXGIFactory2, IDXGISwapChain1,
    };
    use windows::Win32::Media::MediaFoundation::{IMFDXGIDeviceManager, MFCreateDXGIDeviceManager};
    use windows::core::Interface;

    use crate::core::types::FitMode;

    const BLUR_W: u32 = 48;
    const BLUR_H: u32 = 27;

    #[derive(Clone)]
    pub struct SendableCom<T>(pub T);
    unsafe impl<T> Send for SendableCom<T> {}
    unsafe impl<T> Sync for SendableCom<T> {}

    pub struct D3D11Presenter {
        pub device: ID3D11Device,
        pub context: ID3D11DeviceContext,
        video_device: ID3D11VideoDevice,
        video_context: ID3D11VideoContext,
        video_context1: Option<ID3D11VideoContext1>,
        vp_enum: ID3D11VideoProcessorEnumerator,
        vp: ID3D11VideoProcessor,
        swap_chain: IDXGISwapChain1,
        output_view: ID3D11VideoProcessorOutputView,
        _blur_tex: ID3D11Texture2D,
        blur_ov: ID3D11VideoProcessorOutputView,
        blur_iv: ID3D11VideoProcessorInputView,
        dxgi_manager: IMFDXGIDeviceManager,
        pub dst_w: u32,
        pub dst_h: u32,
        pub adapter_desc: String,
    }

    impl D3D11Presenter {
        pub fn new(hwnd_isize: isize, dst_w: u32, dst_h: u32) -> Result<Self, String> {
            let dst_w = dst_w.max(1);
            let dst_h = dst_h.max(1);
            let hwnd = HWND(hwnd_isize as *mut std::ffi::c_void);

            unsafe {
                let mut device: Option<ID3D11Device> = None;
                let mut context: Option<ID3D11DeviceContext> = None;
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
                .map_err(|e| format!("D3D11CreateDevice: {e}"))?;

                let device = device.ok_or_else(|| "Нет D3D11Device".to_string())?;
                let context = context.ok_or_else(|| "Нет D3D11DeviceContext".to_string())?;

                if let Ok(mt) = device.cast::<ID3D10Multithread>() {
                    let _ = mt.SetMultithreadProtected(true);
                }

                let mut reset_token: u32 = 0;
                let mut dxgi_manager: Option<IMFDXGIDeviceManager> = None;
                MFCreateDXGIDeviceManager(&mut reset_token, &mut dxgi_manager)
                    .map_err(|e| format!("MFCreateDXGIDeviceManager: {e}"))?;
                let dxgi_manager =
                    dxgi_manager.ok_or_else(|| "Нет IMFDXGIDeviceManager".to_string())?;
                dxgi_manager
                    .ResetDevice(&device, reset_token)
                    .map_err(|e| format!("ResetDevice: {e}"))?;

                let dxgi_device: IDXGIDevice =
                    device.cast().map_err(|e| format!("IDXGIDevice: {e}"))?;
                if let Ok(dxgi_dev1) = device.cast::<IDXGIDevice1>() {
                    let _ = dxgi_dev1.SetMaximumFrameLatency(1);
                }
                let adapter: IDXGIAdapter = dxgi_device
                    .GetAdapter()
                    .map_err(|e| format!("GetAdapter: {e}"))?;
                let adapter_desc = adapter
                    .GetDesc()
                    .map(|d| {
                        let end = d
                            .Description
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(d.Description.len());
                        let name = String::from_utf16_lossy(&d.Description[..end]);
                        format!("DX11 ({name})")
                    })
                    .unwrap_or_else(|_| "DX11".into());
                let factory: IDXGIFactory2 = adapter
                    .GetParent()
                    .map_err(|e| format!("IDXGIFactory2: {e}"))?;

                let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: dst_w,
                    Height: dst_h,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    Stereo: false.into(),
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    Flags: 0,
                };

                let swap_chain = factory
                    .CreateSwapChainForHwnd(&device, hwnd, &sc_desc, None, None)
                    .map_err(|e| format!("CreateSwapChainForHwnd: {e}"))?;
                let _ = factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);

                let video_device: ID3D11VideoDevice = device
                    .cast()
                    .map_err(|e| format!("ID3D11VideoDevice: {e}"))?;
                let video_context: ID3D11VideoContext = context
                    .cast()
                    .map_err(|e| format!("ID3D11VideoContext: {e}"))?;
                let video_context1 = context.cast::<ID3D11VideoContext1>().ok();

                let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                    InputFrameRate: DXGI_RATIONAL {
                        Numerator: 30,
                        Denominator: 1,
                    },
                    InputWidth: dst_w,
                    InputHeight: dst_h,
                    OutputFrameRate: DXGI_RATIONAL {
                        Numerator: 30,
                        Denominator: 1,
                    },
                    OutputWidth: dst_w,
                    OutputHeight: dst_h,
                    Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
                };

                let vp_enum = video_device
                    .CreateVideoProcessorEnumerator(&content_desc)
                    .map_err(|e| format!("CreateVideoProcessorEnumerator: {e}"))?;
                let vp = video_device
                    .CreateVideoProcessor(&vp_enum, 0)
                    .map_err(|e| format!("CreateVideoProcessor: {e}"))?;

                let back_buffer: ID3D11Texture2D = swap_chain
                    .GetBuffer(0)
                    .map_err(|e| format!("SwapChain GetBuffer: {e}"))?;
                let out_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                    },
                };
                let mut output_view: Option<ID3D11VideoProcessorOutputView> = None;
                video_device
                    .CreateVideoProcessorOutputView(
                        &back_buffer,
                        &vp_enum,
                        &out_desc,
                        Some(&mut output_view),
                    )
                    .map_err(|e| format!("CreateVideoProcessorOutputView: {e}"))?;
                let output_view = output_view.ok_or_else(|| "Нет OutputView".to_string())?;

                let blur_desc = D3D11_TEXTURE2D_DESC {
                    Width: BLUR_W,
                    Height: BLUR_H,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: 0,
                };
                let mut blur_tex: Option<ID3D11Texture2D> = None;
                device
                    .CreateTexture2D(&blur_desc, None, Some(&mut blur_tex))
                    .map_err(|e| format!("CreateTexture2D blur: {e}"))?;
                let blur_tex = blur_tex.ok_or_else(|| "Нет blur_tex".to_string())?;

                let mut blur_ov: Option<ID3D11VideoProcessorOutputView> = None;
                video_device
                    .CreateVideoProcessorOutputView(
                        &blur_tex,
                        &vp_enum,
                        &out_desc,
                        Some(&mut blur_ov),
                    )
                    .map_err(|e| format!("CreateVideoProcessorOutputView blur: {e}"))?;
                let blur_ov = blur_ov.ok_or_else(|| "Нет blur_ov".to_string())?;

                let blur_iv_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    FourCC: 0,
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_VPIV {
                            MipSlice: 0,
                            ArraySlice: 0,
                        },
                    },
                };
                let mut blur_iv: Option<ID3D11VideoProcessorInputView> = None;
                video_device
                    .CreateVideoProcessorInputView(
                        &blur_tex,
                        &vp_enum,
                        &blur_iv_desc,
                        Some(&mut blur_iv),
                    )
                    .map_err(|e| format!("CreateVideoProcessorInputView blur: {e}"))?;
                let blur_iv = blur_iv.ok_or_else(|| "Нет blur_iv".to_string())?;

                let bg_black = D3D11_VIDEO_COLOR {
                    Anonymous: D3D11_VIDEO_COLOR_0 {
                        RGBA: D3D11_VIDEO_COLOR_RGBA {
                            R: 0.0,
                            G: 0.0,
                            B: 0.0,
                            A: 1.0,
                        },
                    },
                };
                video_context.VideoProcessorSetOutputBackgroundColor(&vp, false, &bg_black);
                video_context.VideoProcessorSetStreamFrameFormat(
                    &vp,
                    0,
                    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                );
                video_context.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);

                Ok(Self {
                    device,
                    context,
                    video_device,
                    video_context,
                    video_context1,
                    vp_enum,
                    vp,
                    swap_chain,
                    output_view,
                    _blur_tex: blur_tex,
                    blur_ov,
                    blur_iv,
                    dxgi_manager,
                    dst_w,
                    dst_h,
                    adapter_desc,
                })
            }
        }

        pub fn dxgi_manager(&self) -> SendableCom<IMFDXGIDeviceManager> {
            SendableCom(self.dxgi_manager.clone())
        }

        pub fn create_dynamic_texture(
            &self,
            width: u32,
            height: u32,
            is_nv12: bool,
        ) -> Result<ID3D11Texture2D, String> {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width.max(2),
                Height: height.max(2),
                MipLevels: 1,
                ArraySize: 1,
                Format: if is_nv12 {
                    DXGI_FORMAT_NV12
                } else {
                    DXGI_FORMAT_B8G8R8A8_UNORM
                },
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
            };
            unsafe {
                let mut tex: Option<ID3D11Texture2D> = None;
                self.device
                    .CreateTexture2D(&desc, None, Some(&mut tex))
                    .map_err(|e| format!("CreateTexture2D dynamic: {e}"))?;
                tex.ok_or_else(|| "Пустая dynamic текстура".to_string())
            }
        }

        pub fn update_dynamic_bgra(
            &self,
            tex: &ID3D11Texture2D,
            width: u32,
            height: u32,
            bgra: &[u8],
        ) {
            let row_bytes = (width as usize) * 4;
            let h = height as usize;
            if bgra.len() < row_bytes * h {
                return;
            }
            unsafe {
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                if self
                    .context
                    .Map(tex, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                    .is_ok()
                {
                    let dst = mapped.pData as *mut u8;
                    let pitch = mapped.RowPitch as usize;
                    if pitch == row_bytes {
                        std::ptr::copy_nonoverlapping(bgra.as_ptr(), dst, row_bytes * h);
                    } else {
                        for y in 0..h {
                            std::ptr::copy_nonoverlapping(
                                bgra.as_ptr().add(y * row_bytes),
                                dst.add(y * pitch),
                                row_bytes,
                            );
                        }
                    }
                    self.context.Unmap(tex, 0);
                }
            }
        }

        pub fn update_dynamic_nv12(
            &self,
            tex: &ID3D11Texture2D,
            width: u32,
            height: u32,
            nv12: &[u8],
        ) {
            let w = width as usize;
            let h = height as usize;
            let uv_w = w.div_ceil(2);
            let uv_h = h.div_ceil(2);
            let uv_row = uv_w * 2;
            let y_len = w * h;
            if nv12.len() < y_len + uv_row * uv_h {
                return;
            }
            unsafe {
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                if self
                    .context
                    .Map(tex, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                    .is_ok()
                {
                    let dst = mapped.pData as *mut u8;
                    let pitch = mapped.RowPitch as usize;
                    if pitch == w && w % 2 == 0 {
                        std::ptr::copy_nonoverlapping(
                            nv12.as_ptr(),
                            dst,
                            y_len + uv_row * uv_h,
                        );
                    } else {
                        for y in 0..h {
                            std::ptr::copy_nonoverlapping(
                                nv12.as_ptr().add(y * w),
                                dst.add(y * pitch),
                                w,
                            );
                        }
                        let uv_dst = dst.add(h * pitch);
                        for y in 0..uv_h {
                            std::ptr::copy_nonoverlapping(
                                nv12.as_ptr().add(y_len + y * uv_row),
                                uv_dst.add(y * pitch),
                                uv_row,
                            );
                        }
                    }
                    self.context.Unmap(tex, 0);
                }
            }
        }

        #[allow(clippy::too_many_arguments)]
        pub fn render_texture(
            &self,
            tex: &ID3D11Texture2D,
            subresource: u32,
            src_w: u32,
            src_h: u32,
            fit_mode: FitMode,
            is_yuv: bool,
            yuv_bt601: bool,
            full_range: bool,
        ) -> Result<(), String> {
            let src_w = src_w.max(1);
            let src_h = src_h.max(1);

            let in_cs = if !is_yuv {
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
            } else if yuv_bt601 {
                if full_range {
                    DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P601
                } else {
                    DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601
                }
            } else if full_range {
                DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709
            } else {
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709
            };

            unsafe {
                let iv_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    FourCC: 0,
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_VPIV {
                            MipSlice: 0,
                            ArraySlice: subresource,
                        },
                    },
                };
                let mut input_view: Option<ID3D11VideoProcessorInputView> = None;
                self.video_device
                    .CreateVideoProcessorInputView(
                        tex,
                        &self.vp_enum,
                        &iv_desc,
                        Some(&mut input_view),
                    )
                    .map_err(|e| format!("CreateVideoProcessorInputView: {e}"))?;
                let input_view = input_view.ok_or_else(|| "Нет InputView".to_string())?;

                if let Some(vc1) = &self.video_context1 {
                    vc1.VideoProcessorSetStreamColorSpace1(&self.vp, 0, in_cs);
                    vc1.VideoProcessorSetOutputColorSpace1(
                        &self.vp,
                        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                    );
                }

                let full_src = RECT {
                    left: 0,
                    top: 0,
                    right: src_w as i32,
                    bottom: src_h as i32,
                };
                let full_dst = RECT {
                    left: 0,
                    top: 0,
                    right: self.dst_w as i32,
                    bottom: self.dst_h as i32,
                };

                if fit_mode == FitMode::FitBlur {
                    let blur_rect = RECT {
                        left: 0,
                        top: 0,
                        right: BLUR_W as i32,
                        bottom: BLUR_H as i32,
                    };
                    let fill_src = calc_fill_src_rect(src_w, src_h, self.dst_w, self.dst_h);

                    self.video_context
                        .VideoProcessorSetStreamSourceRect(&self.vp, 0, true, Some(&fill_src));
                    self.video_context
                        .VideoProcessorSetStreamDestRect(&self.vp, 0, true, Some(&blur_rect));
                    self.video_context
                        .VideoProcessorSetStreamAlpha(&self.vp, 0, false, 1.0);
                    let mut s_blur = [D3D11_VIDEO_PROCESSOR_STREAM {
                        Enable: true.into(),
                        pInputSurface: ManuallyDrop::new(Some(input_view.clone())),
                        ..Default::default()
                    }];
                    let _ = self.video_context.VideoProcessorBlt(
                        &self.vp,
                        &self.blur_ov,
                        0,
                        &s_blur,
                    );
                    ManuallyDrop::drop(&mut s_blur[0].pInputSurface);

                    if let Some(vc1) = &self.video_context1 {
                        vc1.VideoProcessorSetStreamColorSpace1(
                            &self.vp,
                            0,
                            DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                        );
                    }
                    self.video_context
                        .VideoProcessorSetStreamSourceRect(&self.vp, 0, true, Some(&blur_rect));
                    self.video_context
                        .VideoProcessorSetStreamDestRect(&self.vp, 0, true, Some(&full_dst));
                    self.video_context
                        .VideoProcessorSetStreamAlpha(&self.vp, 0, true, 0.45);
                    let mut s_bg = [D3D11_VIDEO_PROCESSOR_STREAM {
                        Enable: true.into(),
                        pInputSurface: ManuallyDrop::new(Some(self.blur_iv.clone())),
                        ..Default::default()
                    }];
                    let _ = self.video_context.VideoProcessorBlt(
                        &self.vp,
                        &self.output_view,
                        0,
                        &s_bg,
                    );
                    ManuallyDrop::drop(&mut s_bg[0].pInputSurface);

                    if let Some(vc1) = &self.video_context1 {
                        vc1.VideoProcessorSetStreamColorSpace1(&self.vp, 0, in_cs);
                    }
                    let fit_dst = calc_fit_dst_rect(src_w, src_h, self.dst_w, self.dst_h);
                    self.video_context
                        .VideoProcessorSetStreamSourceRect(&self.vp, 0, true, Some(&full_src));
                    self.video_context
                        .VideoProcessorSetStreamDestRect(&self.vp, 0, true, Some(&fit_dst));
                    self.video_context
                        .VideoProcessorSetStreamAlpha(&self.vp, 0, false, 1.0);
                    let mut s_fg = [D3D11_VIDEO_PROCESSOR_STREAM {
                        Enable: true.into(),
                        OutputIndex: 1,
                        pInputSurface: ManuallyDrop::new(Some(input_view)),
                        ..Default::default()
                    }];
                    let blt_res = self.video_context.VideoProcessorBlt(
                        &self.vp,
                        &self.output_view,
                        0,
                        &s_fg,
                    );
                    ManuallyDrop::drop(&mut s_fg[0].pInputSurface);
                    blt_res.map_err(|e| format!("VideoProcessorBlt FitBlur: {e}"))?;
                } else {
                    let (src_rect, dst_rect) = match fit_mode {
                        FitMode::Fill => {
                            (calc_fill_src_rect(src_w, src_h, self.dst_w, self.dst_h), full_dst)
                        }
                        FitMode::Fit => {
                            (full_src, calc_fit_dst_rect(src_w, src_h, self.dst_w, self.dst_h))
                        }
                        FitMode::Stretch => (full_src, full_dst),
                        FitMode::Center => calc_center_rects(src_w, src_h, self.dst_w, self.dst_h),
                        FitMode::FitBlur => unreachable!(),
                    };

                    self.video_context
                        .VideoProcessorSetStreamSourceRect(&self.vp, 0, true, Some(&src_rect));
                    self.video_context
                        .VideoProcessorSetStreamDestRect(&self.vp, 0, true, Some(&dst_rect));
                    self.video_context
                        .VideoProcessorSetStreamAlpha(&self.vp, 0, false, 1.0);
                    let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
                        Enable: true.into(),
                        pInputSurface: ManuallyDrop::new(Some(input_view)),
                        ..Default::default()
                    }];
                    let blt_res = self.video_context.VideoProcessorBlt(
                        &self.vp,
                        &self.output_view,
                        0,
                        &streams,
                    );
                    ManuallyDrop::drop(&mut streams[0].pInputSurface);
                    blt_res.map_err(|e| format!("VideoProcessorBlt: {e}"))?;
                }

                let hr = self.swap_chain.Present(0, DXGI_PRESENT(0));
                if hr.is_err() {
                    return Err(format!("SwapChain Present failed: {hr:?}"));
                }
                Ok(())
            }
        }
    }

    fn calc_fill_src_rect(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> RECT {
        let sa = src_w as f64 / src_h as f64;
        let da = dst_w as f64 / dst_h as f64;
        if da > sa {
            let crop_h = ((src_w as f64 / da).round() as i32).clamp(1, src_h as i32);
            let top = ((src_h as i32 - crop_h) / 2).max(0);
            RECT {
                left: 0,
                top,
                right: src_w as i32,
                bottom: top + crop_h,
            }
        } else {
            let crop_w = ((src_h as f64 * da).round() as i32).clamp(1, src_w as i32);
            let left = ((src_w as i32 - crop_w) / 2).max(0);
            RECT {
                left,
                top: 0,
                right: left + crop_w,
                bottom: src_h as i32,
            }
        }
    }

    fn calc_fit_dst_rect(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> RECT {
        let sa = src_w as f64 / src_h as f64;
        let da = dst_w as f64 / dst_h as f64;
        if da > sa {
            let out_w = ((dst_h as f64 * sa).round() as i32).clamp(1, dst_w as i32);
            let left = ((dst_w as i32 - out_w) / 2).max(0);
            RECT {
                left,
                top: 0,
                right: left + out_w,
                bottom: dst_h as i32,
            }
        } else {
            let out_h = ((dst_w as f64 / sa).round() as i32).clamp(1, dst_h as i32);
            let top = ((dst_h as i32 - out_h) / 2).max(0);
            RECT {
                left: 0,
                top,
                right: dst_w as i32,
                bottom: top + out_h,
            }
        }
    }

    fn calc_center_rects(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> (RECT, RECT) {
        let copy_w = src_w.min(dst_w) as i32;
        let copy_h = src_h.min(dst_h) as i32;
        let sl = ((src_w as i32 - copy_w) / 2).max(0);
        let st = ((src_h as i32 - copy_h) / 2).max(0);
        let dl = ((dst_w as i32 - copy_w) / 2).max(0);
        let dt = ((dst_h as i32 - copy_h) / 2).max(0);
        (
            RECT {
                left: sl,
                top: st,
                right: sl + copy_w,
                bottom: st + copy_h,
            },
            RECT {
                left: dl,
                top: dt,
                right: dl + copy_w,
                bottom: dt + copy_h,
            },
        )
    }
}

#[cfg(windows)]
pub use imp::{D3D11Presenter, SendableCom};