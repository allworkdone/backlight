#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]
mod app; mod editor; mod effects; mod platform; mod settings; mod setup; mod state; mod update;
slint::include_modules!();
fn main() {}
