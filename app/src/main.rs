// SPDX-License-Identifier: MIT
//! LBF Pack — open, extract and create archives.
//!
//! `lbfpack <archive>` opens; `lbfpack x <archive>` extracts next to it (smart);
//! `lbfpack a <file|folder>…` starts a new archive of the given items.
#![windows_subsystem = "windows"]

mod gui;

use lbf_core::{AppPaths, CommonSettings, ToolInfo, settings as cfg, single_instance};

pub const TOOL: ToolInfo = ToolInfo { id: "pack", name: "LBF Pack", version: env!("CARGO_PKG_VERSION") };
pub const WINDOW_CLASS: &str = "LBF.Pack.Main";
pub const FTL: &[(&str, &str)] = &[("en", include_str!("../i18n/en/lbfpack.ftl")), ("fa", include_str!("../i18n/fa/lbfpack.ftl"))];

fn main() {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .map(|a| if a.starts_with("--") || a == "x" || a == "a" { a } else { std::path::absolute(&a).map(|p| p.display().to_string()).unwrap_or(a) })
        .collect();
    let paths = AppPaths::new(TOOL.id);
    let mut common: CommonSettings = cfg::load(&paths.common_file);
    if let Ok(l) = std::env::var("LBF_LANG") {
        common.language = Some(l);
    }
    match std::env::var("LBF_THEME").as_deref() {
        Ok("dark") => common.theme = lbf_core::ThemePref::Dark,
        Ok("light") => common.theme = lbf_core::ThemePref::Light,
        _ => {}
    }
    lbf_i18n::init(FTL, common.language.as_deref());
    lbf_core::crash::install(TOOL, &paths);
    // "Compress with LBF Pack" on several items starts one process per item: collect them in one window.
    if args.first().is_some_and(|a| a == "a") {
        let instance = single_instance::SingleInstance::acquire(TOOL.id);
        if !instance.is_primary() {
            single_instance::forward_to_primary(WINDOW_CLASS, &args);
            return;
        }
        run(paths, common, args);
        return;
    }
    run(paths, common, args);
}

fn run(paths: AppPaths, common: CommonSettings, args: Vec<String>) {
    let _com = lbf_win::com::ComGuard::sta();
    lbf_ui::init(common.theme);
    gui::run(paths, args);
}
