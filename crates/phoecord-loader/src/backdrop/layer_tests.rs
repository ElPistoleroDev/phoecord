//! The shaders on Windows' software device, and by hand (`--ignored`) the layer under a real
//! window made as GPUI makes its own.

use super::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;

const LOOK_DARK: Colours = Colours {
    base: 0x1a1a1eff,
    deep: 0x121214ff,
    accent: 0x5865f2ff,
};

/// A texture to draw into.
struct Canvas {
    texture: ID3D11Texture2D,
    view: ID3D11RenderTargetView,
    size: (u32, u32),
}

impl Canvas {
    fn new(gpu: &Gpu, size: (u32, u32)) -> Canvas {
        let desc = canvas(size);
        let (mut texture, mut view) = (None, None);
        // SAFETY: plain calls on live objects.
        unsafe {
            gpu.device
                .CreateTexture2D(&desc, None, Some(&mut texture))
                .unwrap();
            gpu.device
                .CreateRenderTargetView(texture.as_ref().unwrap(), None, Some(&mut view))
                .unwrap();
        }
        Canvas {
            texture: texture.unwrap(),
            view: view.unwrap(),
            size,
        }
    }

    /// Its pixels, RGBA.
    fn read(&self, gpu: &Gpu) -> Vec<[u8; 4]> {
        let desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..canvas(self.size)
        };
        let mut copy = None;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the copy is mapped while its rows are read, `RowPitch` bytes apart.
        unsafe {
            gpu.device
                .CreateTexture2D(&desc, None, Some(&mut copy))
                .unwrap();
            let copy = copy.unwrap();
            gpu.context.CopyResource(&copy, &self.texture);
            gpu.context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .unwrap();
            let mut out = Vec::new();
            for y in 0..self.size.1 {
                let row = mapped
                    .pData
                    .cast::<u8>()
                    .add((y * mapped.RowPitch) as usize);
                let row = std::slice::from_raw_parts(row, self.size.0 as usize * 4);
                out.extend(
                    row.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|p| [p[2], p[1], p[0], p[3]]),
                );
            }
            gpu.context.Unmap(&copy, 0);
            out
        }
    }
}

fn canvas(size: (u32, u32)) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    }
}

fn now(size: (u32, u32), look: Colours, time: f32) -> Now {
    Now {
        size: [size.0 as f32, size.1 as f32],
        time,
        unit: 1.0,
        base: rgb(look.base),
        deep: rgb(look.deep),
        accent: rgb(look.accent),
        picture: [1.0; 2],
        ..Now::default()
    }
}

fn effect(gpu: &Gpu, effect: Effect, size: (u32, u32), look: Colours, time: f32) -> Vec<[u8; 4]> {
    let painter = Painter::new(gpu, &Scene::Effect(effect), None).unwrap();
    let canvas = Canvas::new(gpu, size);
    gpu.draw(&canvas.view, &painter, &now(size, look, time));
    canvas.read(gpu)
}

#[test]
fn every_effect_moves_is_opaque_and_follows_the_themes_colours() {
    let gpu = Gpu::new(D3D_DRIVER_TYPE_WARP).unwrap();
    let size = (160, 90);
    let green = Colours {
        accent: 0x20f040ff,
        ..LOOK_DARK
    };
    let sum = |p: &[[u8; 4]], i: usize| p.iter().map(|p| u32::from(p[i])).sum::<u32>();
    for e in Effect::ALL {
        let first = effect(&gpu, e, size, LOOK_DARK, 1.0);
        assert!(first.iter().all(|p| p[3] == 255), "{e:?} is opaque");
        assert!(first.iter().any(|p| p[..3] != first[0][..3]), "{e:?}");
        let later = effect(&gpu, e, size, LOOK_DARK, 9.0);
        let moved = |a: &[u8; 4], b: &[u8; 4]| a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 1);
        let changed = first
            .iter()
            .zip(&later)
            .filter(|(a, b)| moved(a, b))
            .count();
        assert!(changed > first.len() / 200, "{e:?}: {changed} pixels moved");
        let of_green = effect(&gpu, e, size, green, 1.0);
        assert!(sum(&of_green, 1) > sum(&of_green, 2), "{e:?} is green");
        assert!(sum(&first, 2) > sum(&first, 1), "{e:?} is blue");
    }
}

fn movie(gpu: &Gpu, colours: &[[u8; 3]], cover: bool) -> Painter {
    let file = tempfile::NamedTempFile::with_suffix(".gif").unwrap();
    std::fs::write(
        file.path(),
        super::super::movie::tests::gif(colours, 40, 20),
    )
    .unwrap();
    let scene = Scene::Movie {
        file: file.path().to_owned(),
        cover,
    };
    let movie = Movie::load(file.path()).unwrap();
    Painter::new(gpu, &scene, movie).unwrap()
}

#[test]
fn a_picture_plays_by_its_own_delays_and_fits_as_asked() {
    let gpu = Gpu::new(D3D_DRIVER_TYPE_WARP).unwrap();
    let size = (80, 80);
    let draw = |painter: &Painter, cover: f32| {
        let canvas = Canvas::new(&gpu, size);
        let now = Now {
            picture: [40.0, 20.0],
            cover,
            ..now(size, LOOK_DARK, 0.0)
        };
        gpu.draw(&canvas.view, painter, &now);
        let p = canvas.read(&gpu);
        // The top row's middle, and the middle.
        (p[40], p[80 * 40 + 40])
    };
    let colours = [[250, 0, 0], [0, 250, 0], [0, 0, 250]];
    let mut painter = movie(&gpu, &colours, true);
    let ms = Duration::from_millis;
    let (top, middle) = draw(&painter, 1.0);
    assert!(top[0] > 200 && middle[0] > 200, "it covers the window");
    let (top, middle) = draw(&painter, 0.0);
    assert_eq!(top, [0x1a, 0x1a, 0x1e, 255], "bars of the theme's colour");
    assert!(middle[0] > 200);
    // 50 ms a frame.
    assert!(!painter.advance(&gpu, ms(30)).unwrap());
    assert!(painter.advance(&gpu, ms(30)).unwrap());
    assert!(draw(&painter, 1.0).1[1] > 200, "the second frame");
    // Late by a frame and a half: one is left out.
    assert!(painter.advance(&gpu, ms(100)).unwrap());
    assert!(draw(&painter, 1.0).1[0] > 200, "the first again");
}

#[test]
fn a_lost_device_is_told_from_other_errors() {
    let of = |code| stop("Present")(windows::core::Error::from_hresult(code));
    assert!(matches!(
        of(DXGI_ERROR_DEVICE_HUNG),
        Stop::Lost { hung: true }
    ));
    assert!(matches!(
        of(DXGI_ERROR_DEVICE_REMOVED),
        Stop::Lost { hung: false }
    ));
    assert!(matches!(of(DXGI_ERROR_INVALID_CALL), Stop::Failed(why) if why.contains("0x887a0001")));
}

/// Writes each effect as a picture into `PHOECORD_BACKDROP_OUT`, and times it on this computer's
/// graphics card.
#[test]
#[ignore = "writes pictures and wants a graphics card"]
fn show_and_time_the_effects() {
    let out = std::path::PathBuf::from(std::env::var("PHOECORD_BACKDROP_OUT").unwrap());
    let gpu = Gpu::new(D3D_DRIVER_TYPE_HARDWARE).unwrap();
    let light = Colours {
        base: 0xfbfbfbff,
        deep: 0xf2f2f3ff,
        accent: 0x5865f2ff,
    };
    for e in Effect::ALL {
        for (name, look) in [("dark", LOOK_DARK), ("light", light)] {
            let size = (1280, 720);
            let painter = Painter::new(&gpu, &Scene::Effect(e), None).unwrap();
            let canvas = Canvas::new(&gpu, size);
            let mut at = now(size, look, 20.0);
            at.light = f32::from(u8::from(name == "light"));
            gpu.draw(&canvas.view, &painter, &at);
            let pixels: Vec<u8> = canvas.read(&gpu).concat();
            image::RgbaImage::from_raw(size.0, size.1, pixels)
                .unwrap()
                .save(out.join(format!("{}-{name}.png", e.name())))
                .unwrap();
        }
        // 2560x1440 at the effect's own detail, a thousand frames, read back so they are done.
        let painter = Painter::new(&gpu, &Scene::Effect(e), None).unwrap();
        let side = |n: f32| (n * painter.detail) as u32;
        let size = (side(2560.0), side(1440.0));
        let canvas = Canvas::new(&gpu, size);
        let small = Canvas::new(&gpu, (8, 8));
        let round = |frames: u32| {
            let start = Instant::now();
            for n in 0..frames {
                let mut at = now(size, LOOK_DARK, n as f32 / 30.0);
                at.unit = painter.detail;
                gpu.draw(&canvas.view, &painter, &at);
            }
            gpu.draw(&small.view, &painter, &now((8, 8), LOOK_DARK, 0.0));
            small.read(&gpu);
            start.elapsed()
        };
        round(50);
        let took = round(1000);
        println!("{}: {took:?} for 1000 frames of 1440p", e.name());
    }
}

/// The layer under a window made the way GPUI makes one: no redirection bitmap, its picture in
/// the topmost composition tree with premultiplied alpha. The window's right half is half
/// see-through, its left half opaque.
#[test]
#[ignore = "wants a graphics card and a desktop; the window is outside the screen"]
fn the_layer_shows_under_a_window_like_the_clients() {
    under_a_window(false);
}

/// The same with the lower tree taken as Discord 2.0.102170 takes it: a plain backdrop, and a
/// web page over a part of it. The two share the process's state: run them by name, one by one.
#[test]
#[ignore = "wants a graphics card and a desktop; the window is outside the screen"]
fn the_layer_shows_in_the_clients_own_lower_tree() {
    under_a_window(true);
}

/// A picture of one colour as a visual's content.
fn plain_visual(gpu: &Gpu, visual: &IDCompositionVisual, size: (u32, u32), colour: [f32; 4]) {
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
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };
    // SAFETY: plain calls on live objects.
    unsafe {
        let dxgi: IDXGIDevice = gpu.device.cast().unwrap();
        let factory: IDXGIFactory2 = dxgi.GetAdapter().unwrap().GetParent().unwrap();
        let swap = factory
            .CreateSwapChainForComposition(&gpu.device, &desc, None)
            .unwrap();
        let buffer: ID3D11Texture2D = swap.GetBuffer(0).unwrap();
        let mut view = None;
        gpu.device
            .CreateRenderTargetView(&buffer, None, Some(&mut view))
            .unwrap();
        gpu.context.ClearRenderTargetView(&view.unwrap(), &colour);
        swap.Present(0, DXGI_PRESENT(0)).unwrap();
        visual.SetContent(&swap).unwrap();
    }
}

fn under_a_window(tree_taken: bool) {
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PrintWindow(hwnd: Raw, dc: Raw, flags: u32) -> i32;
    }
    const WIDE: i32 = 640;
    const HIGH: i32 = 360;

    let class: Vec<u16> = CLASS.encode_utf16().chain([0]).collect();
    // SAFETY: a window of the test's own, with Windows' default procedure, used on this thread.
    let hwnd = unsafe {
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(DefWindowProcW);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            -6000,
            -6000,
            WIDE,
            HIGH,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        hwnd
    };
    let pump = |time: Duration| {
        let start = Instant::now();
        while start.elapsed() < time {
            // SAFETY: this thread's own queue.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    // Making a device and the shaders takes a while the first time.
    let showing = || {
        let start = Instant::now();
        while super::super::status() != Status::Showing {
            assert!(start.elapsed() < Duration::from_secs(10), "it never shows");
            pump(Duration::from_millis(50));
        }
    };

    let ended = || {
        let start = Instant::now();
        while lock().running {
            assert!(start.elapsed() < Duration::from_secs(10), "it never ends");
            pump(Duration::from_millis(50));
        }
        pump(Duration::from_millis(100));
    };

    // The client's own picture.
    let gpu = Gpu::new(D3D_DRIVER_TYPE_HARDWARE).unwrap();
    // SAFETY: plain calls on live objects.
    let _client = unsafe {
        let create = function("dcomp.dll", c"DCompositionCreateDevice").unwrap();
        let dxgi: IDXGIDevice = gpu.device.cast().unwrap();
        let mut made: Raw = std::ptr::null_mut();
        std::mem::transmute::<usize, CreateComposition>(create)(
            dxgi.as_raw(),
            &IDCompositionDevice::IID,
            &mut made,
        )
        .unwrap();
        let comp = IDCompositionDevice::from_raw(made);
        let factory: IDXGIFactory2 = dxgi.GetAdapter().unwrap().GetParent().unwrap();
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: WIDE as u32,
            Height: HIGH as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        let swap = factory
            .CreateSwapChainForComposition(&gpu.device, &desc, None)
            .unwrap();
        let buffer: ID3D11Texture2D = swap.GetBuffer(0).unwrap();
        let mut view = None;
        gpu.device
            .CreateRenderTargetView(&buffer, None, Some(&mut view))
            .unwrap();
        let context: ID3D11DeviceContext1 = gpu.context.cast().unwrap();
        let view = view.unwrap();
        // Red: solid on the left, half on the right.
        context.ClearRenderTargetView(&view, &[1.0, 0.0, 0.0, 1.0]);
        let right = windows::Win32::Foundation::RECT {
            left: WIDE / 2,
            top: 0,
            right: WIDE,
            bottom: HIGH,
        };
        context.ClearView(&view, &[0.5, 0.0, 0.0, 0.5], Some(&[right]));
        swap.Present(0, DXGI_PRESENT(0)).unwrap();
        let target = comp.CreateTargetForHwnd(HWND(hwnd), true).unwrap();
        let visual = comp.CreateVisual().unwrap();
        visual.SetContent(&swap).unwrap();
        target.SetRoot(&visual).unwrap();
        comp.Commit().unwrap();
        (target, visual, swap, comp)
    };
    // Its lower tree: a green backdrop, a blue page in the lower right corner.
    let make_lower = || {
        use super::super::tree::tests::{client_device, client_tree};
        let device = client_device();
        let (target, root, pages, backdrop) = client_tree(&device, hwnd as isize).unwrap();
        plain_visual(
            &gpu,
            &backdrop,
            (WIDE as u32, HIGH as u32),
            [0.0, 1.0, 0.0, 1.0],
        );
        plain_visual(&gpu, &pages, (100, 100), [0.0, 0.0, 1.0, 1.0]);
        // SAFETY: plain calls on live objects.
        unsafe {
            pages.SetOffsetX2(500.0).unwrap();
            pages.SetOffsetY2(200.0).unwrap();
            device.Commit().unwrap();
        }
        (target, root, pages, backdrop, device)
    };
    let mut lower = tree_taken.then(make_lower);

    // The window as Windows composes it, RGB.
    let shot = |hwnd: Raw| -> Vec<[u8; 3]> {
        // SAFETY: a bitmap of the window's size, read back into as many bytes.
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, WIDE, HIGH);
            let old = SelectObject(dc, bitmap);
            const RENDER_FULL_CONTENT: u32 = 2;
            assert_ne!(PrintWindow(hwnd, dc, RENDER_FULL_CONTENT), 0);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = WIDE;
            info.bmiHeader.biHeight = -HIGH;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut pixels = vec![0u8; (WIDE * HIGH * 4) as usize];
            SelectObject(dc, old);
            GetDIBits(
                dc,
                bitmap,
                0,
                HIGH as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(std::ptr::null_mut(), screen);
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| [p[2], p[1], p[0]])
                .collect()
        }
    };
    let at = |shot: &[[u8; 3]], x: i32, y: i32| shot[(y * WIDE + x) as usize];

    pump(Duration::from_millis(300));
    let before = shot(hwnd);
    println!("before: {:?}", at(&before, 480, 180));
    let page = |shot: &[[u8; 3]]| at(shot, 550, 250);
    if tree_taken {
        assert_eq!(at(&before, 480, 180), [128, 127, 0], "the backdrop");
        assert_eq!(page(&before), [128, 0, 127], "the page");
    }

    super::super::note_colours(LOOK_DARK);
    let theme = crate::theme::Background {
        image: None,
        effect: Some(Effect::Gradient),
        fit: Default::default(),
    };
    lock().settings.pause_unfocused = false;
    let look = super::super::follow(Some(&theme));
    assert_eq!(look, super::super::Look::default(), "nothing shown yet");
    showing();
    pump(Duration::from_millis(300));
    assert!(super::super::follow(Some(&theme)).covers);
    let first = shot(hwnd);
    pump(Duration::from_millis(2500));
    let second = shot(hwnd);
    println!(
        "left {:?}, right {:?} then {:?}",
        at(&first, 160, 180),
        at(&first, 480, 180),
        at(&second, 480, 180)
    );
    assert_eq!(at(&first, 160, 180), [255, 0, 0], "opaque parts cover it");
    assert!(at(&first, 480, 180)[2] > 10, "the effect shows through");
    if tree_taken {
        assert!(at(&first, 480, 180)[1] < 100, "the backdrop is under it");
        assert_eq!(page(&second), [128, 0, 127], "the page is over it");
        // The client's device was lost: it makes its tree anew.
        drop(lower.take());
        lower = Some(make_lower());
        pump(Duration::from_millis(900));
        let again = shot(hwnd);
        assert_eq!(super::super::status(), Status::Showing);
        assert!(at(&again, 480, 180)[1] < 100, "it is in the new tree");
        assert_eq!(page(&again), [128, 0, 127]);
    } else {
        // The client wants the tree the layer took: it gets it, and the layer goes into it.
        lower = Some(make_lower());
        pump(Duration::from_millis(900));
        let again = shot(hwnd);
        assert_eq!(super::super::status(), Status::Showing);
        assert!(at(&again, 480, 180)[1] < 100, "it is in the client's tree");
        assert_eq!(page(&again), [128, 0, 127]);
    }
    let changed = first.iter().zip(&second).filter(|(a, b)| a != b).count();
    assert!(changed > 1000, "it moves: {changed}");

    // Resized, minimized and back.
    // SAFETY: the test's own window.
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            -5900,
            -5900,
            500,
            300,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
    pump(Duration::from_millis(400));
    assert_eq!(super::super::status(), Status::Showing);

    // The switch off: idle at once, taken down after a second, the thread gone.
    assert_eq!(super::super::follow(None), super::super::Look::default());
    assert!(lock().running);
    ended();
    let after = shot(hwnd);
    println!("after: {:?}", at(&after, 400, 150));
    assert_eq!(
        at(&after, 400, 150),
        [128, 127, 0],
        "only the backdrop again"
    );
    // The window closed under a running layer.
    super::super::follow(Some(&theme));
    showing();
    // SAFETY: the test's own window.
    unsafe { DestroyWindow(hwnd) };
    pump(Duration::from_millis(700));
    assert_eq!(super::super::status(), Status::Showing);
    super::super::follow(None);
    ended();
    drop(lower);
}
