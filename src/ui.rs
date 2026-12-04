//! egui/eframe user interface.
//!
//! The UI thread never calls FFmpeg directly: it only submits jobs to
//! [`ConversionRunner`] and polls channel events once per frame. Window dragging
//! and the Cancel button therefore stay responsive during encoding.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, FontFamily, FontId, Layout, RichText, TextStyle};
use rfd::FileDialog;

use crate::converter::{
    AudioCodec, ConversionRunner, Event, HardwareAcceleration, Job, ProgressInfo, QualityProfile,
    SUPPORTED_INPUT_EXTENSIONS, Stage, VideoCodec,
};
use crate::error::AppError;
use crate::i18n::{Language, Strings, strings};
use crate::logging;

const ACCENT: Color32 = Color32::from_rgb(245, 166, 35);
const ACCENT_DARK: Color32 = Color32::from_rgb(28, 25, 20);
const OK: Color32 = Color32::from_rgb(98, 214, 135);
const ERROR: Color32 = Color32::from_rgb(255, 120, 120);
const MUTED: Color32 = Color32::from_rgb(160, 166, 176);
const PANEL: Color32 = Color32::from_rgb(24, 27, 33);
const PANEL_2: Color32 = Color32::from_rgb(31, 35, 43);
const WARN_BG: Color32 = Color32::from_rgb(53, 43, 24);
const GITHUB_ACCOUNT_URL: &str = "https://github.com/joker58";
const GITHUB_REPO_URL: &str = "https://github.com/joker58/h264toAvi";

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

/// Application state. Paths are kept as `PathBuf` for dialogs and filesystem
/// operations; strings exist only for display in read-only fields.
pub struct ConverterApp {
    runner: ConversionRunner,
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    input_text: String,
    output_text: String,
    video: VideoCodec,
    audio: AudioCodec,
    quality: QualityProfile,
    hardware: HardwareAcceleration,
    limit_bitrate: bool,
    copy_video: bool,
    language: Language,
    state: UiState,
    stage: Stage,
    status: String,
    detail: String,
    progress: f32,
    progress_known: bool,
    last_progress: Option<ProgressInfo>,
    result: Option<PathBuf>,
    elapsed: Option<Duration>,
    error: Option<AppError>,
    cancelling: bool,
    log_path: PathBuf,
    smoke_test: bool,
    started: Instant,
    show_about: bool,
}

impl ConverterApp {
    /// `initial_input` comes from argv: `H264toAVI.exe video.mp4` (or a file
    /// association) pre-fills the source path.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_input: Option<PathBuf>,
        initial_language: Language,
        log_path: PathBuf,
        smoke_test: bool,
    ) -> Self {
        install_windows_font(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);

        let mut app = Self {
            runner: ConversionRunner::new()
                .expect("could not create the Tokio runtime for background conversion"),
            input: None,
            output: None,
            input_text: String::new(),
            output_text: String::new(),
            video: VideoCodec::default(),
            audio: AudioCodec::default(),
            quality: QualityProfile::default(),
            hardware: HardwareAcceleration::default(),
            limit_bitrate: true,
            copy_video: false,
            language: initial_language,
            state: UiState::Idle,
            stage: Stage::Analyzing,
            status: String::new(),
            detail: String::new(),
            progress: 0.0,
            progress_known: true,
            last_progress: None,
            result: None,
            elapsed: None,
            error: None,
            cancelling: false,
            log_path,
            smoke_test,
            started: Instant::now(),
            show_about: false,
        };

        if let Some(path) = initial_input {
            app.set_input(path);
        }
        app
    }

    /// Drain events from the background thread before drawing so the current
    /// frame already shows the latest progress.
    fn pump_events(&mut self, ctx: &egui::Context) {
        for event in self.runner.poll() {
            match event {
                Event::Stage(stage) => {
                    if self.state == UiState::Running {
                        self.stage = stage;
                    }
                }
                Event::Progress(info) => {
                    if self.state == UiState::Running {
                        self.last_progress = Some(info.clone());
                        self.apply_progress(info);
                    }
                }
                Event::Finished { output, elapsed } => {
                    self.state = UiState::Done;
                    self.cancelling = false;
                    self.progress = 1.0;
                    self.progress_known = true;
                    self.result = Some(output);
                    self.elapsed = Some(elapsed);
                }
                Event::Failed(error) => {
                    self.state = UiState::Failed;
                    self.cancelling = false;
                    self.error = Some(error);
                    self.progress = 0.0;
                    self.progress_known = true;
                }
                Event::Cancelled => {
                    self.state = UiState::Cancelled;
                    self.cancelling = false;
                    self.progress = 0.0;
                    self.progress_known = true;
                }
            }
        }

        if self.runner.is_busy() {
            // While encoding, egui must wake up even when the mouse is idle.
            // 100 ms keeps the progress bar smooth.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn apply_progress(&mut self, info: ProgressInfo) {
        self.progress_known = info.percent.is_some();
        if let Some(percent) = info.percent {
            // Show 100% only after a successful wait() and rename.
            self.progress = (percent / 100.0).clamp(0.0, 0.995);
        }
    }

    /// Rebuild status and detail for the active language. Called every frame,
    /// so switching languages updates running jobs immediately.
    fn refresh_texts(&mut self) {
        let s = strings(self.language);
        match self.state {
            UiState::Idle => {
                if self.input.is_some() {
                    self.status = s.file_selected_status.to_owned();
                    self.detail = s.file_selected_detail.to_owned();
                } else {
                    self.status = s.select_source_status.to_owned();
                    self.detail = s.initial_detail.to_owned();
                }
            }
            UiState::Running => {
                if self.cancelling {
                    self.status = s.cancelling_status.to_owned();
                    self.detail = s.cancelling_detail.to_owned();
                    return;
                }
                self.status = match self.stage {
                    Stage::Analyzing => s.analyzing_status,
                    Stage::Encoding => s.converting_status,
                    Stage::Finalizing => s.finalizing_status,
                }
                .to_owned();
                self.detail = match self.stage {
                    Stage::Analyzing => s.analyzing_detail.to_owned(),
                    Stage::Finalizing => s.finalizing_detail.to_owned(),
                    Stage::Encoding => {
                        if let Some(progress) = self.last_progress.as_ref() {
                            progress_detail(progress, s)
                        } else if self.copy_video {
                            s.copying_detail.to_owned()
                        } else {
                            s.converting_detail.to_owned()
                        }
                    }
                };
            }
            UiState::Done => {
                self.status = s.done_status.to_owned();
                if let Some(path) = self.result.as_ref() {
                    let elapsed = self
                        .elapsed
                        .map(format_duration)
                        .unwrap_or_else(|| "—".to_owned());
                    self.detail = format!(
                        "{} {}\n{} {}",
                        s.saved_prefix,
                        path.display(),
                        s.elapsed_label,
                        elapsed
                    );
                } else {
                    self.detail.clear();
                }
            }
            UiState::Failed => {
                self.status = s.error_status.to_owned();
                self.detail = self
                    .error
                    .as_ref()
                    .map(|error| error.localized(self.language))
                    .unwrap_or_default();
            }
            UiState::Cancelled => {
                self.status = s.cancelled_status.to_owned();
                self.detail = s.cancelled_detail.to_owned();
            }
        }
    }

    fn set_input(&mut self, path: PathBuf) {
        if self.runner.is_busy() {
            return;
        }
        self.input_text = path.display().to_string();
        self.input = Some(path.clone());

        // Suggest an output name next to the source; the user can change it in
        // the save dialog.
        let suggested = suggested_output(&path);
        self.output_text = suggested.display().to_string();
        self.output = Some(suggested);

        self.state = UiState::Idle;
        self.stage = Stage::Analyzing;
        self.progress = 0.0;
        self.progress_known = true;
        self.last_progress = None;
        self.result = None;
        self.elapsed = None;
        self.error = None;
        self.cancelling = false;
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
            self.stage = Stage::Analyzing;
            self.progress = 0.0;
            self.progress_known = true;
            self.last_progress = None;
            self.result = None;
            self.elapsed = None;
            self.error = None;
            self.cancelling = false;
        }
    }

    fn pick_input(&mut self) {
        let s = strings(self.language);
        let mut dialog = FileDialog::new()
            .set_title(s.dialog_source_title)
            .add_filter(
                s.dialog_h264_filter,
                &["mp4", "mkv", "mov", "m4v", "h264", "264", "ts", "m2ts"],
            )
            .add_filter(s.dialog_all_files, &["*"]);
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

        let s = strings(self.language);
        let mut dialog = FileDialog::new()
            .set_title(s.dialog_save_title)
            .add_filter(s.dialog_avi_filter, &["avi"]);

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
            self.error = Some(AppError::MissingSelection);
            return;
        };

        let job = Job {
            input,
            output,
            video: self.video,
            audio: self.audio,
            quality: self.quality,
            hardware: if self.video == VideoCodec::H264 {
                self.hardware
            } else {
                HardwareAcceleration::Cpu
            },
            limit_bitrate: self.limit_bitrate,
            copy_video: self.copy_video,
        };

        match self.runner.start(job) {
            Ok(()) => {
                self.state = UiState::Running;
                self.stage = Stage::Analyzing;
                self.cancelling = false;
                self.progress = 0.0;
                self.progress_known = true;
                self.last_progress = None;
                self.result = None;
                self.elapsed = None;
                self.error = None;
            }
            Err(error) => {
                self.state = UiState::Failed;
                self.error = Some(error);
            }
        }
    }

    /// Shared file row: label, read-only path field and a button.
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

    fn show_header(&mut self, ui: &mut egui::Ui) {
        let s = strings(self.language);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("H.264 → AVI")
                        .font(FontId::new(30.0, FontFamily::Proportional))
                        .strong()
                        .color(Color32::from_rgb(240, 242, 245)),
                );
                ui.label(RichText::new(s.subtitle).size(13.0).color(MUTED));
            });

            let mut open_about = false;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::ComboBox::from_id_salt("language_selector")
                    .width(125.0)
                    .selected_text(self.language.native_name())
                    .show_ui(ui, |ui| {
                        for language in Language::ALL {
                            ui.selectable_value(
                                &mut self.language,
                                language,
                                language.native_name(),
                            );
                        }
                    });
                if ui
                    .add(
                        egui::Button::new(RichText::new("ℹ").size(17.0))
                            .min_size(egui::vec2(30.0, 25.0)),
                    )
                    .on_hover_text(s.about)
                    .clicked()
                {
                    open_about = true;
                }
                ui.hyperlink_to("GitHub", GITHUB_REPO_URL)
                    .on_hover_text(GITHUB_REPO_URL);
            });
            if open_about {
                self.show_about = true;
            }
        });
        ui.add_space(8.0);
    }

    fn show_files(&mut self, ui: &mut egui::Ui) {
        let s = strings(self.language);
        let busy = self.runner.is_busy();
        if Self::path_row(
            ui,
            s.source_file,
            &mut self.input_text,
            s.no_file_selected,
            s.choose_file,
            !busy,
        ) {
            self.pick_input();
        }

        ui.add_space(4.0);
        if Self::path_row(
            ui,
            s.save_as,
            &mut self.output_text,
            s.no_output_selected,
            s.choose_location,
            !busy,
        ) {
            self.pick_output();
        }

        ui.label(RichText::new(s.supported_formats).size(12.0).color(MUTED));
    }

    fn show_codecs(&mut self, ui: &mut egui::Ui) {
        let s = strings(self.language);
        let busy = self.runner.is_busy();
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.copy_video, |ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(s.video_codec).strong());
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
                    ui.label(RichText::new(s.audio_codec).strong());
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
                        ui.label(RichText::new(s.quality).strong());
                        egui::ComboBox::from_id_salt("quality_profile")
                            .width(195.0)
                            .selected_text(quality_label(self.quality, s))
                            .show_ui(ui, |ui| {
                                for profile in [
                                    QualityProfile::Compact,
                                    QualityProfile::Balanced,
                                    QualityProfile::High,
                                ] {
                                    ui.selectable_value(
                                        &mut self.quality,
                                        profile,
                                        quality_label(profile, s),
                                    );
                                }
                            });
                    });
                });
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(s.gpu_acceleration).strong());
                let gpu_enabled = !self.copy_video && self.video == VideoCodec::H264;
                ui.add_enabled_ui(gpu_enabled, |ui| {
                    egui::ComboBox::from_id_salt("hardware_acceleration")
                        .width(205.0)
                        .selected_text(self.hardware.label())
                        .show_ui(ui, |ui| {
                            for hardware in [
                                HardwareAcceleration::Cpu,
                                HardwareAcceleration::Nvenc,
                                HardwareAcceleration::Qsv,
                                HardwareAcceleration::Amf,
                            ] {
                                ui.selectable_value(&mut self.hardware, hardware, hardware.label());
                            }
                        });
                });
            });
            let gpu_hint = if !self.copy_video && self.video == VideoCodec::H264 {
                s.gpu_hint
            } else {
                s.gpu_disabled_hint
            };
            ui.add(egui::Label::new(RichText::new(gpu_hint).size(11.5).color(MUTED)).wrap());

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.copy_video, |ui| {
                    ui.checkbox(&mut self.limit_bitrate, s.limit_bitrate)
                        .on_hover_text(s.limit_bitrate_hint);
                });
                ui.add_space(10.0);
                ui.checkbox(&mut self.copy_video, s.copy_video)
                    .on_hover_text(s.copy_video_hint);
            });

            ui.add_space(1.0);
            if self.copy_video {
                ui.label(RichText::new(s.copy_mode_warning).size(12.0).color(ACCENT));
            } else {
                let video_hint = match self.video {
                    VideoCodec::H264 => s.video_h264_hint,
                    VideoCodec::Mpeg4 => s.video_mpeg4_hint,
                };
                let audio_hint = match self.audio {
                    AudioCodec::Mp3 => s.audio_mp3_hint,
                    AudioCodec::Pcm => s.audio_pcm_hint,
                };
                ui.label(
                    RichText::new(format!("{video_hint}  {audio_hint}"))
                        .size(12.0)
                        .color(MUTED),
                );
            }
        });
    }

    fn show_warning(&self, ui: &mut egui::Ui) {
        let s = strings(self.language);
        egui::Frame::new()
            .fill(WARN_BG)
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("AVI").strong().color(ACCENT));
                    ui.label(
                        RichText::new(s.avi_warning)
                            .size(12.0)
                            .color(Color32::from_rgb(228, 205, 160)),
                    );
                });
            });
    }

    fn show_progress(&mut self, ui: &mut egui::Ui) {
        let s = strings(self.language);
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
            bar.text(s.encoding_ellipsis).animate(busy)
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
        let s = strings(self.language);
        let busy = self.runner.is_busy();
        let can_start = !busy && self.input.is_some() && self.output.is_some();

        ui.horizontal(|ui| {
            let button = egui::Button::new(RichText::new(s.convert).strong().color(ACCENT_DARK))
                .fill(ACCENT)
                .min_size(egui::vec2(190.0, 38.0))
                .corner_radius(egui::CornerRadius::same(7));

            let start_button = ui.add_enabled(can_start, button);
            if start_button.on_hover_text(s.convert_hint).clicked() {
                self.start_conversion();
            }

            if busy {
                if ui
                    .add(
                        egui::Button::new(s.cancel)
                            .min_size(egui::vec2(110.0, 38.0))
                            .corner_radius(egui::CornerRadius::same(7)),
                    )
                    .clicked()
                {
                    self.runner.cancel();
                    self.cancelling = true;
                }
            } else if self.state == UiState::Done
                && ui
                    .add(
                        egui::Button::new(s.open_folder)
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

    fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let s = strings(self.language);
        let mut open = self.show_about;
        let mut close_requested = false;
        egui::Window::new(format!("H.264 → AVI · {}", s.about))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("H.264 → AVI")
                        .size(23.0)
                        .strong()
                        .color(Color32::from_rgb(240, 242, 245)),
                );
                ui.label(
                    RichText::new(format!("{} {}", s.version_label, env!("CARGO_PKG_VERSION")))
                        .size(12.5)
                        .color(MUTED),
                );
                ui.add_space(8.0);
                ui.label(RichText::new(s.about_description).size(13.0).color(MUTED));
                ui.add_space(8.0);
                ui.hyperlink_to("Project on GitHub", GITHUB_REPO_URL);
                ui.hyperlink_to("GitHub: @joker58", GITHUB_ACCOUNT_URL);
                ui.add_space(4.0);
                ui.label(
                    RichText::new("MIT License · FFmpeg 9.1 shared")
                        .size(11.5)
                        .color(MUTED),
                );
                ui.add_space(10.0);
                if ui.button(s.close).clicked() {
                    close_requested = true;
                }
            });
        self.show_about = open && !close_requested;
    }

    fn show_footer(&self, ui: &mut egui::Ui) {
        let s = strings(self.language);
        let log_path = self.log_path.clone();
        let last_error = self
            .error
            .as_ref()
            .map(|error| error.localized(self.language));
        ui.add_space(2.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("ez-ffmpeg · egui/eframe · Windows")
                    .size(11.0)
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(s.diagnostics)
                    .on_hover_text(s.diagnostics_hint)
                    .clicked()
                {
                    let mut text = logging::diagnostics(&log_path, last_error.as_deref());
                    text.push_str("\n--- log tail ---\n");
                    text.push_str(&logging::log_tail(&log_path));
                    ui.ctx().copy_text(text);
                    open_in_explorer(&log_path);
                }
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

        if self.smoke_test {
            if self.started.elapsed() > Duration::from_secs(2) {
                log::info!("smoke test window is ready; closing");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            // egui otherwise sleeps after the first frame without input.
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        // Drag-and-drop is convenient but must not interfere with a running job.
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

        // Shortcuts: Ctrl+Enter starts, Esc cancels.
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
            self.cancelling = true;
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .inner_margin(egui::Margin::symmetric(20, 18))
                    .fill(PANEL),
            )
            .show(ctx, |ui| {
                self.show_header(ui);
                self.refresh_texts();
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

        self.show_about_window(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Closing the window during a job means cancellation. shutdown() keeps
        // the process from hanging on FFmpeg worker threads.
        self.runner.shutdown();
    }
}

fn quality_label(profile: QualityProfile, s: &Strings) -> &'static str {
    match profile {
        QualityProfile::Compact => s.quality_compact,
        QualityProfile::Balanced => s.quality_balanced,
        QualityProfile::High => s.quality_high,
    }
}

fn progress_detail(info: &ProgressInfo, s: &Strings) -> String {
    let mut parts = Vec::new();
    match info.total {
        Some(total) => parts.push(format!(
            "{} / {}",
            format_duration(info.out_time),
            format_duration(total)
        )),
        None => parts.push(format!(
            "{} {}",
            s.processed_prefix,
            format_duration(info.out_time)
        )),
    }
    if let Some(speed) = info.speed {
        parts.push(format!("{speed:.2}×"));
    }
    if let Some(fps) = info.fps {
        parts.push(format!("{fps:.1} fps"));
    }
    parts.join("  ·  ")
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
        // explorer.exe does not open a console, so no cmd wrapper is needed.
        let _ = Command::new("explorer.exe").arg(parent).spawn();
    }
}

/// egui ships a usable default font, but Windows-native Segoe UI looks better
/// and has broad Unicode coverage.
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
    // Without this, egui follows the Windows light theme and some widgets
    // (buttons, fields, progress bar) stay light on the dark background.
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
