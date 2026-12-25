//! C interface used by the app. See `app/Sources/CBacklight/include/backlight.h`.
#![allow(clippy::missing_safety_doc)]
use crate::config::{Config, ConfigError, Layout, Rgb};
use crate::engine::{Engine, Mode};
use crate::layout::{Marks, from_marks, resolve};
use crate::sample::Frame;
use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

const BAD_JSON: i32 = -1;
const OUT_OF_RANGE: i32 = -2;
const FAILED: i32 = -3;

fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}
fn code(e: ConfigError) -> i32 {
    match e {
        ConfigError::Json(_) => BAD_JSON,
        ConfigError::Range(_) => OUT_OF_RANGE,
    }
}
unsafe fn text<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() { None } else { unsafe { CStr::from_ptr(p) }.to_str().ok() }
}
unsafe fn layout_from(p: *const c_char) -> Result<Layout, i32> {
    let json = unsafe { text(p) }.ok_or(BAD_JSON)?;
    let l: Layout = serde_json::from_str(json).map_err(|_| BAD_JSON)?;
    l.validate().map_err(code)?;
    Ok(l)
}

#[unsafe(no_mangle)]
pub extern "C" fn bl_create() -> *mut Engine {
    guard(std::ptr::null_mut(), || Box::into_raw(Box::new(Engine::new())))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_destroy(e: *mut Engine) {
    if !e.is_null() {
        guard((), || drop(unsafe { Box::from_raw(e) }));
    }
}

/// Turns the strip off and ends the engine's work. The handle stays valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_stop(e: *const Engine) {
    guard((), || {
        if let Some(e) = unsafe { e.as_ref() } {
            e.stop();
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_check_config(json: *const c_char) -> i32 {
    guard(FAILED, || match unsafe { text(json) }.map(Config::parse) {
        Some(Ok(_)) => 0,
        Some(Err(e)) => code(e),
        None => BAD_JSON,
    })
}

/// Writes five marks. Fails if an edge has no lights.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_marks_from_layout(json: *const c_char, marks: *mut u16) -> i32 {
    guard(FAILED, || {
        let l = match unsafe { layout_from(json) } {
            Ok(l) => l,
            Err(c) => return c,
        };
        let (Some(m), false) = (Marks::of(&l), marks.is_null()) else { return FAILED };
        unsafe { slice::from_raw_parts_mut(marks, 5) }.copy_from_slice(&[m.tl, m.tr, m.br, m.bl, m.last]);
        0
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_set_config(e: *const Engine, json: *const c_char) -> i32 {
    guard(FAILED, || {
        let (Some(e), Some(json)) = (unsafe { e.as_ref() }, unsafe { text(json) }) else { return BAD_JSON };
        match Config::parse(json) {
            Ok(c) => {
                e.set_config(c);
                0
            }
            Err(x) => code(x),
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_set_port(e: *const Engine, path: *const c_char) {
    guard((), || {
        if let Some(e) = unsafe { e.as_ref() } {
            e.set_port(unsafe { text(path) }.map(str::to_owned));
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_set_mode(e: *const Engine, mode: i32, r: u8, g: u8, b: u8) {
    guard((), || {
        if let Some(e) = unsafe { e.as_ref() } {
            e.set_mode(match mode {
                1 => Mode::Screen,
                2 => Mode::Color([r, g, b]),
                3 => Mode::Effect,
                4 => Mode::Music,
                _ => Mode::Off,
            });
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_push_frame(e: *const Engine, bgra: *const u8, w: u32, h: u32, stride: u32) {
    guard((), || {
        let Some(e) = (unsafe { e.as_ref() }) else { return };
        let (w, h, s) = (w as usize, h as usize, stride as usize);
        if bgra.is_null() || w == 0 || h == 0 || s < w * 4 {
            return;
        }
        let data = unsafe { slice::from_raw_parts(bgra, s * (h - 1) + w * 4) };
        e.push_frame(&Frame { data, width: w, height: h, stride: s });
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_push_audio(e: *const Engine, samples: *const f32, count: u32) {
    guard((), || {
        if let (Some(e), false) = (unsafe { e.as_ref() }, samples.is_null()) {
            e.push_audio(unsafe { slice::from_raw_parts(samples, count as usize) });
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_set_test(e: *const Engine, rgb: *const u8, leds: u32) {
    guard((), || {
        let Some(e) = (unsafe { e.as_ref() }) else { return };
        let on = !rgb.is_null() && leds > 0;
        e.set_test(on.then(|| unsafe { slice::from_raw_parts(rgb.cast::<Rgb>(), leds as usize) }.to_vec()));
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_status(e: *const Engine) -> i32 {
    guard(3, || unsafe { e.as_ref() }.map_or(0, |e| e.status() as i32))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_copy_leds(e: *const Engine, rgb: *mut u8, max_leds: u32) -> u32 {
    guard(0, || {
        let Some(e) = (unsafe { e.as_ref() }) else { return 0 };
        let leds = e.leds();
        let n = leds.len().min(max_leds as usize);
        if rgb.is_null() || n == 0 {
            return 0;
        }
        unsafe { slice::from_raw_parts_mut(rgb.cast::<Rgb>(), n) }.copy_from_slice(&leds[..n]);
        n as u32
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_layout(json: *const c_char, rects4: *mut f32, max_leds: u32) -> i32 {
    guard(FAILED, || {
        let leds = match unsafe { layout_from(json) } {
            Ok(l) => resolve(&l),
            Err(c) => return c,
        };
        if rects4.is_null() || leds.len() > max_leds as usize {
            return FAILED;
        }
        let out = unsafe { slice::from_raw_parts_mut(rects4.cast::<[f32; 4]>(), leds.len()) };
        for (o, l) in out.iter_mut().zip(&leds) {
            *o = l.map_or([0.0; 4], |r| [r.hmin, r.hmax, r.vmin, r.vmax]);
        }
        leds.len() as i32
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_layout_from_marks(
    json: *const c_char,
    marks: *const u16,
    out: *mut c_char,
    cap: u32,
) -> i32 {
    guard(FAILED, || {
        if marks.is_null() || out.is_null() {
            return FAILED;
        }
        let base = match unsafe { layout_from(json) } {
            Ok(l) => l,
            Err(c) => return c,
        };
        let m = unsafe { slice::from_raw_parts(marks, 5) };
        let marks = Marks { tl: m[0], tr: m[1], br: m[2], bl: m[3], last: m[4] };
        let l = match from_marks(marks, &base) {
            Ok(l) => l,
            Err(e) => return code(e),
        };
        unsafe { write_json(&l, out, cap) }
    })
}

unsafe fn write_json(v: &impl serde::Serialize, out: *mut c_char, cap: u32) -> i32 {
    let Ok(text) = serde_json::to_string(v) else { return FAILED };
    if out.is_null() || text.len() + 1 > cap as usize {
        return FAILED;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), out.cast(), text.len());
        *out.add(text.len()) = 0;
    }
    text.len() as i32
}

/// Lets the app's tests check that both sides agree on the defaults.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bl_default_config(out: *mut c_char, cap: u32) -> i32 {
    guard(FAILED, || unsafe { write_json(&Config::default(), out, cap) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_pointers_are_harmless() {
        use std::ptr::{null, null_mut};
        unsafe {
            bl_destroy(null_mut());
            assert_eq!(bl_set_config(null(), null()), BAD_JSON);
            bl_set_port(null(), null());
            bl_set_mode(null(), 1, 0, 0, 0);
            bl_push_frame(null(), null(), 1, 1, 4);
            bl_push_audio(null(), null(), 1);
            bl_set_test(null(), null(), 1);
            assert_eq!(bl_status(null()), 0);
            assert_eq!(bl_copy_leds(null(), null_mut(), 1), 0);
            assert_eq!(bl_layout(null(), null_mut(), 1), BAD_JSON);
            assert_eq!(bl_layout_from_marks(null(), null(), null_mut(), 0), FAILED);
        }
    }
}
