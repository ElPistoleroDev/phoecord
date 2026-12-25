//! The picture under the client's own, on Windows: a Direct3D device and a DirectComposition tree
//! of the loader's, on a thread of the loader's (the module's documentation says why this and no
//! hook).
//!
//! Every window of the client gets two visuals in its lower tree (the client's own one or one
//! made here, [`super::tree`]): a plain one of the theme's colour that is larger than any window,
//! so that a window pulled larger never shows the desktop in the frame before the next one, and
//! the scene over it.
//!
//! The thread lives only while there is a job. A second after the job is gone (the time the
//! client needs to draw its panels opaque again) it takes everything down and ends.

use super::movie::Movie;
use super::pace::{self, Around};
use super::settings::Effect;
use super::tree::{self, Lower};
use super::{Colours, Scene, Status, lock, report, say, state};
use std::sync::PoisonError;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{HRESULT, Interface};
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_HWNDPREV, GWL_EXSTYLE, GetClassNameW, GetClientRect, GetForegroundWindow,
    GetWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

const SHADERS: &str = include_str!("effects.hlsl");
/// The class of every window GPUI makes.
const CLASS: &str = "Zed::Window";
/// The most windows covered.
const MAX_WINDOWS: usize = 8;
/// How often the windows and what the computer does are looked at.
const LOOK: Duration = Duration::from_millis(250);
/// How long the last frame stays after the job is gone.
const LINGER: Duration = Duration::from_millis(1000);
/// A second lost device within this turns the background off.
const LOSS: Duration = Duration::from_secs(60);
/// The longest wait between two looks at the job while something moves.
const NAP: Duration = Duration::from_millis(100);
/// How large the plain visual is, in pixels: larger than any window.
const PLAIN: f32 = 32768.0;

/// Why a scene stopped.
#[derive(Debug)]
enum Stop {
    Failed(String),
    /// The graphics device is gone (a driver update, a reset); `hung`: over what was sent to it.
    Lost {
        hung: bool,
    },
}

impl From<String> for Stop {
    fn from(why: String) -> Stop {
        Stop::Failed(why)
    }
}

/// `what` failed with `e`: a lost device is told apart.
fn stop(what: &'static str) -> impl Fn(windows::core::Error) -> Stop {
    move |e| match e.code() {
        DXGI_ERROR_DEVICE_HUNG => Stop::Lost { hung: true },
        DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | DXGI_ERROR_DRIVER_INTERNAL_ERROR => {
            Stop::Lost { hung: false }
        }
        code => Stop::Failed(format!("{what}: {:#010x}", code.0)),
    }
}

/// The function `name` of the system's `library`. Nothing here is in the loader's import table:
/// a system without one of these libraries has no animated background, and starts.
fn function(library: &str, name: &std::ffi::CStr) -> Result<usize, String> {
    let wide: Vec<u16> = library.encode_utf16().chain([0]).collect();
    // SAFETY: both strings end in a zero; the library comes from System32 only and stays loaded.
    let found = unsafe {
        let module = LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if module.is_null() {
            return Err(format!("no {library}"));
        }
        GetProcAddress(module, name.as_ptr().cast())
    };
    found
        .map(|f| f as usize)
        .ok_or_else(|| format!("no {} in {library}", name.to_string_lossy()))
}

type Raw = *mut std::ffi::c_void;
type CreateDevice = unsafe extern "system" fn(
    Raw,
    D3D_DRIVER_TYPE,
    HMODULE,
    D3D11_CREATE_DEVICE_FLAG,
    *const D3D_FEATURE_LEVEL,
    u32,
    u32,
    *mut Option<ID3D11Device>,
    *mut D3D_FEATURE_LEVEL,
    *mut Option<ID3D11DeviceContext>,
) -> HRESULT;
type CreateComposition =
    unsafe extern "system" fn(Raw, *const windows::core::GUID, *mut Raw) -> HRESULT;
type Compile = unsafe extern "system" fn(
    *const u8,
    usize,
    *const u8,
    *const std::ffi::c_void,
    Raw,
    *const u8,
    *const u8,
    u32,
    u32,
    *mut Option<ID3DBlob>,
    *mut Option<ID3DBlob>,
) -> HRESULT;

/// The bytecode of `entry` of [`SHADERS`] for `target`.
fn compile(entry: &std::ffi::CStr, target: &std::ffi::CStr) -> Result<ID3DBlob, String> {
    /// `D3DCOMPILE_OPTIMIZATION_LEVEL3`.
    const OPTIMIZED: u32 = 1 << 15;
    let at = function("d3dcompiler_47.dll", c"D3DCompile")?;
    let (mut code, mut errors) = (None, None);
    // SAFETY: `at` is D3DCompile, whose signature this is; the source is given with its length,
    // the names end in a zero, and both out pointers outlive the call.
    let done = unsafe {
        std::mem::transmute::<usize, Compile>(at)(
            SHADERS.as_ptr(),
            SHADERS.len(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            entry.as_ptr().cast(),
            target.as_ptr().cast(),
            OPTIMIZED,
            0,
            &mut code,
            &mut errors,
        )
    };
    match code {
        Some(code) if done.is_ok() => Ok(code),
        _ => {
            let why = errors.map_or_else(String::new, |e| {
                String::from_utf8_lossy(bytes(&e)).trim().to_string()
            });
            Err(format!(
                "shader {}: {:#010x} {why}",
                entry.to_string_lossy(),
                done.0
            ))
        }
    }
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob's own bytes, which live as long as it does.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

/// `Now` of `effects.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Now {
    size: [f32; 2],
    time: f32,
    unit: f32,
    base: [f32; 4],
    deep: [f32; 4],
    accent: [f32; 4],
    picture: [f32; 2],
    cover: f32,
    light: f32,
}

fn rgb(rgba: u32) -> [f32; 4] {
    let [r, g, b, _] = rgba.to_be_bytes();
    let f = |v: u8| f32::from(v) / 255.0;
    [f(r), f(g), f(b), 1.0]
}

/// The device and what every scene is drawn with.
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
}

impl Gpu {
    fn new(driver: D3D_DRIVER_TYPE) -> Result<Gpu, Stop> {
        let create = function("d3d11.dll", c"D3D11CreateDevice")?;
        let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
        let (mut device, mut context) = (None, None);
        // SAFETY: `create` is D3D11CreateDevice, whose signature this is; every pointer is valid
        // for the call.
        let done = unsafe {
            std::mem::transmute::<usize, CreateDevice>(create)(
                std::ptr::null_mut(),
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                levels.as_ptr(),
                levels.len() as u32,
                D3D11_SDK_VERSION,
                &mut device,
                std::ptr::null_mut(),
                &mut context,
            )
        };
        done.ok().map_err(stop("D3D11CreateDevice"))?;
        let (Some(device), Some(context)) = (device, context) else {
            return Err(Stop::Failed("D3D11CreateDevice gave no device".into()));
        };
        if let Ok(dxgi) = device.cast::<IDXGIDevice1>() {
            // SAFETY: plain calls on a live device. Behind whatever else wants the graphics card,
            // and never more than one frame ahead; either may be refused.
            unsafe {
                let _ = dxgi.SetGPUThreadPriority(-4);
                let _ = dxgi.SetMaximumFrameLatency(1);
            }
        }
        let code = compile(c"vs", c"vs_4_0")?;
        let buffer = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Now>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let sampler = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let (mut vertex, mut constants, mut state) = (None, None, None);
        // SAFETY: the descriptions and the bytecode live through the calls.
        unsafe {
            device
                .CreateVertexShader(bytes(&code), None, Some(&mut vertex))
                .map_err(stop("CreateVertexShader"))?;
            device
                .CreateBuffer(&buffer, None, Some(&mut constants))
                .map_err(stop("CreateBuffer"))?;
            device
                .CreateSamplerState(&sampler, Some(&mut state))
                .map_err(stop("CreateSamplerState"))?;
        }
        let made = "a shader object";
        Ok(Gpu {
            device,
            context,
            vertex: vertex.ok_or_else(|| made.to_string())?,
            constants: constants.ok_or_else(|| made.to_string())?,
            sampler: state.ok_or_else(|| made.to_string())?,
        })
    }

    /// Draws `painter` over the whole of `target`.
    fn draw(&self, target: &ID3D11RenderTargetView, painter: &Painter, now: &Now) {
        let c = &self.context;
        let viewport = D3D11_VIEWPORT {
            Width: now.size[0],
            Height: now.size[1],
            MaxDepth: 1.0,
            ..Default::default()
        };
        let picture = painter.movie.as_ref().map(|m| m.view.clone());
        // SAFETY: every object is of this device and alive, and `now` is as large as the buffer.
        unsafe {
            c.UpdateSubresource(
                &self.constants,
                0,
                None,
                std::ptr::from_ref(now).cast(),
                0,
                0,
            );
            c.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            c.RSSetViewports(Some(&[viewport]));
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vertex, None);
            c.PSSetShader(&painter.shader, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&[picture]));
            c.Draw(3, 0);
        }
    }
}

/// A scene ready to draw.
struct Painter {
    scene: Scene,
    shader: ID3D11PixelShader,
    movie: Option<Playing>,
    /// Pixels drawn for each of the window's, along one side: soft effects need fewer.
    detail: f32,
}

/// An animated picture and the texture its current frame is in.
struct Playing {
    movie: Movie,
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    /// How long until the next frame.
    left: Duration,
}

impl Painter {
    /// `movie` is the opened picture of a [`Scene::Movie`].
    fn new(gpu: &Gpu, scene: &Scene, movie: Option<Movie>) -> Result<Painter, Stop> {
        let (entry, detail) = match scene {
            Scene::Effect(Effect::Gradient) => (c"gradient", 0.25),
            Scene::Effect(Effect::Waves) => (c"waves", 1.0),
            Scene::Effect(Effect::Stars) => (c"stars", 1.0),
            Scene::Effect(Effect::Aurora) => (c"aurora", 0.5),
            Scene::Movie { .. } => (c"movie", 1.0),
        };
        let code = compile(entry, c"ps_4_0")?;
        let mut shader = None;
        // SAFETY: the bytecode lives through the call.
        unsafe {
            gpu.device
                .CreatePixelShader(bytes(&code), None, Some(&mut shader))
                .map_err(stop("CreatePixelShader"))?;
        }
        Ok(Painter {
            scene: scene.clone(),
            shader: shader.ok_or_else(|| "a pixel shader".to_string())?,
            movie: movie.map(|m| Playing::new(gpu, m)).transpose()?,
            detail,
        })
    }

    /// Moves on by `passed`; whether there is something new to draw.
    fn advance(&mut self, gpu: &Gpu, passed: Duration) -> Result<bool, Stop> {
        match &mut self.movie {
            None => Ok(!passed.is_zero()),
            Some(playing) => playing.advance(gpu, passed),
        }
    }
}

impl Playing {
    fn new(gpu: &Gpu, movie: Movie) -> Result<Playing, Stop> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: movie.width,
            Height: movie.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let (mut texture, mut view) = (None, None);
        // SAFETY: the description lives through the calls, the texture is the one just made.
        unsafe {
            gpu.device
                .CreateTexture2D(&desc, None, Some(&mut texture))
                .map_err(stop("CreateTexture2D"))?;
            let texture = texture.as_ref().ok_or_else(|| "a texture".to_string())?;
            gpu.device
                .CreateShaderResourceView(texture, None, Some(&mut view))
                .map_err(stop("CreateShaderResourceView"))?;
        }
        let mut playing = Playing {
            movie,
            texture: texture.ok_or_else(|| "a texture".to_string())?,
            view: view.ok_or_else(|| "a texture view".to_string())?,
            left: Duration::ZERO,
        };
        playing.show_next(gpu, 1)?;
        Ok(playing)
    }

    /// Reads `count` frames on and shows the last of them.
    fn show_next(&mut self, gpu: &Gpu, count: usize) -> Result<(), Stop> {
        for n in 1..=count.max(1) {
            let frame = self.movie.next_frame().map_err(Stop::Failed)?;
            self.left += frame.delay;
            if n == count {
                // SAFETY: the frame holds `height` rows of `width * 4` bytes, the texture's size
                // (`Movie::next_frame` checks it).
                unsafe {
                    gpu.context.UpdateSubresource(
                        &self.texture,
                        0,
                        None,
                        frame.pixels.as_ptr().cast(),
                        frame.width * 4,
                        0,
                    );
                }
            }
        }
        Ok(())
    }

    fn advance(&mut self, gpu: &Gpu, passed: Duration) -> Result<bool, Stop> {
        /// Frames read for one shown, at most: a picture that cannot be read as fast as it plays
        /// plays slower.
        const SKIP: u32 = 4;
        if passed < self.left {
            self.left -= passed;
            return Ok(false);
        }
        let mut late = passed - self.left;
        self.left = Duration::ZERO;
        let mut read = 0;
        loop {
            // Only the last one is worth sending to the graphics card, and which it is shows
            // after its delay was read; sending each is cheap next to reading it.
            self.show_next(gpu, 1)?;
            read += 1;
            if late < self.left {
                self.left -= late;
                return Ok(true);
            }
            if read == SKIP {
                return Ok(true);
            }
            late -= self.left;
            self.left = Duration::ZERO;
        }
    }
}

/// What makes the visuals of a window's lower tree: the device the tree is of.
enum Maker {
    /// Ours, in a tree of ours.
    Own(IDCompositionDevice),
    /// The client's, in its tree.
    Client(Lower),
}

impl Maker {
    fn visual(&self) -> Result<IDCompositionVisual, Stop> {
        // SAFETY: plain calls on live objects.
        unsafe {
            match self {
                Maker::Own(device) => device.CreateVisual(),
                Maker::Client(lower) => lower.device().CreateVisual().and_then(|v| v.cast()),
            }
        }
        .map_err(stop("CreateVisual"))
    }

    fn commit(&self) -> Result<(), Stop> {
        // SAFETY: plain calls on live objects.
        unsafe {
            match self {
                Maker::Own(device) => device.Commit(),
                Maker::Client(lower) => lower.device().Commit(),
            }
        }
        .map_err(stop("Commit"))
    }
}

/// A flip chain shown through a visual.
struct Surface {
    swap: IDXGISwapChain1,
    visual: IDCompositionVisual,
    size: (u32, u32),
}

impl Surface {
    fn new(gpu: &Gpu, maker: &Maker, size: (u32, u32)) -> Result<Surface, Stop> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        // SAFETY: plain calls on live objects.
        unsafe {
            let dxgi: IDXGIDevice = gpu.device.cast().map_err(stop("IDXGIDevice"))?;
            let factory: IDXGIFactory2 = dxgi
                .GetAdapter()
                .and_then(|a| a.GetParent())
                .map_err(stop("IDXGIFactory2"))?;
            let swap = factory
                .CreateSwapChainForComposition(&gpu.device, &desc, None)
                .map_err(stop("CreateSwapChainForComposition"))?;
            let visual = maker.visual()?;
            visual.SetContent(&swap).map_err(stop("SetContent"))?;
            visual
                .SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)
                .map_err(stop("SetBitmapInterpolationMode"))?;
            Ok(Surface { swap, visual, size })
        }
    }

    /// Stretches it over `width * height` pixels from the window's corner.
    fn stretch(&self, width: f32, height: f32) -> Result<(), Stop> {
        let matrix = windows_numerics::Matrix3x2 {
            M11: width / self.size.0 as f32,
            M22: height / self.size.1 as f32,
            ..Default::default()
        };
        // SAFETY: the matrix lives through the call.
        unsafe { self.visual.SetTransform2(&matrix) }.map_err(stop("SetTransform2"))
    }

    fn resize(&mut self, gpu: &Gpu, size: (u32, u32)) -> Result<(), Stop> {
        // SAFETY: no view of the old buffers is held anywhere but in the context, which lets go
        // of them here.
        unsafe {
            gpu.context.ClearState();
            gpu.context.Flush();
            self.swap
                .ResizeBuffers(
                    0,
                    size.0,
                    size.1,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
                .map_err(stop("ResizeBuffers"))?;
        }
        self.size = size;
        Ok(())
    }

    fn target(&self, gpu: &Gpu) -> Result<ID3D11RenderTargetView, Stop> {
        let mut view = None;
        // SAFETY: the buffer is the chain's own.
        unsafe {
            let buffer: ID3D11Texture2D = self.swap.GetBuffer(0).map_err(stop("GetBuffer"))?;
            gpu.device
                .CreateRenderTargetView(&buffer, None, Some(&mut view))
                .map_err(stop("CreateRenderTargetView"))?;
        }
        view.ok_or_else(|| Stop::Failed("no render target view".into()))
    }

    fn present(&self) -> Result<(), Stop> {
        // SAFETY: a plain call on a live chain. A success code (occluded, for one) is no error.
        unsafe { self.swap.Present(0, DXGI_PRESENT(0)) }
            .ok()
            .map_err(stop("Present"))
    }
}

/// A window of the client with the scene under it.
struct Covered {
    hwnd: isize,
    maker: Maker,
    /// Holds the two below.
    root: IDCompositionVisual,
    plain: Surface,
    scene: Surface,
    /// Its size in pixels when it was last drawn.
    client: (u32, u32),
    /// It has to be drawn even while nothing moves.
    stale: bool,
}

impl Covered {
    /// `comp` is the device for a window whose lower tree the client leaves free.
    fn new(gpu: &Gpu, comp: &IDCompositionDevice, hwnd: isize) -> Result<Covered, Stop> {
        let maker = match tree::of(hwnd) {
            Some(lower) => Maker::Client(lower),
            None => Maker::Own(comp.clone()),
        };
        let root = maker.visual()?;
        let plain = Surface::new(gpu, &maker, (8, 8))?;
        plain.stretch(PLAIN, PLAIN)?;
        let scene = Surface::new(gpu, &maker, (8, 8))?;
        // SAFETY: plain calls on live objects.
        unsafe {
            root.AddVisual(&plain.visual, false, None)
                .map_err(stop("AddVisual"))?;
            root.AddVisual(&scene.visual, true, &plain.visual)
                .map_err(stop("AddVisual"))?;
        }
        match &maker {
            Maker::Client(lower) => lower.put(&root).map_err(stop("AddVisual"))?,
            Maker::Own(comp) => {
                tree::take(comp, hwnd, &root).map_err(|e| match e.code() {
                    tree::ALREADY_COMPOSED => Stop::Failed(
                        "the window's lower tree is taken, and was not seen being made".into(),
                    ),
                    _ => stop("CreateTargetForHwnd")(e),
                })?;
            }
        }
        Ok(Covered {
            hwnd,
            maker,
            root,
            plain,
            scene,
            client: (0, 0),
            stale: true,
        })
    }

    /// Whether the window is there and the tree still the one this is in: the client makes its
    /// trees anew after a lost device, and may want the one that was free.
    fn holds(&self) -> bool {
        // SAFETY: takes any handle value.
        if unsafe { IsWindow(self.hwnd as _) } == 0 {
            return false;
        }
        match (&self.maker, tree::of(self.hwnd)) {
            (Maker::Client(mine), Some(now)) => mine.id == now.id,
            (Maker::Own(_), None) => tree::is_own(self.hwnd),
            _ => false,
        }
    }

    /// Draws the scene as it is `time` seconds in.
    fn draw(&mut self, gpu: &Gpu, painter: &Painter, look: Colours, time: f32) -> Result<(), Stop> {
        let Some(client) = client_size(self.hwnd) else {
            return Ok(());
        };
        let side = |n: u32| ((n as f32 * painter.detail).ceil() as u32).clamp(8, 8192);
        let size = (side(client.0), side(client.1));
        let moved = client != self.client || size != self.scene.size;
        if size != self.scene.size {
            self.scene.resize(gpu, size)?;
        }
        if self.stale {
            let target = self.plain.target(gpu)?;
            // SAFETY: a plain call on this device's own objects.
            unsafe {
                gpu.context.ClearRenderTargetView(&target, &rgb(look.base));
            }
            self.plain.present()?;
        }
        let zoom = f32::from(dpi(self.hwnd)) / 96.0;
        let movie = painter.movie.as_ref().map(|m| &m.movie);
        let cover = matches!(painter.scene, Scene::Movie { cover: true, .. });
        gpu.draw(
            &self.scene.target(gpu)?,
            painter,
            &Now {
                size: [size.0 as f32, size.1 as f32],
                time,
                unit: zoom * painter.detail,
                base: rgb(look.base),
                deep: rgb(look.deep),
                accent: rgb(look.accent),
                picture: movie.map_or([1.0; 2], |m| [m.width as f32, m.height as f32]),
                cover: f32::from(u8::from(cover)),
                light: f32::from(u8::from(crate::theme::tint::lightness(look.base) > 0.5)),
            },
        );
        self.scene.present()?;
        if moved || self.stale {
            self.scene.stretch(client.0 as f32, client.1 as f32)?;
            self.maker.commit()?;
        }
        self.client = client;
        self.stale = false;
        Ok(())
    }
}

impl Drop for Covered {
    fn drop(&mut self) {
        // The window or the tree may be gone, which only fails these.
        match &self.maker {
            Maker::Own(_) => {
                tree::give_up(self.hwnd);
            }
            Maker::Client(lower) => {
                lower.remove(&self.root);
                let _ = self.maker.commit();
            }
        }
    }
}

fn dpi(hwnd: isize) -> u16 {
    // SAFETY: takes any handle value; 0 for a window that is gone.
    let dpi = unsafe { GetDpiForWindow(hwnd as _) };
    u16::try_from(dpi).ok().filter(|&d| d > 0).unwrap_or(96)
}

fn client_size(hwnd: isize) -> Option<(u32, u32)> {
    let mut r = RECT::default();
    // SAFETY: takes any handle value; the rectangle is writable.
    let ok = unsafe { GetClientRect(hwnd as _, &mut r) } != 0;
    let (w, h) = ((r.right - r.left).max(0), (r.bottom - r.top).max(0));
    (ok && w > 0 && h > 0).then_some((w as u32, h as u32))
}

fn of_client(hwnd: isize) -> bool {
    let mut pid = 0;
    // SAFETY: takes any handle value; `pid` is writable.
    unsafe {
        GetWindowThreadProcessId(hwnd as _, &mut pid);
        pid == GetCurrentProcessId()
    }
}

fn ex_style(hwnd: isize) -> u32 {
    // SAFETY: takes any handle value.
    unsafe { GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE) as u32 }
}

/// The client's own windows, hidden ones too (they are covered before they are shown). Menus,
/// tooltips and the overlay over a game are tool windows and stay as they are.
fn windows_of_client() -> Vec<isize> {
    unsafe extern "system" fn each(hwnd: Raw, found: LPARAM) -> i32 {
        // SAFETY: `found` is the vector below, which outlives the enumeration.
        let found = unsafe { &mut *(found as *mut Vec<isize>) };
        let hwnd = hwnd as isize;
        if of_client(hwnd) && ex_style(hwnd) & WS_EX_TOOLWINDOW == 0 {
            let mut name = [0u16; 32];
            // SAFETY: `name` holds the 32 units it is said to.
            let len = unsafe { GetClassNameW(hwnd as _, name.as_mut_ptr(), 32) };
            let name = &name[..usize::try_from(len).unwrap_or(0).min(32)];
            if name.iter().copied().eq(CLASS.encode_utf16()) && found.len() < MAX_WINDOWS {
                found.push(hwnd);
            }
        }
        1
    }
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: the callback only runs during the call and gets the vector it expects.
    unsafe { EnumWindows(Some(each), &raw mut found as LPARAM) };
    found
}

fn around() -> Around {
    // SAFETY: plain queries; every out pointer is writable and of the size the call expects.
    unsafe {
        let front = GetForegroundWindow() as isize;
        let focused = front != 0 && of_client(front);
        let mut doing = 0;
        let known = SHQueryUserNotificationState(&mut doing) >= 0;
        let mut animated = 1i32;
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animated).cast(), 0);
        Around {
            focused,
            // Discord itself, full screen, is "busy" too.
            full_screen: known
                && (doing == QUNS_RUNNING_D3D_FULL_SCREEN
                    || !focused && [QUNS_BUSY, QUNS_PRESENTATION_MODE].contains(&doing)),
            reduce_motion: animated == 0,
        }
    }
}

/// Where a window is on the screen, without Windows' invisible borders; `None` for one that is
/// not shown.
fn on_screen(hwnd: isize) -> Option<RECT> {
    let mut r = RECT::default();
    let mut cloaked = 0u32;
    // SAFETY: plain queries that take any handle value; the out pointers are as large as said.
    unsafe {
        if IsWindowVisible(hwnd as _) == 0 || IsIconic(hwnd as _) != 0 {
            return None;
        }
        DwmGetWindowAttribute(
            hwnd as _,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            4,
        );
        let size = size_of::<RECT>() as u32;
        let bounds = DWMWA_EXTENDED_FRAME_BOUNDS as u32;
        let ok = DwmGetWindowAttribute(hwnd as _, bounds, (&raw mut r).cast(), size) >= 0;
        (cloaked == 0 && ok).then_some(r)
    }
}

fn inside(inner: &RECT, outer: &RECT) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

/// Whether anyone can see `hwnd`: shown, not minimized, on this desktop and not wholly behind one
/// other window.
fn visible(hwnd: isize) -> bool {
    let Some(own) = on_screen(hwnd) else {
        return false;
    };
    let mut above = hwnd;
    // More windows than this above it: taken as seen.
    for _ in 0..200 {
        // SAFETY: takes any handle value; null at the top.
        above = unsafe { GetWindow(above as _, GW_HWNDPREV) } as isize;
        if above == 0 {
            return true;
        }
        if ex_style(above) & (WS_EX_LAYERED | WS_EX_TRANSPARENT) == 0
            && on_screen(above).is_some_and(|r| inside(&own, &r))
        {
            return false;
        }
    }
    true
}

/// Everything the thread holds while it draws.
struct Stage {
    /// Before the device it was made with.
    covered: Vec<Covered>,
    comp: IDCompositionDevice,
    painter: Painter,
    gpu: Gpu,
    /// Seconds it has been moving.
    time: f64,
}

impl Stage {
    fn new(scene: &Scene, movie: Option<Movie>, driver: D3D_DRIVER_TYPE) -> Result<Stage, Stop> {
        let gpu = Gpu::new(driver)?;
        let painter = Painter::new(&gpu, scene, movie)?;
        let dxgi: IDXGIDevice = gpu.device.cast().map_err(stop("IDXGIDevice"))?;
        let create = function("dcomp.dll", c"DCompositionCreateDevice")?;
        let mut made: Raw = std::ptr::null_mut();
        // SAFETY: `create` is DCompositionCreateDevice, whose signature this is; what it gives is
        // of the interface asked for, one reference of it ours.
        let comp = unsafe {
            std::mem::transmute::<usize, CreateComposition>(create)(
                dxgi.as_raw(),
                &IDCompositionDevice::IID,
                &mut made,
            )
            .ok()
            .map_err(stop("DCompositionCreateDevice"))?;
            if made.is_null() {
                return Err(Stop::Failed("DCompositionCreateDevice gave nothing".into()));
            }
            IDCompositionDevice::from_raw(made)
        };
        Ok(Stage {
            covered: Vec::new(),
            comp,
            painter,
            gpu,
            time: 0.0,
        })
    }

    /// Covers the windows of `now` that are not yet, and lets go of those that are gone.
    fn cover(&mut self, now: &[isize]) -> Result<(), Stop> {
        self.covered.retain(Covered::holds);
        for &hwnd in now {
            if self.covered.iter().any(|c| c.hwnd == hwnd) {
                continue;
            }
            let tree = tree::of(hwnd).map(|lower| lower.id);
            match Covered::new(&self.gpu, &self.comp, hwnd) {
                Ok(covered) => {
                    let place = match &covered.maker {
                        Maker::Own(_) => "in a tree of its own",
                        Maker::Client(_) => "in the client's tree",
                    };
                    say(&format!("under window {hwnd:#x}, {place}"));
                    self.covered.push(covered);
                }
                // Closed in between, or the client has just made a tree: the next look has it.
                Err(Stop::Failed(_))
                    // SAFETY: takes any handle value.
                    if unsafe { IsWindow(hwnd as _) } == 0
                        || tree::of(hwnd).map(|lower| lower.id) != tree => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Draws every window that needs it: all that are seen when something `moved`, and the stale
    /// and resized ones always.
    fn draw(
        &mut self,
        moved: bool,
        look: Colours,
        seen: &dyn Fn(isize) -> bool,
    ) -> Result<(), Stop> {
        let mut gone = false;
        for c in &mut self.covered {
            let resized = client_size(c.hwnd).is_some_and(|size| size != c.client);
            if c.stale || resized || moved && seen(c.hwnd) {
                match c.draw(&self.gpu, &self.painter, look, self.time as f32) {
                    // Its window or its tree went away under it: the next look covers it anew.
                    Err(Stop::Failed(_)) if !c.holds() => gone = true,
                    done => done?,
                }
            }
        }
        if gone {
            self.covered.retain(Covered::holds);
        }
        Ok(())
    }
}

/// Starts the thread; `false` when it does not start.
pub fn spawn() -> bool {
    std::thread::Builder::new()
        .name("phoecord-backdrop".into())
        .spawn(|| {
            // It says itself that it ends, but for a panic.
            if std::panic::catch_unwind(run).is_err() {
                let scene = {
                    let mut shared = lock();
                    shared.running = false;
                    shared.job.as_ref().map(|job| job.scene.clone())
                };
                say("off (the thread panicked)");
                if let Some(scene) = scene {
                    report(&scene, Status::Failed);
                }
            }
        })
        .is_ok()
}

/// Waits while `still` holds, `longest` at most.
fn wait(longest: Duration, still: impl Fn(&super::Shared) -> bool) {
    let guard = lock();
    let _ = state()
        .wake
        .wait_timeout_while(guard, longest, |s| still(s))
        .unwrap_or_else(PoisonError::into_inner);
}

/// How a scene ended.
enum End {
    /// There is another job, or none.
    Changed,
    /// The picture does not move.
    Still,
}

fn run() {
    let mut stage: Option<Stage> = None;
    let mut lost: Option<Instant> = None;
    loop {
        let job = {
            let mut shared = lock();
            if shared.job.is_none() && stage.is_none() {
                shared.running = false;
                return;
            }
            shared.job.clone()
        };
        let Some(job) = job else {
            // The client draws its panels opaque again first.
            wait(LINGER, |s| s.job.is_none());
            if lock().job.is_none() {
                stage = None;
                say("off");
            }
            continue;
        };
        let status = match play(&job.scene, &mut stage) {
            Ok(End::Changed) => continue,
            Ok(End::Still) => Status::Still,
            Err(Stop::Lost { hung }) => {
                let again = lost
                    .replace(Instant::now())
                    .is_some_and(|at| at.elapsed() < LOSS);
                stage = None;
                if hung || again {
                    say("off: the graphics device was lost while it drew");
                    Status::Failed
                } else {
                    say("the graphics device was lost; trying once more");
                    report(&job.scene, Status::Starting);
                    std::thread::sleep(2 * LINGER);
                    continue;
                }
            }
            Err(Stop::Failed(why)) => {
                say(&format!("off: {why}"));
                Status::Failed
            }
        };
        report(&job.scene, status);
        // As above: the client first, then the layer.
        std::thread::sleep(LINGER);
        stage = None;
        // Nothing more to do for this scene: the next job starts a thread of its own.
        let mut shared = lock();
        if shared.job.as_ref().is_none_or(|j| j.scene == job.scene) {
            shared.running = false;
            return;
        }
    }
}

/// Shows `scene` until the job is another one. `stage` is what an earlier scene left, and what
/// this one leaves.
fn play(scene: &Scene, stage: &mut Option<Stage>) -> Result<End, Stop> {
    #[cfg(target_arch = "x86_64")]
    if !super::clear::ready() {
        return Err(Stop::Failed(
            "Discord's frame hides what is under it on this build".into(),
        ));
    }
    let movie = match scene {
        Scene::Effect(_) => None,
        Scene::Movie { file, .. } => match Movie::load(file) {
            Ok(Some(movie)) => Some(movie),
            Ok(None) => return Ok(End::Still),
            Err(why) => return Err(Stop::Failed(format!("{}: {why}", file.display()))),
        },
    };
    let stage = match stage {
        Some(stage) => {
            if stage.painter.scene != *scene {
                stage.painter = Painter::new(&stage.gpu, scene, movie)?;
            }
            stage.covered.iter_mut().for_each(|c| c.stale = true);
            stage
        }
        None => stage.insert(Stage::new(scene, movie, D3D_DRIVER_TYPE_HARDWARE)?),
    };
    let mut looked: Option<Instant> = None;
    let mut now = Around::default();
    let mut colours = None;
    let mut last = Instant::now();
    let mut told = false;
    let mut moving = None;
    loop {
        let (job, turn, look) = {
            let shared = lock();
            (
                shared.job.clone(),
                shared.turn,
                shared.colours.unwrap_or_default(),
            )
        };
        let Some(job) = job.filter(|job| job.scene == *scene) else {
            return Ok(End::Changed);
        };
        if looked.is_none_or(|at| at.elapsed() >= LOOK) {
            looked = Some(Instant::now());
            now = around();
            stage.cover(&windows_of_client())?;
        }
        if colours.replace(look).is_some_and(|before| before != look) {
            stage.covered.iter_mut().for_each(|c| c.stale = true);
        }
        let moves = pace::moves(now, job.pause_unfocused);
        if moving.replace(moves) != Some(moves) {
            say(if moves { "moving" } else { "standing still" });
            last = Instant::now();
        }
        // After a sleep of the computer it goes on where it was.
        let passed = last.elapsed().min(4 * NAP);
        last = Instant::now();
        let mut fresh = false;
        if moves {
            stage.time += passed.as_secs_f64();
            fresh = stage.painter.advance(&stage.gpu, passed)?;
        }
        // The window in use is seen; only the others are looked for.
        stage.draw(fresh, look, &|hwnd| now.focused || visible(hwnd))?;
        if !told && !stage.covered.is_empty() {
            told = true;
            say(&format!("{scene:?} shown, {} fps at most", job.fps));
            report(scene, Status::Showing);
        }
        if moves {
            // `sleep` is exact to under a millisecond, a wait on the condition is not.
            std::thread::sleep(
                pace::frame_time(job.fps)
                    .saturating_sub(last.elapsed())
                    .min(NAP),
            );
        } else {
            wait(LOOK, |s| s.turn == turn);
        }
    }
}

#[cfg(test)]
#[path = "layer_tests.rs"]
mod tests;
