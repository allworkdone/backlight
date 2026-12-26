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
fn the_real_sound_reaches_the_lights() {
    use crate::platform::{Recorder, Recording};
    use backlight_engine::engine::Mode;
    // Four seconds of a clear tone.
    let tone = (0..RATE * 4).flat_map(|i| (((i as f32 * 440.0 * 6.283 / RATE as f32).sin() * 20_000.0) as i16).to_le_bytes());
    let data: Vec<u8> = tone.collect();
    let size = data.len() as u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend([16u32, 0x0001_0001, RATE, RATE * 2, 0x0010_0002].iter().flat_map(|n| n.to_le_bytes()));
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.extend(data);
    let file = std::env::temp_dir().join("backlight-tone.wav");
    std::fs::write(&file, wav).unwrap();

    let engine = std::sync::Arc::new(Engine::new());
    engine.set_mode(Mode::Music);
    let recorder = Recorder::start(Recording::Sound, engine.clone());
    let lit = || engine.leds().iter().filter(|l| **l != [0; 3]).count();
    std::thread::sleep(Duration::from_secs(1));
    let quiet = lit();
    let play = format!("(New-Object Media.SoundPlayer '{}').PlaySync()", file.display());
    let mut player = std::process::Command::new("powershell").args(["-Command", &play]).spawn().unwrap();
    let mut most = 0;
    while player.try_wait().unwrap().is_none() {
        most = most.max(lit());
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("failed: {}, lights lit: {quiet} in silence, {most} with sound", recorder.failed());
    assert!(!recorder.failed() && quiet == 0 && most > 0);
}
