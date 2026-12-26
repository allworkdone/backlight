//! Pictures of one display through desktop duplication. Windows only sends one when
//! something changed, and the graphics card shrinks it before it is read.
use super::Signals;
use crate::platform::Display;
use backlight_engine::engine::Engine;
use backlight_engine::sample::Frame;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};

fn find(device: &str) -> Result<(IDXGIAdapter1, IDXGIOutput1)> {
    // Made anew each time: an old factory does not see new displays.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    for a in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(a) }) else { break };
        for o in 0.. {
            let Ok(output) = (unsafe { adapter.EnumOutputs(o) }) else { break };
            let name = unsafe { output.GetDesc()? }.DeviceName;
            if String::from_utf16_lossy(&name).trim_end_matches('\0') == device {
                return Ok((adapter, output.cast()?));
            }
        }
    }
    Err(E_FAIL.into())
}

/// The textures used to shrink pictures of one size.
struct Shrinker {
    size: (u32, u32, DXGI_FORMAT),
    whole: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    small: ID3D11Texture2D,
    level: u32,
    width: usize,
    height: usize,
}
impl Shrinker {
    fn new(gpu: &ID3D11Device, d: &D3D11_TEXTURE2D_DESC, wanted: u32) -> Result<Self> {
        // The smallest halving that still has enough detail.
        let level = (0..12).take_while(|l| d.Width >> l >= wanted && d.Height >> l >= 2).last().unwrap_or(0);
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: d.Width,
            Height: d.Height,
            MipLevels: level + 1,
            ArraySize: 1,
            Format: d.Format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        let texture = |desc: &D3D11_TEXTURE2D_DESC| -> Result<ID3D11Texture2D> {
            let mut t = None;
            unsafe { gpu.CreateTexture2D(desc, None, Some(&mut t))? };
            t.ok_or(E_FAIL.into())
        };
        let whole = texture(&desc)?;
        let mut view = None;
        unsafe { gpu.CreateShaderResourceView(&whole, None, Some(&mut view))? };
        desc.Width = (d.Width >> level).max(1);
        desc.Height = (d.Height >> level).max(1);
        desc.MipLevels = 1;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        Ok(Self {
            size: (d.Width, d.Height, d.Format),
            whole,
            view: view.ok_or(E_FAIL)?,
            small: texture(&desc)?,
            level,
            width: desc.Width as usize,
            height: desc.Height as usize,
        })
    }
}

/// Returns when told to stop, or when the recording has to start over.
pub fn record(display: &Display, fps: u32, width: u32, engine: &Engine, signals: &Signals) -> Result<()> {
    let (adapter, output) = find(&display.device)?;
    let (mut gpu, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut gpu),
            None,
            Some(&mut context),
        )?
    };
    let (gpu, context) = (gpu.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
    let source = unsafe { output.DuplicateOutput(&gpu)? };
    let rotation = unsafe { source.GetDesc() }.Rotation;
    let pause = Duration::from_secs(1) / fps;
    let mut shrinker: Option<Shrinker> = None;
    let mut turned = vec![];
    let mut first = true;

    while !signals.stopped() {
        let start = Instant::now();
        let (mut info, mut resource) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        match unsafe { source.AcquireNextFrame(100, &mut info, &mut resource) } {
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                signals.works();
                continue;
            }
            other => other?,
        }
        // Without a present time only the pointer moved.
        if info.LastPresentTime != 0 || first {
            first = false;
            let picture: ID3D11Texture2D = resource.ok_or(E_FAIL)?.cast()?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            unsafe { picture.GetDesc(&mut d) };
            if shrinker.as_ref().is_none_or(|s| s.size != (d.Width, d.Height, d.Format)) {
                shrinker = Some(Shrinker::new(&gpu, &d, width)?);
            }
            let Some(s) = &shrinker else { return Err(E_FAIL.into()) };
            unsafe {
                context.CopySubresourceRegion(&s.whole, 0, 0, 0, 0, &picture, 0, None);
                context.GenerateMips(&s.view);
                context.CopySubresourceRegion(&s.small, 0, 0, 0, 0, &s.whole, s.level, None);
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                context.Map(&s.small, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                let stride = m.RowPitch as usize;
                let data = std::slice::from_raw_parts(m.pData.cast::<u8>(), stride * (s.height - 1) + s.width * 4);
                let f = Frame { data, width: s.width, height: s.height, stride };
                engine.push_frame(&turn(&f, rotation, &mut turned));
                context.Unmap(&s.small, 0);
            }
            signals.works();
        }
        unsafe { source.ReleaseFrame()? };
        // Ends early when told to stop.
        std::thread::park_timeout(pause.saturating_sub(start.elapsed()));
    }
    Ok(())
}

/// Pictures of a turned display arrive the way its panel is built.
fn turn<'a>(f: &Frame<'a>, rotation: DXGI_MODE_ROTATION, out: &'a mut Vec<u8>) -> Frame<'a> {
    let (w, h) = (f.width, f.height);
    let (nw, nh) = match rotation {
        DXGI_MODE_ROTATION_ROTATE90 | DXGI_MODE_ROTATION_ROTATE270 => (h, w),
        DXGI_MODE_ROTATION_ROTATE180 => (w, h),
        _ => return *f,
    };
    out.clear();
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match rotation {
                DXGI_MODE_ROTATION_ROTATE90 => (y, h - 1 - x),
                DXGI_MODE_ROTATION_ROTATE180 => (w - 1 - x, h - 1 - y),
                _ => (w - 1 - y, x),
            };
            let i = sy * f.stride + sx * 4;
            out.extend_from_slice(&f.data[i..i + 4]);
        }
    }
    Frame { data: out, width: nw, height: nh, stride: nw * 4 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Recorder, Recording, displays};
    use backlight_engine::config::Config;
    use backlight_engine::engine::Mode;
    use std::sync::Arc;
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    #[test]
    fn turning() {
        // Two pixels side by side: 1, 2.
        let data = [1, 1, 1, 1, 2, 2, 2, 2];
        let f = Frame { data: &data, width: 2, height: 1, stride: 8 };
        let look = |r| {
            let mut out = vec![];
            let t = turn(&f, r, &mut out);
            (t.width, t.height, t.data.iter().step_by(4).copied().collect::<Vec<_>>())
        };
        assert_eq!(look(DXGI_MODE_ROTATION_IDENTITY), (2, 1, vec![1, 2]));
        assert_eq!(look(DXGI_MODE_ROTATION_ROTATE90), (1, 2, vec![1, 2]));
        assert_eq!(look(DXGI_MODE_ROTATION_ROTATE180), (2, 1, vec![2, 1]));
        assert_eq!(look(DXGI_MODE_ROTATION_ROTATE270), (1, 2, vec![2, 1]));
    }

    /// Covers the screen with a colour on the left and another on the right.
    unsafe fn paint(window: windows::Win32::Foundation::HWND, left: u32, right: u32) {
        unsafe {
            let dc = GetDC(Some(window));
            let mut all = RECT::default();
            let _ = GetClientRect(window, &mut all);
            for (color, r) in [
                (left, RECT { right: all.right / 2, ..all }),
                (right, RECT { left: all.right / 2, ..all }),
            ] {
                let brush = CreateSolidBrush(COLORREF(color));
                FillRect(dc, &r, brush);
                let _ = DeleteObject(brush.into());
            }
            ReleaseDC(Some(window), dc);
        }
    }

    /// Needs a real desktop, so it only runs when asked for.
    #[test]
    #[ignore]
    fn the_real_screen_reaches_the_lights() {
        let display = displays().into_iter().next().expect("a display");
        println!("{display:?}");
        let engine = Arc::new(Engine::new());
        engine.set_config(Config::default());
        engine.set_mode(Mode::Screen);
        unsafe {
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let style = WS_POPUP | WS_VISIBLE;
            let window =
                CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), None, style, 0, 0, w, h, None, None, None, None).unwrap();
            let recorder = Recorder::start(Recording::Picture { display, fps: 25, width: 320 }, Arc::clone(&engine));
            // Colours are 0x00BBGGRR.
            for (left, right, l, r) in
                [(0x0000FF, 0xFF0000, [255, 0, 0], [0, 0, 255]), (0x00FF00, 0x0000FF, [0, 255, 0], [255, 0, 0])]
            {
                let end = Instant::now() + Duration::from_secs(3);
                while Instant::now() < end {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                    paint(window, left, right);
                    std::thread::sleep(Duration::from_millis(30));
                }
                let leds = engine.leds();
                println!("failed: {}, left {:?}, right {:?}", recorder.failed(), leds[10], leds[67]);
                assert!(!recorder.failed());
                assert_eq!((leds[10], leds[67]), (l, r));
            }
            let _ = DestroyWindow(window);
        }
    }
}
