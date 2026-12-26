#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod data;
mod grid;
mod settings;
mod tabs;
mod widgets;

use eframe::egui;
use simmodel::config::ViewConfig;
use simmodel::simulator::Simulator;
use std::io::Write;
use std::path::PathBuf;

const TITLE: &str = "RiseSim Rust";

// The release build has no console, so anything printed is never seen.
fn show_message(level: rfd::MessageLevel, title: &str, text: &str) {
    rfd::MessageDialog::new()
        .set_level(level)
        .set_title(title)
        .set_description(text)
        .show();
}

fn install_panic_hook() {
    let folder = data::data_dir_for_crash_log();
    std::panic::set_hook(Box::new(move |info| {
        let version = env!("CARGO_PKG_VERSION");
        let _ = std::fs::create_dir_all(&folder);
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder.join("crash.log"));
        if let Ok(mut log) = log {
            let _ = writeln!(log, "{version}: {info}\n");
        }
        show_message(
            rfd::MessageLevel::Error,
            TITLE,
            "予期しないエラーが発生しました。\nデータフォルダの crash.log を確認してください。",
        );
    }));
}

fn load() -> Result<(Simulator, ViewConfig, PathBuf, data::DeployReport), String> {
    let folder = data::resolve_data_dir()?;
    let report = data::deploy_embedded(&folder)
        .map_err(|e| format!("データファイルの準備に失敗しました。\n{e}"))?;
    let failed = |e| {
        let folder = folder.display();
        format!("データの読み込みに失敗しました。\n{e}\n\nデータフォルダ: {folder}")
    };
    let sim = Simulator::load(&folder).map_err(failed)?;
    let view = ViewConfig::load(&folder).map_err(failed)?;
    Ok((sim, view, folder, report))
}

fn main() {
    install_panic_hook();
    let (sim, view, folder, report) = match load() {
        Ok(loaded) => loaded,
        Err(error) => {
            show_message(rfd::MessageLevel::Error, "起動エラー", &error);
            return;
        }
    };
    let mut status = "モンハンライズスキルシミュレータ for Windows".to_string();
    if report.has_changes() || !report.kept_edited.is_empty() {
        status += &format!(" / {}", report.summary());
    }
    if !report.kept_edited.is_empty() {
        let files = report.kept_edited.join(", ");
        let text = format!("編集済みのデータファイルを残し、新しい内容を .new として隣に置きました。\n対象: {files}");
        show_message(rfd::MessageLevel::Info, "データ更新", &text);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([1000.0, 640.0]),
        persistence_path: Some(folder.join("window.ron")),
        ..Default::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(
                &cc.egui_ctx,
                sim,
                view,
                folder,
                status,
            )))
        }),
    );
    if let Err(error) = result {
        let text = format!("画面を起動できませんでした。\n{error}");
        show_message(rfd::MessageLevel::Error, "起動エラー", &text);
    }
}
