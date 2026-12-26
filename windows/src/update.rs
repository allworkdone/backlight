//! Looks for a new version among the GitHub releases. Installing it is up to the user.
use crate::platform;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

pub const CURRENT: &str = env!("BACKLIGHT_VERSION");
pub const PAGE: &str = "https://github.com/allworkdone/backlight/releases/latest";
const FEED: &str = "https://api.github.com/repos/allworkdone/backlight/releases/latest";

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Found {
    #[default]
    Nothing,
    Checking,
    UpToDate,
    Version(String),
    Failed,
}

#[derive(Default)]
pub struct Update {
    pub found: Found,
    answer: Option<Receiver<Option<Found>>>,
    /// A failed check nobody asked for is not mentioned.
    quiet: bool,
    checked: Option<Instant>,
}

pub fn check(u: &mut Update, quiet: bool) {
    if u.answer.is_some() {
        return;
    }
    let (send, answer) = channel();
    (u.answer, u.quiet, u.checked) = (Some(answer), quiet, Some(Instant::now()));
    if !quiet {
        u.found = Found::Checking;
    }
    std::thread::spawn(move || send.send(platform::fetch(FEED).and_then(|text| read(&text, CURRENT))));
}

pub fn is_due(u: &Update) -> bool {
    u.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(24 * 60 * 60))
}

pub fn poll(u: &mut Update) {
    let Some(answer) = u.answer.as_ref().and_then(|a| a.try_recv().ok()) else { return };
    u.answer = None;
    match answer {
        Some(found) => u.found = found,
        None if !u.quiet => u.found = Found::Failed,
        None => (),
    }
}

/// A release counts only if it has something to install on Windows.
fn read(reply: &str, current: &str) -> Option<Found> {
    let v: serde_json::Value = serde_json::from_str(reply).ok()?;
    let version = v["tag_name"].as_str()?.trim_start_matches('v');
    let ours = v["assets"].as_array()?.iter().any(|a| a["name"].as_str().is_some_and(|n| n.contains("Windows")));
    let parts = |v: &str| v.split('.').map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    let newer = ours && parts(version) > parts(current);
    Some(if newer { Found::Version(version.into()) } else { Found::UpToDate })
}

#[test]
fn reads_releases() {
    let reply = |tag: &str, file: &str| format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"{file}"}}]}}"#);
    let setup = "Backlight-0.10.0-Windows-Setup.exe";
    assert_eq!(read(&reply("v0.10.0", setup), "0.9.9"), Some(Found::Version("0.10.0".into())));
    assert_eq!(read(&reply("v0.9.9", setup), "0.9.9"), Some(Found::UpToDate));
    assert_eq!(read(&reply("v0.10.0", "Backlight-0.10.0.dmg"), "0.9.9"), Some(Found::UpToDate));
    assert_eq!(read("rate limited", "0.9.9"), None);
}
