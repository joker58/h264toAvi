//! Графический интерфейс на egui/eframe.
//!
//! UI-поток никогда не вызывает FFmpeg напрямую: он только ставит задачу в
//! [`ConversionRunner`] и раз в кадр забирает события из канала. Поэтому
//! перетаскивание окна и нажатие «Отмена» работают во время кодирования.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use eframe::egui::{self, Align, Color32, FontFamily, FontId, Layout, RichText, TextStyle};
use rfd::FileDialog;

use crate::converter::{
    AudioCodec, ConversionRunner, Event, Job, ProgressInfo, QualityProfile,
    SUPPORTED_INPUT_EXTENSIONS, Stage, VideoCodec,
};

const ACCENT: Color32 = Color32::from_rgb(245, 166, 35);
const ACCENT_DARK: Color32 = Color32::from_rgb(28, 25, 20);
const OK: Color32 = Color32::from_rgb(98, 214, 135);
const ERROR: Color32 = Color32::from_rgb(255, 120, 120);
const MUTED: Color32 = Color32::from_rgb(160, 166, 176);
const PANEL: Color32 = Color32::from_rgb(24, 27, 33);
const PANEL_2: Color32 = Color32::from_rgb(31, 35, 43);
const WARN_BG: Color32 = Color32::from_rgb(53, 43, 24);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiState {
    Idle,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl UiState {
    fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// Состояние приложения. Пути хранятся как `PathBuf` — именно их получают
/// диалоги и файловые операции; строки нужны только для отображения в TextEdit.
pub struct ConverterApp {
    runner: ConversionRunner,
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    input_text: String,
    output_text: String,
    video: VideoCodec,
    audio: AudioCodec,
    quality: QualityProfile,
    limit_bitrate: bool,
    copy_video: bool,
    state: UiState,
    status: String,
    detail: String,
    progress: f32,
    progress_known: bool,
    result: Option<PathBuf>,
    elapsed: Option<Duration>,
}

impl ConverterApp {
    /// `initial_input` приходит из argv: можно запустить `H264toAVI.exe video.mp4`
    /// (или открыть файл через ассоциацию) и сразу получить заполненный путь.
    pub fn new(cc: &eframe::CreationContext<'_>, initial_input: Option<PathBuf>) -> Self {
        install_windows_font(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);

        let mut app = Self {
            runner: ConversionRunner::new()
                .expect("не удалось создать Tokio runtime для фоновой конвертации"),
            input: None,
            output: None,
            input_text: String::new(),
            output_text: String::new(),
            video: VideoCodec::default(),
            audio: AudioCodec::default(),
            quality: QualityProfile::default(),
            limit_bitrate: true,
            copy_video: false,
            state: UiState::Idle,
            status: "Выберите исходный файл".to_owned(),
            detail: "MP4/MKV с H.264 → AVI (H.264 + MP3). Можно перетащить файл в окно.".to_owned(),
            progress: 0.0,
            progress_known: true,
            result: None,
            elapsed: None,
        };

        if let Some(path) = initial_input {
            app.set_input(path);
        }
        app
    }

    /// Забрать события из фонового потока. Вызывается до отрисовки, чтобы
    /// текущий кадр уже показывал свежий прогресс.
    fn pump_events(&mut self, ctx: &egui::Context) {
        for event in self.runner.poll() {
            match event {
                Event::Stage(stage) => {
                    if self.state == UiState::Running {
                        self.status = stage_title(stage).to_owned();
                        self.detail = if stage == Stage::Encoding && self.copy_video {
                            "Копируем видео без перекодирования, аудио кодируем заново.".to_owned()
                        } else {
                            stage_detail(stage).to_owned()
                        };
                    }
                }
                Event::Progress(info) => {
                    if self.state == UiState::Running {
                        self.apply_progress(info);
                    }
                }
                Event::Finished { output, elapsed } => {
                    self.state = UiState::Done;
                    self.status = "Готово".to_owned();
                    self.detail = format!(
                        "AVI сохранён: {}\nВремя: {}",
                        output.display(),
                        format_duration(elapsed)
                    );
                    self.progress = 1.0;
                    self.progress_known = true;
                    self.result = Some(output);
                    self.elapsed = Some(elapsed);
                }
                Event::Failed(message) => {
                    self.state = UiState::Failed;
                    self.status = "Ошибка".to_owned();
                    self.detail = message;
                    self.progress = 0.0;
                    self.progress_known = true;
                }
                Event::Cancelled => {
                    self.state = UiState::Cancelled;
                    self.status = "Отменено".to_owned();
                    self.detail = "Конвертация прервана, недописанный файл удалён.".to_owned();
                    self.progress = 0.0;
                    self.progress_known = true;
                }
            }
        }

        if self.runner.is_busy() {
            // Пока идёт кодирование, egui должен просыпаться, даже если мышь
            // не двигается. 100 мс достаточно для плавного прогресс-бара.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn apply_progress(&mut self, info: ProgressInfo) {
        self.progress_known = info.percent.is_some();
        if let Some(percent) = info.percent {
            // 100% показываем только после успешного wait() и rename.
            self.progress = (percent / 100.0).clamp(0.0, 0.995);
        }

        let mut parts = Vec::new();
        match info.total {
            Some(total) => parts.push(format!(
                "{} / {}",
                format_duration(info.out_time),
                format_duration(total)
            )),
            None => parts.push(format!("Обработано: {}", format_duration(info.out_time))),
        }
        if let Some(speed) = info.speed {
            parts.push(format!("{speed:.2}×"));
        }
        if let Some(fps) = info.fps {
            parts.push(format!("{fps:.1} кадр/с"));
        }
        self.detail = parts.join("  ·  ");
    }

    fn set_input(&mut self, path: PathBuf) {
        if self.runner.is_busy() {
            return;
        }
        self.input_text = path.display().to_string();
        self.input = Some(path.clone());

        // Предлагаем имя рядом с исходником; пользователь может изменить его
        // через диалог сохранения.
        let suggested = suggested_output(&path);
        self.output_text = suggested.display().to_string();
        self.output = Some(suggested);

        self.state = UiState::Idle;
        self.status = "Файл выбран".to_owned();
        self.detail = "Проверьте имя выходного файла и нажмите «Конвертировать».".to_owned();
        self.progress = 0.0;
        self.progress_known = true;
        self.result = None;
        self.elapsed = None;
    }

    fn set_output(&mut self, path: PathBuf) {
        if self.runner.is_busy() {
            return;
        }
        let path = ensure_avi_extension(path);
        self.output_text = path.display().to_string();
        self.output = Some(path);
        if self.state.is_terminal() {
            self.state = UiState::Idle;
            self.status = "Готово к конвертации".to_owned();
            self.detail = "Нажмите «Конвертировать», чтобы начать.".to_owned();
            self.progress = 0.0;
            self.progress_known = true;
            self.result = None;
            self.elapsed = None;
        }
    }

    fn pick_input(&mut self) {
        let mut dialog = FileDialog::new()
            .set_title("Выберите исходное видео (H.264)")
            .add_filter(
                "Видео H.264",
                &["mp4", "mkv", "mov", "m4v", "h264", "264", "ts", "m2ts"],
            )
            .add_filter("Все файлы", &["*"]);
        if let Some(dir) = self
            .input
            .as_ref()
            .and_then(|path| path.parent())
            .filter(|path| path.is_dir())
        {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.set_input(path);
        }
    }

    fn pick_output(&mut self) {
        let suggestion = self
            .output
            .clone()
            .or_else(|| self.input.as_ref().map(|path| suggested_output(path)));

        let mut dialog = FileDialog::new()
            .set_title("Сохранить AVI как…")
            .add_filter("AVI видео", &["avi"]);

        if let Some(path) = suggestion.as_ref() {
            if let Some(parent) = path.parent().filter(|path| path.is_dir()) {
                dialog = dialog.set_directory(parent);
            }
            if let Some(name) = path.file_name() {
                dialog = dialog.set_file_name(name.to_string_lossy().into_owned());
            }
        }

        if let Some(path) = dialog.save_file() {
            self.set_output(path);
        }
    }

    fn start_conversion(&mut self) {
        let (Some(input), Some(output)) = (self.input.clone(), self.output.clone()) else {
            self.state = UiState::Failed;
            self.status = "Ошибка".to_owned();
            self.detail = "Сначала выберите исходный файл и место сохранения.".to_owned();
            return;
        };

        let job = Job {
            input,
            output,
            video: self.video,
            audio: self.audio,
            quality: self.quality,
            limit_bitrate: self.limit_bitrate,
            copy_video: self.copy_video,
        };

        match self.runner.start(job) {
            Ok(()) => {
                self.state = UiState::Running;
                self.status = "Анализ файла…".to_owned();
                self.detail = "FFmpeg проверяет контейнер и дорожки.".to_owned();
                self.progress = 0.0;
                self.progress_known = true;
                self.result = None;
                self.elapsed = None;
            }
            Err(error) => {
                self.state = UiState::Failed;
                self.status = "Ошибка".to_owned();
                self.detail = error.to_string();
            }
        }
    }

    /// Общие элементы выбора файла: подпись, поле и кнопка.
    fn path_row(
        ui: &mut egui::Ui,
        label: &str,
        text: &mut String,
        hint: &str,
        button: &str,
        enabled: bool,
    ) -> bool {
        ui.label(RichText::new(label).strong());
        let mut clicked = false;
        ui.horizontal(|ui| {
            let button_width = 162.0;
            let field_width = (ui.available_width() - button_width - 8.0).max(100.0);
            let field = egui::TextEdit::singleline(text)
                .hint_text(hint)
                .desired_width(field_width)
                .interactive(false);
            ui.add_sized([field_width, 31.0], field);
            clicked = ui
                .add_enabled(
                    enabled,
                    egui::Button::new(button).min_size(egui::vec2(button_width, 31.0)),
                )
                .clicked();
        });
        clicked
    }

    fn show_header(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("H.264 → AVI")
                        .font(FontId::new(30.0, FontFamily::Proportional))
                        .strong()
                        .color(Color32::from_rgb(240, 242, 245)),
                );
                ui.label(
                    RichText::new("Перекодирование видео для старых плееров и техники")
                        .size(13.0)
                        .color(MUTED),
                );
            });
        });
        ui.add_space(8.0);
    }

    fn show_files(&mut self, ui: &mut egui::Ui) {
        let busy = self.runner.is_busy();
        if Self::path_row(
            ui,
            "Исходный файл",
            &mut self.input_text,
            "Файл не выбран",
            "Выбрать файл…",
            !busy,
        ) {
            self.pick_input();
        }

        ui.add_space(4.0);
        if Self::path_row(
            ui,
            "Сохранить как",
            &mut self.output_text,
            "Место сохранения не выбрано",
            "Выбрать место…",
            !busy,
        ) {
            self.pick_output();
        }

        ui.label(
            RichText::new(
                "Поддерживаются MP4, MKV, MOV, M4V, H.264, TS. Можно перетащить файл в окно.",
            )
            .size(12.0)
            .color(MUTED),
        );
    }

    fn show_codecs(&mut self, ui: &mut egui::Ui) {
        let busy = self.runner.is_busy();
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.copy_video, |ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Видеокодек").strong());
                        egui::ComboBox::from_id_salt("video_codec")
                            .width(195.0)
                            .selected_text(self.video.label())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.video,
                                    VideoCodec::H264,
                                    VideoCodec::H264.label(),
                                );
                                ui.selectable_value(
                                    &mut self.video,
                                    VideoCodec::Mpeg4,
                                    VideoCodec::Mpeg4.label(),
                                );
                            });
                    });
                });

                ui.add_space(12.0);

                ui.vertical(|ui| {
                    ui.label(RichText::new("Аудиокодек").strong());
                    egui::ComboBox::from_id_salt("audio_codec")
                        .width(180.0)
                        .selected_text(self.audio.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.audio,
                                AudioCodec::Mp3,
                                AudioCodec::Mp3.label(),
                            );
                            ui.selectable_value(
                                &mut self.audio,
                                AudioCodec::Pcm,
                                AudioCodec::Pcm.label(),
                            );
                        });
                });

                ui.add_space(12.0);

                ui.add_enabled_ui(!self.copy_video, |ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Качество").strong());
                        egui::ComboBox::from_id_salt("quality_profile")
                            .width(195.0)
                            .selected_text(self.quality.label())
                            .show_ui(ui, |ui| {
                                for profile in [
                                    QualityProfile::Compact,
                                    QualityProfile::Balanced,
                                    QualityProfile::High,
                                ] {
                                    ui.selectable_value(
                                        &mut self.quality,
                                        profile,
                                        profile.label(),
                                    );
                                }
                            });
                    });
                });
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.copy_video, |ui| {
                    ui.checkbox(&mut self.limit_bitrate, "Ограничивать битрейт по исходнику")
                        .on_hover_text(
                            "maxrate = битрейт видеодорожки исходника × 1,1. \
                         Если метаданные не содержат битрейт, он оценивается по размеру файла.",
                        );
                });
                ui.add_space(10.0);
                ui.checkbox(&mut self.copy_video, "Копировать видео без перекодирования")
                    .on_hover_text(
                        "Видео не декодируется и не кодируется заново: размер будет близок \
                     к исходнику. H.264 в AVI и OpenDML могут не открыться в старом плеере.",
                    );
            });

            ui.add_space(1.0);
            if self.copy_video {
                ui.label(
                    RichText::new(
                        "⚠ Режим копирования: видео не перекодируется; старый плеер может \
                         не открыть H.264 в AVI. Качество и лимит битрейта не применяются.",
                    )
                    .size(12.0)
                    .color(ACCENT),
                );
            } else {
                ui.label(
                    RichText::new(format!("{}  {}", self.video.hint(), self.audio.hint()))
                        .size(12.0)
                        .color(MUTED),
                );
            }
        });
    }

    fn show_warning(&self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(WARN_BG)
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("AVI").strong().color(ACCENT));
                    ui.label(
                        RichText::new(
                            "— устаревший контейнер. H.264 в AVI требует FourCC H264 и \
                             может не открыться в старом плеере; тогда выберите MPEG-4 Part 2. \
                             AVI также ограничен по размеру/индексации (OpenDML), а субтитры \
                             и дополнительные дорожки в этот файл не переносятся.",
                        )
                        .size(12.0)
                        .color(Color32::from_rgb(228, 205, 160)),
                    );
                });
            });
    }

    fn show_progress(&mut self, ui: &mut egui::Ui) {
        let busy = self.runner.is_busy();
        let color = match self.state {
            UiState::Done => OK,
            UiState::Failed => ERROR,
            UiState::Running => ACCENT,
            _ => MUTED,
        };

        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.status).strong().color(color));
            if busy {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(elapsed) = self.elapsed {
                    ui.label(
                        RichText::new(format_duration(elapsed))
                            .size(12.0)
                            .color(MUTED),
                    );
                } else if busy && self.progress_known {
                    ui.label(
                        RichText::new(format!("{:.0}%", self.progress * 100.0))
                            .size(12.0)
                            .color(MUTED),
                    );
                }
            });
        });

        let mut bar = egui::ProgressBar::new(self.progress)
            .desired_height(18.0)
            .corner_radius(egui::CornerRadius::same(6))
            .fill(color);
        bar = if self.progress_known {
            bar.show_percentage()
        } else {
            bar.text("Кодирование…").animate(busy)
        };
        ui.add(bar);

        if !self.detail.is_empty() {
            let text_color = if self.state == UiState::Failed {
                ERROR
            } else {
                MUTED
            };
            ui.add(
                egui::Label::new(RichText::new(&self.detail).size(12.5).color(text_color)).wrap(),
            );
        }
    }

    fn show_actions(&mut self, ui: &mut egui::Ui) {
        let busy = self.runner.is_busy();
        let can_start = !busy && self.input.is_some() && self.output.is_some();

        ui.horizontal(|ui| {
            let button =
                egui::Button::new(RichText::new("Конвертировать").strong().color(ACCENT_DARK))
                    .fill(ACCENT)
                    .min_size(egui::vec2(190.0, 38.0))
                    .corner_radius(egui::CornerRadius::same(7));

            let start_button = ui.add_enabled(can_start, button);
            if start_button.on_hover_text("Ctrl+Enter или F5").clicked() {
                self.start_conversion();
            }

            if busy {
                if ui
                    .add(
                        egui::Button::new("Отмена")
                            .min_size(egui::vec2(110.0, 38.0))
                            .corner_radius(egui::CornerRadius::same(7)),
                    )
                    .clicked()
                {
                    self.runner.cancel();
                    self.status = "Отмена…".to_owned();
                    self.detail = "Останавливаем FFmpeg и удаляем недописанный файл.".to_owned();
                }
            } else if self.state == UiState::Done
                && ui
                    .add(
                        egui::Button::new("Открыть папку")
                            .min_size(egui::vec2(140.0, 38.0))
                            .corner_radius(egui::CornerRadius::same(7)),
                    )
                    .clicked()
                && let Some(path) = self.result.as_ref()
            {
                open_in_explorer(path);
            }
        });
    }

    fn show_footer(&self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("ez-ffmpeg · egui/eframe · Windows")
                    .size(11.0)
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "FFmpeg linked · {}",
                        SUPPORTED_INPUT_EXTENSIONS.join("/")
                    ))
                    .size(10.5)
                    .color(MUTED),
                );
            });
        });
    }
}

impl eframe::App for ConverterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump_events(ctx);

        // Drag-and-drop: удобно, но не мешает работе во время конвертации.
        if !self.runner.is_busy()
            && let Some(path) = ctx.input(|input| {
                input
                    .raw
                    .dropped_files
                    .iter()
                    .find_map(|file| file.path.clone())
            })
        {
            self.set_input(path);
        }

        // Горячие клавиши: Ctrl+Enter — старт, Esc — отмена.
        let start_shortcut = ctx.input_mut(|input| {
            input.consume_key(egui::Modifiers::CTRL, egui::Key::Enter)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::F5)
        });
        if start_shortcut && !self.runner.is_busy() && self.input.is_some() && self.output.is_some()
        {
            self.start_conversion();
        }
        if self.runner.is_busy() && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.runner.cancel();
            self.status = "Отмена…".to_owned();
            self.detail = "Останавливаем FFmpeg и удаляем недописанный файл.".to_owned();
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(20, 18))
                    .fill(PANEL),
            )
            .show(ctx, |ui| {
                self.show_header(ui);
                self.show_files(ui);
                ui.add_space(6.0);
                self.show_codecs(ui);
                ui.add_space(4.0);
                self.show_warning(ui);
                ui.add_space(10.0);
                self.show_progress(ui);
                ui.add_space(8.0);
                self.show_actions(ui);
                ui.add_space(8.0);
                self.show_footer(ui);
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Закрытие окна во время конвертации = отмена. shutdown() не даёт
        // процессу «зависнуть» из-за FFmpeg-потоков.
        self.runner.shutdown();
    }
}

fn stage_title(stage: Stage) -> &'static str {
    match stage {
        Stage::Analyzing => "Анализ файла…",
        Stage::Encoding => "Конвертация…",
        Stage::Finalizing => "Финализация…",
    }
}

fn stage_detail(stage: Stage) -> &'static str {
    match stage {
        Stage::Analyzing => "FFmpeg проверяет контейнер и дорожки.",
        Stage::Encoding => "Перекодируем видео и аудио. GUI остаётся отзывчивым.",
        Stage::Finalizing => "Дописываем индекс AVI и переносим готовый файл.",
    }
}

fn suggested_output(input: &Path) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .map(|value| value.to_string_lossy())
        .unwrap_or_else(|| "video".into());
    parent.join(format!("{stem}_avi.avi"))
}

fn ensure_avi_extension(mut path: PathBuf) -> PathBuf {
    let is_avi = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("avi"))
        .unwrap_or(false);
    if !is_avi {
        path.set_extension("avi");
    }
    path
}

fn format_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn open_in_explorer(path: &Path) {
    if let Some(parent) = path.parent() {
        // explorer.exe не показывает консоль, отдельный cmd не нужен.
        let _ = Command::new("explorer.exe").arg(parent).spawn();
    }
}

/// egui по умолчанию содержит шрифт с кириллицей, но системный Segoe UI
/// выглядит на Windows-native и гарантированно покрывает русский язык.
fn install_windows_font(ctx: &egui::Context) {
    let windir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let candidates = [
        windir.join("Fonts").join("segoeui.ttf"),
        windir.join("Fonts").join("arial.ttf"),
        windir.join("Fonts").join("tahoma.ttf"),
    ];

    let Some(bytes) = candidates.iter().find_map(|path| std::fs::read(path).ok()) else {
        return;
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "windows-ui".to_owned(),
        egui::FontData::from_owned(bytes).into(),
    );
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "windows-ui".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn configure_style(ctx: &egui::Context) {
    // Без этого egui выбирает светлую тему по настройке Windows, и часть
    // виджетов (кнопки, поля, progress bar) остаётся светлой на тёмном фоне.
    ctx.set_theme(egui::ThemePreference::Dark);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = PANEL;
    style.visuals.window_fill = PANEL_2;
    style.visuals.extreme_bg_color = Color32::from_rgb(18, 20, 24);
    style.visuals.faint_bg_color = Color32::from_rgb(28, 31, 38);
    style.visuals.selection.bg_fill = Color32::from_rgb(92, 68, 24);
    style.visuals.selection.stroke.color = ACCENT;
    style.visuals.hyperlink_color = ACCENT;
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(42, 47, 56);
    style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(38, 42, 50);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(55, 61, 72);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(51, 57, 67);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(65, 72, 84);
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(13.0, 6.0);
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(24.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.5, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.0, FontFamily::Proportional),
    );
    ctx.set_style(style);
}
