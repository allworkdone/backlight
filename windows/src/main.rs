// Without this Windows opens a console beside the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod editor;
mod effects;
mod platform;
mod rows;
mod settings;
mod setup;
mod shell;
mod state;
mod update;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let asked = |what: &str| std::env::args().any(|a| a == what);
    if asked("--quit") {
        platform::quit_other();
        return Ok(());
    }
    if !platform::is_first() {
        platform::show_other();
        return Ok(());
    }
    // Pictures use settings of their own.
    #[cfg(debug_assertions)]
    let pictures = std::env::var_os("BACKLIGHT_PICTURES").map(std::path::PathBuf::from);
    #[cfg(not(debug_assertions))]
    let pictures: Option<std::path::PathBuf> = None;

    let folder = pictures.clone().unwrap_or_else(platform::data_folder);
    let shell = shell::start(settings::Store::new(&folder), asked("--hidden"))?;
    #[cfg(debug_assertions)]
    if let Some(folder) = pictures {
        shell::take_pictures(folder);
    }
    let ended = slint::run_event_loop_until_quit();
    shell.app.borrow_mut().shutdown();
    ended
}
