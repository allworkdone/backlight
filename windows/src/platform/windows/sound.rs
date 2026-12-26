//! What the PC plays, as one channel at the rate the engine expects.
use super::Signals;
use backlight_engine::engine::Engine;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

const RATE: u32 = 48_000;
const FLOAT: u16 = 3;

struct Com;
impl Com {
    fn new() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn id(d: &IMMDevice) -> Result<String> {
    unsafe {
        let p = d.GetId()?;
        let text = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        Ok(text)
    }
}

/// Returns when told to stop, or when another output is chosen.
pub fn record(engine: &Engine, signals: &Signals) -> Result<()> {
    let _com = Com::new()?;
    let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let current = || unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) };
    let device = current()?;
    let name = id(&device)?;
    let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None)? };
    let format = WAVEFORMATEX {
        wFormatTag: FLOAT,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags =
        AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)? };
    let capture: IAudioCaptureClient = unsafe { client.GetService()? };
    unsafe { client.Start()? };

    let silence = [0f32; RATE as usize / 100];
    let (mut heard, mut looked) = (Instant::now(), Instant::now());
    while !signals.stopped() {
        std::thread::sleep(Duration::from_millis(10));
        while unsafe { capture.GetNextPacketSize()? } > 0 {
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)? };
            if frames > 0 && !data.is_null() && flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                engine.push_audio(unsafe { std::slice::from_raw_parts(data.cast(), frames as usize) });
                heard = Instant::now();
            }
            unsafe { capture.ReleaseBuffer(frames)? };
        }
        // Windows sends nothing at all while nothing plays.
        if heard.elapsed() > Duration::from_millis(60) {
            engine.push_audio(&silence);
        }
        signals.works();
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            if id(&current()?)? != name {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Needs a sound device, so it only runs when asked for.
#[test]
#[ignore]
fn listens() {
    let (engine, signals) = (Engine::new(), Signals::default());
    std::thread::scope(|s| {
        let t = s.spawn(|| record(&engine, &signals));
        std::thread::sleep(Duration::from_secs(2));
        signals.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        t.join().unwrap().unwrap();
    });
}
