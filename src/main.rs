//! H.264 → AVI: небольшой Windows-конвертер на Rust.
//!
//! Модули:
//! - `main.rs` — точка входа, настройка окна и логгера;
//! - `ui.rs` — весь egui-интерфейс;
//! - `converter.rs` — ez-ffmpeg, прогресс, отмена;
//! - `error.rs` — типизированные ошибки и русские сообщения.
//!
//! В release-сборке под Windows отключаем консоль. В debug она остаётся,
//! чтобы видеть логи FFmpeg.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use eframe::egui;
use h264_to_avi::ui;

fn main() -> eframe::Result<()> {
    // FFmpeg пишет диагностику через log. Без логгера сообщения теряются.
    // В release консоли нет, поэтому по умолчанию оставляем только warning;
    // при необходимости можно задать RUST_LOG=debug и запустить из терминала.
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

    // Необязательный аргумент: путь к исходному видео. Удобно для проверки
    // и для будущей ассоциации файлов; флаги (`--...`) игнорируем.
    let initial_input = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|path| !path.to_string_lossy().starts_with("--"));

    eframe::run_native(
        "H.264 → AVI",
        native_options,
        Box::new(move |cc| Ok(Box::new(ui::ConverterApp::new(cc, initial_input)))),
    )
}

/// Простая иконка окна, нарисованная в RGBA (без внешних .ico-файлов).
/// Тёмный скруглённый квадрат, янтарная рамка и белый треугольник «play».
fn make_icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let dark = [26u8, 29, 35, 255];
    let accent = [245u8, 166, 35, 255];
    let white = [245u8, 247, 250, 255];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // Скругление углов радиусом 13 пикселей.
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
                continue; // прозрачный угол
            }

            let mut color = dark;

            // Рамка.
            if x < 3 || y < 3 || x >= SIZE - 3 || y >= SIZE - 3 {
                color = accent;
            }

            // Треугольник «play»: слева направо сужается к центру.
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
