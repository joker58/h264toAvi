//! H.264 → AVI: a small Windows converter written in Rust.
//!
//! Modules:
//! - `main.rs` — entry point, window and logger setup;
//! - `ui.rs` — the entire egui interface;
//! - `converter.rs` — ez-ffmpeg, progress and cancellation;
//! - `error.rs` — typed errors and user-facing messages.
//!
//! Release Windows builds hide the console; debug builds keep it so FFmpeg
//! logs remain visible.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use eframe::egui;
use h264_to_avi::i18n::Language;
use h264_to_avi::ui;

fn main() -> eframe::Result<()> {
    // FFmpeg reports diagnostics through `log`. Without a logger those messages
    // are lost. Release builds have no console, so keep warnings by default;
    // set RUST_LOG=debug and run from a terminal when deeper logs are needed.
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .format_timestamp_millis()
        .try_init();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("H.264 → AVI")
            .with_inner_size([720.0, 720.0])
            .with_min_inner_size([640.0, 650.0])
            .with_resizable(true)
            .with_icon(make_icon()),
        ..Default::default()
    };

    // Optional arguments:
    //   H264toAVI.exe "D:\video.mp4"
    //   H264toAVI.exe --lang de "D:\video.mp4"
    // The source path is useful for file associations; --lang selects the
    // initial UI language (en, es, pt, ru, de).
    let mut initial_input = None;
    let mut initial_language = Language::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let value = arg.to_string_lossy();
        if value == "--lang" {
            if let Some(code) = args.next()
                && let Some(language) = Language::from_code(&code.to_string_lossy())
            {
                initial_language = language;
            }
        } else if !value.starts_with("--") && initial_input.is_none() {
            initial_input = Some(PathBuf::from(arg));
        }
    }

    eframe::run_native(
        "H.264 → AVI",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(ui::ConverterApp::new(
                cc,
                initial_input,
                initial_language,
            )))
        }),
    )
}

/// A simple window icon generated as RGBA (no external .ico file): a dark
/// rounded square, an amber border and a white play triangle.
fn make_icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let dark = [26u8, 29, 35, 255];
    let accent = [245u8, 166, 35, 255];
    let white = [245u8, 247, 250, 255];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // 13-pixel rounded corners.
            let radius = 13.0f32;
            let cx = if (x as f32) < radius {
                radius
            } else if (x as f32) > (SIZE as f32 - 1.0 - radius) {
                SIZE as f32 - 1.0 - radius
            } else {
                x as f32
            };
            let cy = if (y as f32) < radius {
                radius
            } else if (y as f32) > (SIZE as f32 - 1.0 - radius) {
                SIZE as f32 - 1.0 - radius
            } else {
                y as f32
            };
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            if dx * dx + dy * dy > radius * radius {
                continue; // transparent corner
            }

            let mut color = dark;

            // Border.
            if x < 3 || y < 3 || x >= SIZE - 3 || y >= SIZE - 3 {
                color = accent;
            }

            // Play triangle: narrows from left to right toward the centre.
            if (23..=45).contains(&x) {
                let t = (x - 23) as f32 / 22.0;
                let half = 15.0 * (1.0 - t);
                if (y as f32 - 32.0).abs() <= half {
                    color = white;
                }
            }

            let index = (y * SIZE + x) * 4;
            rgba[index..index + 4].copy_from_slice(&color);
        }
    }

    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}
