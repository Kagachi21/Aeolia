//! Shared render host for the native Pill (issue #11, ADR-0005).
//!
//! One process, one D3D11 device with BGRA support, one HWND swap chain.
//! Direct2D/DirectWrite derives from that same device's IDXGIDevice, and the
//! egui-directx11 renderer is created on that same device (initialized here,
//! drawn only in Expanded Mode - ticket #03). Frame order is exactly:
//! HLSL glass -> D2D/DirectWrite clock + date -> egui (Expanded only) -> Present.
//!
//! Environment findings preserved from the validated prototype:
//!   * CreateBitmapFromDxgiSurface needs TARGET | CANNOT_DRAW on this machine;
//!   * shader resource views need an explicit D3D11_TEX2D_SRV { MipLevels: 1 };
//!   * fxc DXBC (not dxc DXIL) is required for D3D11 shader creation.

use crate::app_state::{FrameSnapshot, InputEvent, Intent};
use crate::expanded_ui;
use crate::geometry::PhysicalRect;
use std::mem;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, D2D1_BITMAP_OPTIONS, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, ID2D1Bitmap1, ID2D1Device,
    ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{
    D3D11_SRV_DIMENSION_TEXTURE2D, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
    D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDeviceAndSwapChain, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_READ, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SAMPLER_DESC,
    D3D11_SDK_VERSION, D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0,
    D3D11_SUBRESOURCE_DATA, D3D11_TEX2D_SRV, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11_VIEWPORT, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    ID3D11Buffer, ID3D11DepthStencilView, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11Resource, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL,
    IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_MODE_SCALING_UNSPECIFIED,
    DXGI_MODE_SCANLINE_ORDER_UNSPECIFIED, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGISurface, IDXGISwapChain, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_CHAIN_DESC,
    DXGI_SWAP_EFFECT_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

/// Mirrors `cbuffer GlassConstants : register(b0)` in GlassGPU.hlsl.
#[repr(C)]
#[derive(Clone, Copy)]
struct GlassConstants {
    lens: [[f32; 4]; 32],
    crop_rect: [f32; 4],
    desktop_info: [f32; 4],
    pass_info: [f32; 4],
    source_region: [f32; 4],
    detail_region: [f32; 4],
}

/// Mirrors the generated `cbuffer LegacyGlassParams : register(b1)`.
#[repr(C)]
#[derive(Clone, Copy)]
struct LegacyParams {
    values: [f32; 32],
}

pub struct InitReport {
    pub driver: &'static str,
    pub feature_level: u32,
    pub device: usize,
    pub context: usize,
    pub swapchain: usize,
    pub d2d_device: usize,
    pub d2d_context: usize,
    pub dwrite_factory: usize,
    pub glass_shader: &'static str,
    /// True when the D3D11 glass texture was seeded from a real live desktop
    /// sample (issue #20). Never an assumption: GDI denial is reported as-is.
    pub glass_live: bool,
    /// Honest provenance of the glass texture pixels.
    pub glass_note: String,
    pub egui_renderer: bool,
}

pub struct FrameReport {
    pub frame: u32,
    pub state_line: String,
    #[allow(dead_code)]
    pub clock_text: String,
    #[allow(dead_code)]
    pub date_text: String,
    pub glass_draw: &'static str,
    pub d2d_draw: &'static str,
    pub egui_draw: &'static str,
    pub present_hr: i32,
}

/// One CPU-readable copy of the composed D3D11 back buffer.
///
/// This is ADVISORY EVIDENCE ONLY (issue #27). It is never compared by the
/// Golden Matrix, never used as a pixel gate, and never claimed as pixel
/// parity with any other renderer. It exists so a human can see a real frame
/// of the native island instead of a GDI capture of a flip-model swap chain.
#[derive(Clone, Debug)]
pub struct BackBufferCapture {
    /// Packed top-down RGBA bytes (BGRA from the swap chain is converted here).
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Honest provenance. Always `d3d11-back-buffer-readback`.
    pub source: &'static str,
}

pub struct RenderHost {
    // Held explicitly for app lifetime: never rely on a D2D target being the
    // last reference to the D3D device (ADR-0005).
    #[allow(dead_code)]
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swapchain: IDXGISwapChain,
    rtv: Option<ID3D11RenderTargetView>,
    d2d_context: ID2D1DeviceContext,
    d2d_bitmap: Option<ID2D1Bitmap1>,
    clock_format: IDWriteTextFormat,
    date_format: IDWriteTextFormat,
    text_brush: windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    egui_ctx: egui::Context,
    egui_renderer: egui_directx11::Renderer,
    glass_vs: Option<ID3D11VertexShader>,
    glass_ps: Option<ID3D11PixelShader>,
    glass_sampler: Option<ID3D11SamplerState>,
    /// Kept alive so the glass texture can be refreshed with new desktop bytes
    /// without recreating the shader resource view (issue #20).
    glass_texture: Option<ID3D11Texture2D>,
    glass_srv: Option<ID3D11ShaderResourceView>,
    glass_cb: Option<ID3D11Buffer>,
    legacy_cb: Option<ID3D11Buffer>,
    shader_status: &'static str,
    driver: &'static str,
    feature_level: u32,
    width: u32,
    height: u32,
    /// One-shot advisory readback request. Set by
    /// `request_back_buffer_capture`, consumed immediately before Present.
    pending_back_buffer_capture: bool,
    /// Result of the last requested readback; taken by
    /// `take_back_buffer_capture`. An `Err` is an honest failure, never a
    /// placeholder image.
    last_back_buffer_capture: Option<std::result::Result<BackBufferCapture, String>>,
}

fn glass_constants(width: f32, height: f32) -> GlassConstants {
    let mut c = GlassConstants {
        lens: [[0.0; 4]; 32],
        crop_rect: [0.0, 0.0, width, height],
        desktop_info: [1920.0, 1080.0, 1.0, 0.0],
        pass_info: [1.0 / width, 1.0 / height, 1.0, 0.5],
        source_region: [1.0, 1.0, 0.0, 0.0],
        detail_region: [1.0, 1.0, 0.0, 0.0],
    };
    let half_w = width / 2.0;
    let half_h = height / 2.0;
    let rim_cap = 24.0f32;
    let rim_radius = half_h.min(rim_cap);
    let inv_rim = 1.0 / rim_radius.max(1.0);
    let a = 0.7f32;
    let b = 2.3f32;
    let cparam = 5.2f32;
    let d = 6.9f32;
    let log_base = (cparam * std::f32::consts::E).log2();
    let bevel = 0.0f32;
    let param_d = d * (1.0 - bevel) + d * 0.58 * bevel;
    let decay = param_d * log_base;
    let edge_loss = b * (-a * log_base).exp2();
    let spec = 0.30f32;
    let reflect_scale = 0.0f32 * 0.72 + spec * 0.42;

    c.lens[2] = [0.0, 0.0, -1.0 / half_w, 0.0];
    c.lens[3] = [0.0, rim_cap, -1.0 / half_h, 0.0];
    c.lens[6] = [0.0, rim_radius, inv_rim, 0.0];
    c.lens[10] = [0.0, edge_loss, 0.0, 0.0];
    c.lens[12] = [0.0, decay, 2.0 * decay * 0.69314718, 0.0];
    c.lens[15] = [0.0, 0.16 * (b * 0.45), 0.14 + 0.35 * spec, 0.0];
    c.lens[16] = [0.0, reflect_scale, reflect_scale.sqrt(), 0.0];
    c.lens[22] = [0.0, 0.0, 1.0 / (half_w * 0.7), 0.0];
    c.lens[23] = [0.0, 0.0, 1.0 / (half_h * 1.5), 0.0];
    c.lens[25] = [0.0, 0.0, 0.0, 1.0];
    c.lens[26] = [0.0, 1.0 / 18.0, 1.0 / 18.0, rim_radius + 4.0];
    c.lens[28] = [0.0, 0.0, 1.0 / (240.0 * 0.72), 0.0];
    c.lens[29] = [0.0, 0.0, 1.0 / (88.0 * 0.95), 0.0];
    c.lens[30] = [0.0, rim_radius * 1.5, 0.0, 0.0];
    c.lens[31] = [0.0, 1.8, 1.0 / (0.2 - 1.8), 0.0];
    c
}

fn legacy_params(width: f32, height: f32) -> LegacyParams {
    let mut p = LegacyParams { values: [0.0; 32] };
    p.values[0] = width; // srcW
    p.values[1] = height; // srcH
    p.values[2] = width / 2.0; // notchW
    p.values[3] = height; // notchH
    p.values[6] = 40.0; // bottomCornerR
    p.values[7] = 40.0; // topCornerR
    p.values[8] = 3.0; // powerFactor
    p.values[9] = 0.7; // u_a
    p.values[10] = 2.3; // u_b
    p.values[11] = 5.2; // u_c
    p.values[12] = 6.9; // u_d
    p.values[13] = 1.0; // u_fPower
    p.values[14] = 0.05; // u_noise
    p.values[15] = 0.30; // u_glowWeight
    p.values[17] = 0.06; // u_glowEdge0
    p.values[19] = 0.20; // u_chroma
    p.values[20] = 1.0; // satFactor
    p.values[26] = 0.5; // highlightStrength
    p.values[28] = 0.5; // lightX
    p.values[29] = 0.2; // lightY
    p.values[30] = 1.0; // edgeBend
    p
}

/// Nearest-neighbour resample of raw RGBA desktop bytes into the fixed 64x64
/// glass texture. No base64 string and no HLSL change is involved; the shader
/// keeps sampling the same `ID3D11ShaderResourceView`.
fn resample_rgba(pixels: &[u8], src_w: i32, src_h: i32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    let (sw, sh) = (src_w.max(1) as usize, src_h.max(1) as usize);
    if pixels.len() < sw * sh * 4 {
        return vec![0u8; dst_w as usize * dst_h as usize * 4];
    }
    let mut out = vec![0u8; dst_w as usize * dst_h as usize * 4];
    for y in 0..dst_h as usize {
        let sy = (y * sh / dst_h as usize).min(sh - 1);
        for x in 0..dst_w as usize {
            let sx = (x * sw / dst_w as usize).min(sw - 1);
            let src = (sy * sw + sx) * 4;
            let dst = (y * dst_w as usize + x) * 4;
            out[dst..dst + 4].copy_from_slice(&pixels[src..src + 4]);
        }
    }
    out
}

/// Deterministic procedural fallback used in `--self-test` or when the live
/// GDI adapter is denied. It is reported honestly as NOT live.
fn procedural_glass_pixels(w: u32, h: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            pixels[i] = (x * 4) as u8;
            pixels[i + 1] = (y * 4) as u8;
            pixels[i + 2] = 200;
            pixels[i + 3] = 255;
        }
    }
    pixels
}

impl RenderHost {
    /// `sample_desktop` is false for `--self-test` (no live OS pixels) and
    /// true for the interactive shell. The glass sampler can only claim a
    /// live desktop feed in the latter case.
    pub fn new(
        hwnd: HWND,
        rect: PhysicalRect,
        egui_ctx: egui::Context,
        sample_desktop: bool,
    ) -> Result<(Self, InitReport)> {
        let width = rect.width;
        let height = rect.height;
        unsafe {
            println!("[host] step: create D3D11 device + swap chain (BGRA)");
            let (device, context, swapchain, driver, feature_level) =
                Self::create_device(hwnd, width, height)?;

            println!("[host] step: GetBuffer + CreateRenderTargetView");
            let back_buffer: ID3D11Texture2D = swapchain.GetBuffer(0)?;
            let mut rtv_opt = None;
            device.CreateRenderTargetView(&back_buffer, None, Some(&mut rtv_opt))?;

            println!("[host] step: D2D factory/device/context from the same IDXGIDevice");
            let dxgi_device: IDXGIDevice = device.cast()?;
            let d2d_factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device: ID2D1Device = d2d_factory.CreateDevice(&dxgi_device)?;
            let d2d_context: ID2D1DeviceContext =
                d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            println!("[host] step: CreateBitmapFromDxgiSurface (shared back buffer)");
            let surface: IDXGISurface = back_buffer.cast()?;
            let d2d_bitmap = Self::bitmap_from_surface(&d2d_context, &surface)?;

            println!("[host] step: DirectWrite factory + clock/date text formats");
            egui_ctx.set_pixels_per_point(1.0);
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let clock_format: IDWriteTextFormat = dwrite.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                16.0,
                w!("id-ID"),
            )?;
            let date_format: IDWriteTextFormat = dwrite.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                9.0,
                w!("id-ID"),
            )?;
            let text_brush = d2d_context.CreateSolidColorBrush(
                &D2D1_COLOR_F { r: 0.85, g: 0.95, b: 1.0, a: 1.0 },
                None,
            )?;

            println!("[host] step: egui-directx11::Renderer::new(same device)");
            let egui_renderer = egui_directx11::Renderer::new(&device)?;

            println!("[host] step: glass VS/PS/sampler/texture/cbuffers");
            let status = env!("AEOLIA_SHADER_STATUS");
            let (glass_vs, glass_ps, glass_sampler, glass_texture, glass_srv, glass_cb,
                 legacy_cb, glass_live, glass_note) =
                if status == "COMPILED" {
                    let vs_blob = std::fs::read(env!("AEOLIA_SHADER_VS"))?;
                    let ps_blob = std::fs::read(env!("AEOLIA_SHADER_PS"))?;
                    let mut vs = None;
                    let mut ps = None;
                    println!("[host] glass: CreateVertexShader ({} bytes)", vs_blob.len());
                    device.CreateVertexShader(&vs_blob, None, Some(&mut vs))?;
                    println!("[host] glass: CreatePixelShader ({} bytes)", ps_blob.len());
                    device.CreatePixelShader(&ps_blob, None, Some(&mut ps))?;

                    let sampler_desc = D3D11_SAMPLER_DESC {
                        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                        MipLODBias: 0.0,
                        MaxAnisotropy: 1,
                        ComparisonFunc: D3D11_COMPARISON_NEVER,
                        BorderColor: [0.0; 4],
                        MinLOD: 0.0,
                        MaxLOD: 3.4028235e38,
                    };
                    let mut sampler = None;
                    device.CreateSamplerState(&sampler_desc, Some(&mut sampler))?;

                    // Issue #20: feed the glass sampler from a real live
                    // desktop sample when the interactive host asks for one.
                    // The GDI adapter supplies raw RGBA bytes (never base64);
                    // a denial is reported honestly and falls back to the
                    // procedural gradient without changing any HLSL source.
                    let tex_w = 64u32;
                    let tex_h = 64u32;
                    let (pixels, glass_live, glass_note) = if sample_desktop {
                        let monitor = crate::shell::monitor_dip(hwnd);
                        let physical = crate::geometry::logical_to_physical(
                            crate::geometry::LogicalRect {
                                x: 0,
                                y: 0,
                                width: monitor.width.max(1) as u32,
                                height: monitor.height.max(1) as u32,
                            },
                            crate::shell::dpi_scale(hwnd),
                        );
                        match crate::capture::live_glass_sample(physical) {
                            Ok(sample) => (
                                resample_rgba(
                                    &sample.pixels, sample.width, sample.height, tex_w, tex_h,
                                ),
                                true,
                                sample.note,
                            ),
                            Err(e) => (
                                procedural_glass_pixels(tex_w, tex_h),
                                false,
                                e,
                            ),
                        }
                    } else {
                        (
                            procedural_glass_pixels(tex_w, tex_h),
                            false,
                            "self-test: fixture backend, no live desktop sample".to_string(),
                        )
                    };
                    let tex_desc = D3D11_TEXTURE2D_DESC {
                        Width: tex_w,
                        Height: tex_h,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                        CPUAccessFlags: 0,
                        MiscFlags: 0,
                    };
                    let initial = D3D11_SUBRESOURCE_DATA {
                        pSysMem: pixels.as_ptr() as *const _,
                        SysMemPitch: tex_w * 4,
                        SysMemSlicePitch: 0,
                    };
                    let mut texture = None;
                    device.CreateTexture2D(&tex_desc, Some(&initial), Some(&mut texture))?;
                    let texture = texture.unwrap();
                    // Explicit TEX2D_SRV { MipLevels: 1 }: a zeroed union fails
                    // with E_INVALIDARG on this machine.
                    let srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
                        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                            Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
                        },
                    };
                    let mut srv = None;
                    device.CreateShaderResourceView(&texture, Some(&srv_desc), Some(&mut srv))?;

                    let mut cb = None;
                    Self::create_constant_buffer(&device, &glass_constants(width as f32, height as f32), &mut cb)?;
                    let mut lcb = None;
                    Self::create_constant_buffer(&device, &legacy_params(width as f32, height as f32), &mut lcb)?;
                    (vs, ps, sampler, Some(texture), srv, cb, lcb, glass_live, glass_note)
                } else {
                    (
                        None, None, None, None, None, None, None,
                        false,
                        "glass shader not compiled; no texture seam".to_string(),
                    )
                };

            let report = InitReport {
                driver,
                feature_level: feature_level.0 as u32,
                device: device.as_raw() as usize,
                context: context.as_raw() as usize,
                swapchain: swapchain.as_raw() as usize,
                d2d_device: d2d_device.as_raw() as usize,
                d2d_context: d2d_context.as_raw() as usize,
                dwrite_factory: dwrite.as_raw() as usize,
                glass_shader: status,
                glass_live,
                glass_note: glass_note.clone(),
                egui_renderer: true,
            };

            Ok((
                Self {
                    device,
                    context,
                    swapchain,
                    rtv: rtv_opt,
                    d2d_context,
                    d2d_bitmap: Some(d2d_bitmap),
                    clock_format,
                    date_format,
                    text_brush,
                    egui_ctx,
                    egui_renderer,
                    glass_vs,
                    glass_ps,
                    glass_sampler,
                    glass_texture,
                    glass_srv,
                    glass_cb,
                    legacy_cb,
                    shader_status: status,
                    driver,
                    feature_level: feature_level.0 as u32,
                    width,
                    height,
                    pending_back_buffer_capture: false,
                    last_back_buffer_capture: None,
                },
                report,
            ))
        }
    }

    /// Re-create the D2D target bitmap from a swap-chain surface. The variant
    /// ordering matters on this machine (see README environment findings).
    fn bitmap_from_surface(
        context: &ID2D1DeviceContext,
        surface: &IDXGISurface,
    ) -> Result<ID2D1Bitmap1> {
        unsafe {
        let variants: [(&str, D2D1_ALPHA_MODE, D2D1_BITMAP_OPTIONS); 4] = [
            ("premultiplied+TARGET", D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BITMAP_OPTIONS_TARGET),
            ("ignore+TARGET", D2D1_ALPHA_MODE_IGNORE, D2D1_BITMAP_OPTIONS_TARGET),
            (
                "premultiplied+TARGET|CANNOT_DRAW",
                D2D1_ALPHA_MODE_PREMULTIPLIED,
                D2D1_BITMAP_OPTIONS(
                    D2D1_BITMAP_OPTIONS_TARGET.0 | D2D1_BITMAP_OPTIONS_CANNOT_DRAW.0,
                ),
            ),
            ("default properties (None)", D2D1_ALPHA_MODE_IGNORE, D2D1_BITMAP_OPTIONS(0)),
        ];
        for (label, alpha, options) in variants {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: alpha,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: options,
                colorContext: mem::zeroed(),
            };
            match context.CreateBitmapFromDxgiSurface(surface, Some(&props)) {
                Ok(b) => {
                    println!("[host] D2D bitmap variant OK: {label}");
                    return Ok(b);
                }
                Err(e) => println!("[host] D2D bitmap variant '{label}' failed: {e}"),
            }
        }
        Err(windows::core::Error::new(
            windows::Win32::Foundation::E_FAIL,
            "all CreateBitmapFromDxgiSurface variants failed",
        ))
        }
    }

    /// Resize the shared swap chain when the island changes between the 150x36
    /// Pill and the measured Expanded card. All references to the old back
    /// buffer are released first, as DXGI requires for `ResizeBuffers`.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == self.width && height == self.height {
            return Ok(());
        }
        unsafe {
            let _ = self.rtv.take();
            let _ = self.d2d_bitmap.take();
            self.d2d_context.SetTarget(None);
            self.swapchain.ResizeBuffers(
                0,
                width,
                height,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
            let back_buffer: ID3D11Texture2D = self.swapchain.GetBuffer(0)?;
            let mut rtv = None;
            self.device.CreateRenderTargetView(&back_buffer, None, Some(&mut rtv))?;
            self.rtv = rtv;
            let surface: IDXGISurface = back_buffer.cast()?;
            self.d2d_bitmap = Some(Self::bitmap_from_surface(&self.d2d_context, &surface)?);
            if self.shader_status == "COMPILED" {
                Self::create_constant_buffer(
                    &self.device,
                    &glass_constants(width as f32, height as f32),
                    &mut self.glass_cb,
                )?;
                Self::create_constant_buffer(
                    &self.device,
                    &legacy_params(width as f32, height as f32),
                    &mut self.legacy_cb,
                )?;
            }
            self.width = width;
            self.height = height;
            println!("[host] swap chain resized to {}x{} (measured card geometry)", width, height);
        }
        Ok(())
    }

    unsafe fn create_constant_buffer<T: Copy>(
        device: &ID3D11Device,
        data: &T,
        out: &mut Option<ID3D11Buffer>,
    ) -> Result<()> {
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: mem::size_of::<T>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let initial = D3D11_SUBRESOURCE_DATA {
            pSysMem: data as *const T as *const _,
            SysMemPitch: 0,
            SysMemSlicePitch: 0,
        };
        device.CreateBuffer(&desc, Some(&initial), Some(out as *mut Option<ID3D11Buffer>))
    }

    unsafe fn create_device(
        hwnd: HWND,
        width: u32,
        height: u32,
    ) -> Result<(ID3D11Device, ID3D11DeviceContext, IDXGISwapChain, &'static str, D3D_FEATURE_LEVEL)> {
        let swap_desc = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_MODE_DESC {
                Width: width,
                Height: height,
                RefreshRate: DXGI_RATIONAL { Numerator: 60, Denominator: 1 },
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                ScanlineOrdering: DXGI_MODE_SCANLINE_ORDER_UNSPECIFIED,
                Scaling: DXGI_MODE_SCALING_UNSPECIFIED,
            },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            OutputWindow: hwnd,
            Windowed: windows::core::BOOL(1),
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            Flags: 0,
        };
        let levels = [D3D_FEATURE_LEVEL_11_0];
        for (driver, dt) in [
            ("HARDWARE", D3D_DRIVER_TYPE_HARDWARE),
            ("WARP", D3D_DRIVER_TYPE_WARP),
        ] {
            let mut device = None;
            let mut context = None;
            let mut swapchain = None;
            let mut feature_level = D3D_FEATURE_LEVEL(0);
            let result = D3D11CreateDeviceAndSwapChain(
                None::<&windows::Win32::Graphics::Dxgi::IDXGIAdapter>,
                dt,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&swap_desc),
                Some(&mut swapchain),
                Some(&mut device),
                Some(&mut feature_level),
                Some(&mut context),
            );
            if result.is_ok() && device.is_some() && context.is_some() && swapchain.is_some() {
                return Ok((device.unwrap(), context.unwrap(), swapchain.unwrap(), driver, feature_level));
            }
            println!("  [host] {driver} device creation failed: {:?}", result.err());
        }
        Err(windows::core::Error::from_hresult(
            windows::Win32::Foundation::E_FAIL,
        ))
    }

    /// Replace the glass texture bytes with a fresh raw-RGBA desktop sample.
    /// The SRV and shader binding are untouched; only texture contents change.
    /// An honest error is returned when the seam is unavailable.
    pub fn refresh_glass(
        &mut self,
        sample: &crate::capture::GlassSample,
    ) -> std::result::Result<(), String> {
        if self.shader_status != "COMPILED" {
            return Err("glass shader not compiled".to_string());
        }
        let texture = self
            .glass_texture
            .as_ref()
            .ok_or_else(|| "glass texture unavailable".to_string())?;
        let pixels = resample_rgba(&sample.pixels, sample.width, sample.height, 64, 64);
        unsafe {
            self.context.UpdateSubresource(
                texture,
                0,
                None,
                pixels.as_ptr() as *const std::ffi::c_void,
                64 * 4,
                0,
            );
        }
        Ok(())
    }

    /// Request a one-shot advisory copy of the composed back buffer. The copy
    /// happens inside `render_frame` BEFORE Present, while the swap-chain
    /// contents are still defined. This is never a Golden Matrix or pixel gate.
    pub fn request_back_buffer_capture(&mut self) {
        self.pending_back_buffer_capture = true;
        self.last_back_buffer_capture = None;
    }

    /// Take the result of the last requested readback. `None` means no frame
    /// was rendered after the request. Calling this consumes the result so a
    /// stale image can never be attributed to a later command.
    pub fn take_back_buffer_capture(
        &mut self,
    ) -> Option<std::result::Result<BackBufferCapture, String>> {
        self.last_back_buffer_capture.take()
    }

    /// Copy the composed back buffer into a CPU-readable staging texture, map
    /// it and convert BGRA scanlines into packed RGBA. Any mapping failure,
    /// protected/device-lost state, short row pitch or all-zero frame returns
    /// an honest error: a blank image is never passed off as a capture.
    fn read_back_buffer(&self) -> std::result::Result<BackBufferCapture, String> {
        unsafe {
            let back: ID3D11Texture2D = self
                .swapchain
                .GetBuffer(0)
                .map_err(|e| format!("D3D11 back-buffer access failed: {e}"))?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            back.GetDesc(&mut desc);
            if desc.Width == 0 || desc.Height == 0 {
                return Err("D3D11 back buffer has empty dimensions".to_string());
            }
            // A swap-chain back buffer is single-sampled. CopyResource needs a
            // staging texture with identical format and extents.
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: desc.Width,
                Height: desc.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: desc.Format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging: Option<ID3D11Texture2D> = None;
            self.device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))
                .map_err(|e| format!("D3D11 staging texture creation failed: {e}"))?;
            let staging =
                staging.ok_or_else(|| "D3D11 staging texture unavailable".to_string())?;
            let staging_resource: &ID3D11Resource = &staging;
            let back_resource: &ID3D11Resource = &back;
            self.context.CopyResource(staging_resource, back_resource);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(staging_resource, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| {
                    format!("D3D11 staging map failed (protected/content or device lost): {e}")
                })?;
            if mapped.pData.is_null() {
                self.context.Unmap(staging_resource, 0);
                return Err("D3D11 staging map returned a null pointer".to_string());
            }
            let width = desc.Width as usize;
            let height = desc.Height as usize;
            let row_bytes = width * 4;
            let pitch = mapped.RowPitch as usize;
            if pitch < row_bytes {
                self.context.Unmap(staging_resource, 0);
                return Err(format!(
                    "D3D11 staging row pitch {pitch} < {row_bytes} (content unavailable)"
                ));
            }
            let mut rgba = vec![0u8; row_bytes * height];
            for y in 0..height {
                let src = (mapped.pData as *const u8).add(y * pitch);
                for x in 0..width {
                    let b = *src.add(x * 4);
                    let g = *src.add(x * 4 + 1);
                    let r = *src.add(x * 4 + 2);
                    let a = *src.add(x * 4 + 3);
                    let start = y * row_bytes + x * 4;
                    rgba[start] = r;
                    rgba[start + 1] = g;
                    rgba[start + 2] = b;
                    rgba[start + 3] = a;
                }
            }
            self.context.Unmap(staging_resource, 0);
            if rgba.iter().all(|byte| *byte == 0) {
                return Err(
                    "D3D11 back-buffer readback produced an all-zero frame (content unavailable)"
                        .to_string(),
                );
            }
            Ok(BackBufferCapture {
                rgba,
                width: desc.Width,
                height: desc.Height,
                source: "d3d11-back-buffer-readback",
            })
        }
    }

    /// Render one immutable frame snapshot. The host never owns canonical
    /// state; Expanded Mode intents are returned for `AppState::apply`.
    pub fn render_frame(
        &mut self,
        snapshot: &FrameSnapshot,
        events: &[InputEvent],
    ) -> Result<(FrameReport, Vec<Intent>)> {
        let state_line = snapshot.state_line();
        unsafe {
            // 1. Bind shared back-buffer RTV and clear once, before glass.
            let rtv = self.rtv.as_ref().unwrap().clone();
            self.context.OMSetRenderTargets(
                Some(&[Some(rtv.clone())]),
                None::<&ID3D11DepthStencilView>,
            );
            self.context.ClearRenderTargetView(&rtv, &[0.03, 0.04, 0.07, 1.0]);

            // 2. HLSL glass pass on the shared device.
            let glass_draw = if self.shader_status == "COMPILED" {
                self.context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                    TopLeftX: 0.0,
                    TopLeftY: 0.0,
                    Width: self.width as f32,
                    Height: self.height as f32,
                    MinDepth: 0.0,
                    MaxDepth: 1.0,
                }]));
                self.context.VSSetShader(self.glass_vs.as_ref(), None);
                self.context.PSSetShader(self.glass_ps.as_ref(), None);
                self.context.PSSetShaderResources(
                    0,
                    Some(&[Some(self.glass_srv.as_ref().unwrap().clone())]),
                );
                self.context.PSSetSamplers(
                    0,
                    Some(&[Some(self.glass_sampler.as_ref().unwrap().clone())]),
                );
                self.context.VSSetConstantBuffers(
                    0,
                    Some(&[Some(self.glass_cb.as_ref().unwrap().clone())]),
                );
                self.context.PSSetConstantBuffers(
                    0,
                    Some(&[Some(self.glass_cb.as_ref().unwrap().clone())]),
                );
                self.context.PSSetConstantBuffers(
                    1,
                    Some(&[Some(self.legacy_cb.as_ref().unwrap().clone())]),
                );
                self.context.Draw(3, 0);
                "DRAWN"
            } else {
                "SKIPPED (no DXBC bytecode)"
            };

            // 3. Direct2D / DirectWrite: exact clock + date strings from the
            //    immutable snapshot. No Clear after glass.
            self.d2d_context.SetTarget(self.d2d_bitmap.as_ref().unwrap());
            self.d2d_context.BeginDraw();
            let clock_rect = D2D_RECT_F {
                left: 6.0,
                top: 2.0,
                right: (self.width - 6) as f32,
                bottom: 23.0,
            };
            let date_rect = D2D_RECT_F {
                left: 6.0,
                top: 23.0,
                right: (self.width - 6) as f32,
                bottom: (self.height - 2) as f32,
            };
            let clock_text: Vec<u16> = snapshot.clock_text.encode_utf16().collect();
            let date_text: Vec<u16> = snapshot.date_text.encode_utf16().collect();
            self.d2d_context.DrawText(
                &clock_text,
                &self.clock_format,
                &clock_rect,
                &self.text_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            self.d2d_context.DrawText(
                &date_text,
                &self.date_format,
                &date_rect,
                &self.text_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            self.d2d_context.EndDraw(None, None)?;
            self.d2d_context.SetTarget(None);
            let d2d_draw = "DRAWN";

            // 4. egui: initialized on the shared device, but fed input and
            //    drawn ONLY in Expanded Mode (ADR-0005). Pill neither feeds
            //    input nor renders egui. The UI reports intents back; it never
            //    writes canonical state.
            let (egui_draw, intents) = if snapshot.mode.egui_input() {
                let ui = expanded_ui::draw(&self.egui_ctx, snapshot, events);
                let (renderer_output, _platform_output, _viewports) =
                    egui_directx11::split_output(ui.full_output);
                self.egui_renderer.render(
                    &self.context,
                    &rtv,
                    &self.egui_ctx,
                    renderer_output,
                )?;
                ("MOUNTED", ui.intents)
            } else {
                ("SKIPPED (egui only in Expanded Mode)", Vec::new())
            };

            // 4b. Optional advisory back-buffer readback. It MUST happen
            // before Present: with DXGI_SWAP_EFFECT_DISCARD the back-buffer
            // contents are undefined once Present returns. This never feeds
            // state, matrix rows or pixel assertions.
            if self.pending_back_buffer_capture {
                self.pending_back_buffer_capture = false;
                self.last_back_buffer_capture = Some(self.read_back_buffer());
            }

            // 5. Present on the same swap chain.
            let present_hr = self
                .swapchain
                .Present(0, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0))
                .0;

            Ok((FrameReport {
                frame: snapshot.frame,
                state_line,
                clock_text: snapshot.clock_text.clone(),
                date_text: snapshot.date_text.clone(),
                glass_draw,
                d2d_draw,
                egui_draw,
                present_hr,
            }, intents))
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "driver={} feature_level={:#x} shader={} egui=egui-directx11 v0.13.0+egui-0.35.0 size={}x{}",
            self.driver, self.feature_level, self.shader_status, self.width, self.height
        )
    }
}
