//! All FFmpeg work: input validation, encoder setup, job startup, progress and
//! cancellation.
//!
//! There is no `unsafe` code here: `ez-ffmpeg` owns the FFmpeg C API. We only use
//! safe types such as `FfmpegContext`, `FfmpegScheduler`, `Output` and
//! `ProgressHandle`.
//!
//! Execution flow:
//!   1. The UI calls [`ConversionRunner::start`] (fast, non-blocking).
//!   2. `tokio::task::spawn_blocking` runs [`run_job`] on a separate Tokio
//!      blocking-pool thread.
//!   3. `run_job` samples `ProgressHandle::snapshot()` about once per 100 ms and
//!      sends [`Event::Progress`] to the UI through `std::sync::mpsc`.
//!   4. When Cancel is pressed, the UI sets an `AtomicBool`; the loop observes
//!      it, calls `scheduler.abort()` and removes the incomplete temporary file.

use std::ffi::OsStr;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use ez_ffmpeg::codec::get_encoders;
use ez_ffmpeg::container_info::get_duration_us;
use ez_ffmpeg::stream_info::{StreamInfo, find_audio_stream_info, find_video_stream_info};
use ez_ffmpeg::{FfmpegContext, FfmpegScheduler, Output};
use tokio::runtime::Runtime;

use crate::error::AppError;

/// Supported input containers. H.264 is usually stored in MP4/MKV/MOV, but raw
/// .h264 and .ts files are accepted as well.
pub const SUPPORTED_INPUT_EXTENSIONS: &[&str] =
    &["mp4", "mkv", "mov", "m4v", "h264", "264", "ts", "m2ts"];

/// Video codec of the output AVI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoCodec {
    /// H.264 (libx264) with the `H264` FourCC. The default choice.
    #[default]
    H264,
    /// MPEG-4 Part 2 (mpeg4) with the `XVID` FourCC. A fallback for older
    /// players that handle H.264 in AVI poorly.
    Mpeg4,
}

impl VideoCodec {
    pub fn label(self) -> &'static str {
        match self {
            Self::H264 => "H.264 (libx264)",
            Self::Mpeg4 => "MPEG-4 Part 2 (mpeg4)",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::H264 => {
                "Best quality. AVI needs the H264 FourCC; some older players may not open the file."
            }
            Self::Mpeg4 => {
                "Maximum compatibility with older AVI players, at the cost of quality/compression."
            }
        }
    }

    fn encoder(self, hardware: HardwareAcceleration) -> &'static str {
        match self {
            Self::H264 => hardware.encoder_name().unwrap_or("libx264"),
            Self::Mpeg4 => "mpeg4",
        }
    }

    fn avi_tag(self) -> &'static str {
        match self {
            Self::H264 => "H264",
            Self::Mpeg4 => "XVID",
        }
    }
}

/// Optional hardware H.264 encoder. CPU (libx264) is the default because it is
/// always available and behaves consistently on every Windows machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HardwareAcceleration {
    /// Software encoding with libx264.
    #[default]
    Cpu,
    /// NVIDIA NVENC (`h264_nvenc`).
    Nvenc,
    /// Intel Quick Sync Video (`h264_qsv`).
    Qsv,
    /// AMD AMF (`h264_amf`).
    Amf,
}

impl HardwareAcceleration {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU (software)",
            Self::Nvenc => "NVIDIA NVENC",
            Self::Qsv => "Intel Quick Sync",
            Self::Amf => "AMD AMF",
        }
    }

    pub fn encoder_name(self) -> Option<&'static str> {
        match self {
            Self::Cpu => None,
            Self::Nvenc => Some("h264_nvenc"),
            Self::Qsv => Some("h264_qsv"),
            Self::Amf => Some("h264_amf"),
        }
    }

    pub fn is_gpu(self) -> bool {
        self != Self::Cpu
    }
}

/// Audio codec of the output AVI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioCodec {
    /// MP3 (libmp3lame) — compact and familiar for AVI.
    #[default]
    Mp3,
    /// PCM signed 16-bit little-endian — lossless, but a much larger file.
    Pcm,
}

impl AudioCodec {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3 (libmp3lame)",
            Self::Pcm => "PCM 16-bit",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Mp3 => "192 kbps stereo, 48 kHz.",
            Self::Pcm => "Lossless stereo, 48 kHz. The AVI will be several times larger.",
        }
    }

    fn encoder(self) -> &'static str {
        match self {
            Self::Mp3 => "libmp3lame",
            Self::Pcm => "pcm_s16le",
        }
    }
}

/// Quality profile for H.264 re-encoding.
///
/// MPEG-4 Part 2 does not use CRF, so profiles map to `q:v` (6 / 4 / 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QualityProfile {
    /// Smaller files with more visible compression artifacts.
    Compact,
    /// A reasonable trade-off; used by default.
    #[default]
    Balanced,
    /// Maximum quality; the output may be much larger than the source.
    High,
}

impl QualityProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact (CRF 26)",
            Self::Balanced => "Balanced (CRF 23)",
            Self::High => "High quality (CRF 20)",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Compact => "CRF 26 — smallest files, some compression artifacts are possible.",
            Self::Balanced => "CRF 23 — a balance between size and quality.",
            Self::High => "CRF 20 — high quality; the output may grow substantially.",
        }
    }

    fn crf(self) -> &'static str {
        match self {
            Self::Compact => "26",
            Self::Balanced => "23",
            Self::High => "20",
        }
    }

    fn mpeg4_qscale(self) -> i32 {
        match self {
            Self::Compact => 6,
            Self::Balanced => 4,
            Self::High => 3,
        }
    }

    fn nvenc_preset(self) -> &'static str {
        match self {
            Self::Compact => "p2",
            Self::Balanced => "p4",
            Self::High => "p6",
        }
    }

    fn qsv_preset(self) -> &'static str {
        match self {
            Self::Compact => "fast",
            Self::Balanced => "medium",
            Self::High => "slow",
        }
    }

    fn amf_quality(self) -> &'static str {
        match self {
            Self::Compact => "speed",
            Self::Balanced => "balanced",
            Self::High => "quality",
        }
    }
}

/// One conversion job. Paths stay `PathBuf` rather than strings so Windows
/// Unicode paths, spaces and long names survive intact.
#[derive(Debug, Clone)]
pub struct Job {
    pub input: PathBuf,
    pub output: PathBuf,
    pub video: VideoCodec,
    pub audio: AudioCodec,
    pub quality: QualityProfile,
    /// Hardware H.264 encoder. Ignored for MPEG-4 and stream-copy mode.
    pub hardware: HardwareAcceleration,
    /// Do not let the video bitrate exceed the source bitrate by more than 10%.
    pub limit_bitrate: bool,
    /// Do not re-encode video; only change the container and audio.
    pub copy_video: bool,
}

/// Current pipeline stage. The UI maps it to a human-readable label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Analyzing,
    Encoding,
    Finalizing,
}

/// A safe progress snapshot for the UI (no FFmpeg pointers).
#[derive(Debug, Clone)]
pub struct ProgressInfo {
    /// `None` when the container duration is unknown (VFR or a broken index).
    pub percent: Option<f32>,
    pub out_time: Duration,
    pub total: Option<Duration>,
    /// Encoding speed in media seconds per wall-clock second (`speed=` in FFmpeg).
    pub speed: Option<f32>,
    pub fps: Option<f32>,
}

/// Events sent by the background job.
#[derive(Debug)]
pub enum Event {
    Stage(Stage),
    Progress(ProgressInfo),
    Finished { output: PathBuf, elapsed: Duration },
    Failed(AppError),
    Cancelled,
}

impl Event {
    fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Finished { .. } | Self::Failed(_) | Self::Cancelled
        )
    }
}

/// Result of a successful conversion.
struct JobSummary {
    output: PathBuf,
    elapsed: Duration,
}

/// Owns the Tokio runtime and the event channel.
///
/// Lives on the UI thread. The runtime is only an executor for `spawn_blocking`,
/// so the UI stays responsive.
pub struct ConversionRunner {
    runtime: Option<Runtime>,
    receiver: Option<Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    busy: bool,
}

impl ConversionRunner {
    pub fn new() -> Result<Self, AppError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("avi-converter-rt")
            .enable_all()
            .build()
            .map_err(|e| AppError::Internal(format!("could not create the Tokio runtime: {e}")))?;

        Ok(Self {
            runtime: Some(runtime),
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
            busy: false,
        })
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Starts a job. Returns immediately after submitting it to Tokio, so egui
    /// keeps repainting.
    pub fn start(&mut self, job: Job) -> Result<(), AppError> {
        if self.busy {
            return Err(AppError::Internal(
                "a previous conversion is still running".to_owned(),
            ));
        }

        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| AppError::Internal("the Tokio runtime is already stopped".to_owned()))?;

        // A fresh channel per job so stale events cannot leak into the UI.
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.cancel.store(false, Ordering::SeqCst);
        self.busy = true;

        let cancel = Arc::clone(&self.cancel);
        let handle = runtime.handle().clone();

        handle.spawn(async move {
            let blocking_tx = tx.clone();
            let joined = tokio::task::spawn_blocking(move || {
                // A panic in the FFmpeg wrapper or our code must not leave the
                // UI stuck in a permanent "Converting..." state.
                let result = catch_unwind(AssertUnwindSafe(|| run_job(job, blocking_tx, cancel)));
                match result {
                    Ok(value) => value,
                    Err(_) => Err(AppError::Internal("the worker thread panicked".to_owned())),
                }
            })
            .await;

            let event = match joined {
                Ok(Ok(summary)) => Event::Finished {
                    output: summary.output,
                    elapsed: summary.elapsed,
                },
                Ok(Err(error)) if error.is_cancelled() => Event::Cancelled,
                Ok(Err(error)) => Event::Failed(error),
                Err(join_error) => Event::Failed(AppError::Internal(format!(
                    "the background thread failed: {join_error}"
                ))),
            };
            // If the UI is already gone, send() simply returns Err; ignore it.
            let _ = tx.send(event);
        });

        Ok(())
    }

    /// Drains all pending events. Called once per UI frame.
    pub fn poll(&mut self) -> Vec<Event> {
        let Some(receiver) = self.receiver.as_ref() else {
            return Vec::new();
        };

        let mut events = Vec::new();
        let mut disconnected = false;
        loop {
            match receiver.try_recv() {
                Ok(event) => {
                    if event.is_terminal() {
                        self.busy = false;
                    }
                    events.push(event);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if disconnected {
            if self.busy {
                self.busy = false;
                events.push(Event::Failed(AppError::Internal(
                    "the background thread stopped without a result".to_owned(),
                )));
            }
            self.receiver = None;
        }

        events
    }

    /// Soft cancel: the background loop observes the flag within ~100 ms.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Stops the runtime when the application exits. It does not wait forever:
    /// FFmpeg threads get a chance to finish, but closing the window must not
    /// hang on a stuck codec.
    pub fn shutdown(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.busy = false;
        self.receiver = None;
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_secs(3));
        }
    }
}

impl Drop for ConversionRunner {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The actual conversion. Runs on a blocking thread.
fn run_job(job: Job, tx: Sender<Event>, cancel: Arc<AtomicBool>) -> Result<JobSummary, AppError> {
    let started = Instant::now();
    send_stage(&tx, Stage::Analyzing);

    validate_job(&job)?;
    check_cancelled(&cancel)?;

    let input = path_to_utf8(&job.input)?;

    // Make sure FFmpeg actually sees a video stream. This also gives us the
    // duration for the progress bar. Probe errors become readable messages
    // instead of "FFmpeg error -1".
    let video_info = find_video_stream_info(input.clone()).map_err(|e| AppError::Ffmpeg {
        stage: "input analysis",
        details: e.to_string(),
    })?;
    let (source_codec, source_video_bitrate) = match video_info.as_ref() {
        Some(StreamInfo::Video {
            codec_name,
            bit_rate,
            ..
        }) => (codec_name.clone(), *bit_rate),
        _ => return Err(AppError::NoVideoStream(job.input.clone())),
    };

    if job.copy_video && !matches!(source_codec.as_str(), "h264" | "mpeg4") {
        return Err(AppError::CopyUnsupported {
            codec: source_codec,
        });
    }

    let has_audio = find_audio_stream_info(input.clone())
        .map_err(|e| AppError::Ffmpeg {
            stage: "audio stream lookup",
            details: e.to_string(),
        })?
        .is_some();

    let duration_us = get_duration_us(input.clone()).unwrap_or(0);
    let total = (duration_us > 0).then(|| Duration::from_micros(duration_us as u64));

    // Hardware acceleration applies only to H.264 re-encoding. MPEG-4 Part 2
    // and stream copy always use the software path.
    let hardware = if job.video == VideoCodec::H264 && !job.copy_video {
        job.hardware
    } else {
        HardwareAcceleration::Cpu
    };

    // Check encoders up front so the error is clear instead of a bare
    // "Unknown encoder 'libx264'" from libavcodec. Copy mode needs no video
    // encoder at all.
    if !job.copy_video {
        ensure_encoder(job.video.encoder(hardware))?;
    }
    if has_audio {
        ensure_encoder(job.audio.encoder())?;
    }

    // Source-based limit: maxrate = source video bitrate × 1.1. If the
    // container does not expose a bitrate, estimate it from the file size and
    // duration, subtracting an approximate audio bitrate.
    let maxrate_bps = if job.limit_bitrate && !job.copy_video {
        source_video_maxrate_bps(source_video_bitrate, &job.input, duration_us, has_audio)
    } else {
        None
    };

    check_cancelled(&cancel)?;

    // Write to a hidden temporary file next to the destination rather than
    // directly to the chosen path. An existing AVI survives a failed or
    // cancelled encode.
    let temp_output = temp_output_path(&job.output);
    if temp_output.exists() {
        fs::remove_file(&temp_output).map_err(|e| AppError::Io {
            action: "could not remove the old temporary file",
            path: temp_output.clone(),
            source: e,
        })?;
    }
    let temp_output_str = path_to_utf8(&temp_output)?;

    // Force the AVI container: the temporary file's .part extension must not
    // influence muxer selection.
    let mut output_cfg = Output::from(temp_output_str).set_format("avi");

    if job.copy_video {
        // Video is packet-copied without decoding or encoding. H.264 in
        // MP4/MKV/MOV is stored in AVCC form, while AVI expects Annex B, so the
        // h264_mp4toannexb bitstream filter is required.
        let copy_tag = if source_codec == "h264" {
            "H264"
        } else {
            "XVID"
        };
        output_cfg = output_cfg
            .add_stream_map_with_copy("0:v:0")
            .set_video_codec_tag(copy_tag);

        if source_codec == "h264" && needs_h264_annexb(&job.input) {
            output_cfg = output_cfg.set_video_bsf("h264_mp4toannexb");
        }
    } else {
        // Hardware encoders need NV12 input; software encoding uses the
        // broadly compatible yuv420p path.
        let pixel_format = if hardware.is_gpu() { "nv12" } else { "yuv420p" };
        output_cfg = output_cfg
            .set_video_codec(job.video.encoder(hardware))
            .set_video_codec_tag(job.video.avi_tag())
            .set_pix_fmt(pixel_format)
            // Video plus the first audio stream, if present. Subtitles and
            // extra tracks are not carried into AVI.
            .add_stream_map("0:v:0");

        // Encoder presets differ by codec and hardware vendor.
        output_cfg = match job.video {
            VideoCodec::H264 => configure_h264_encoder(output_cfg, job.quality, hardware),
            VideoCodec::Mpeg4 => output_cfg.set_video_qscale(job.quality.mpeg4_qscale()),
        };

        if let Some(maxrate_bps) = maxrate_bps {
            output_cfg = output_cfg
                .set_video_codec_opt("maxrate", maxrate_bps.to_string())
                .set_video_codec_opt("bufsize", maxrate_bps.saturating_mul(2).to_string());
        }
    }

    if has_audio {
        output_cfg = output_cfg
            .add_stream_map("0:a:0")
            .set_audio_codec(job.audio.encoder())
            .set_audio_sample_rate(48_000)
            .set_audio_channels(2);
    }

    if has_audio && job.audio == AudioCodec::Mp3 {
        output_cfg = output_cfg.set_audio_bitrate("192k");
    }

    send_stage(&tx, Stage::Encoding);

    let context = FfmpegContext::builder()
        .input(input)
        .output(output_cfg)
        .build()
        .map_err(|e| AppError::Ffmpeg {
            stage: "encoder setup",
            details: e.to_string(),
        })?;

    let scheduler = FfmpegScheduler::new(context)
        .start()
        .map_err(|e| AppError::Ffmpeg {
            stage: "encoder start",
            details: e.to_string(),
        })?;

    let progress_handle = scheduler.progress_handle();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    // Wait for completion without blocking in wait(); otherwise cancellation
    // would be impossible.
    while !progress_handle.is_ended() {
        if cancel.load(Ordering::SeqCst) {
            // abort() stops workers without trying to finalize the AVI index.
            scheduler.abort();
            remove_temp(&temp_output);
            return Err(AppError::Cancelled);
        }

        if last_emit.elapsed() >= Duration::from_millis(100) {
            let snapshot = progress_handle.snapshot();
            if let Some(out) = snapshot.outputs().first() {
                let out_time = out
                    .out_time_us()
                    .filter(|value| *value > 0)
                    .map(|value| Duration::from_micros(value as u64))
                    .unwrap_or_default();
                let percent = total
                    .and_then(|total| out.percent_of(total.as_micros() as i64))
                    .map(|value| value as f32);
                let _ = tx.send(Event::Progress(ProgressInfo {
                    percent,
                    out_time,
                    total,
                    speed: out.speed().map(|value| value as f32),
                    fps: out.fps().map(|value| value as f32),
                }));
            }
            last_emit = Instant::now();
        }

        thread::sleep(Duration::from_millis(100));
    }

    // Workers have finished; wait() returns almost immediately and reports any
    // recorded error.
    scheduler.wait().map_err(|e| AppError::Ffmpeg {
        stage: "encoding",
        details: e.to_string(),
    })?;

    if cancel.load(Ordering::SeqCst) {
        remove_temp(&temp_output);
        return Err(AppError::Cancelled);
    }

    let metadata = fs::metadata(&temp_output).map_err(|e| AppError::Io {
        action: "could not verify the output",
        path: temp_output.clone(),
        source: e,
    })?;
    if metadata.len() == 0 {
        remove_temp(&temp_output);
        return Err(AppError::Internal(
            "FFmpeg produced an empty output file".to_owned(),
        ));
    }

    send_stage(&tx, Stage::Finalizing);
    // Atomically rename temp -> destination within the same directory.
    finalize_output(&temp_output, &job.output)?;

    Ok(JobSummary {
        output: job.output,
        elapsed: started.elapsed(),
    })
}

/// Checks that do not require opening the media file.
fn validate_job(job: &Job) -> Result<(), AppError> {
    let metadata = fs::metadata(&job.input).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::InputNotFound(job.input.clone())
        } else {
            AppError::InputRead {
                path: job.input.clone(),
                source: e,
            }
        }
    })?;
    if !metadata.is_file() {
        return Err(AppError::InputRead {
            path: job.input.clone(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a regular file"),
        });
    }

    let extension = job
        .input
        .extension()
        .and_then(OsStr::to_str)
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if !SUPPORTED_INPUT_EXTENSIONS.contains(&extension.as_str()) {
        return Err(AppError::UnsupportedInputExtension {
            path: job.input.clone(),
            supported: "MP4, MKV, MOV, M4V, H.264, TS, M2TS",
        });
    }

    let output_ext = job
        .output
        .extension()
        .and_then(OsStr::to_str)
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if output_ext != "avi" {
        return Err(AppError::OutputMustBeAvi(job.output.clone()));
    }

    if let Some(parent) = job.output.parent()
        && !parent.as_os_str().is_empty()
        && !parent.is_dir()
    {
        return Err(AppError::OutputDirectoryMissing(parent.to_path_buf()));
    }

    if paths_refer_to_same_file(&job.input, &job.output) {
        return Err(AppError::SameInputOutput(job.input.clone()));
    }

    Ok(())
}

/// Compare canonical paths so `Movie.mp4` and `./movie.mp4` are not treated as
/// different files. If canonicalization fails (the output does not exist yet),
/// compare absolute paths instead.
fn paths_refer_to_same_file(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    let left_canon = fs::canonicalize(left).ok();
    let right_canon = fs::canonicalize(right).ok();
    match (left_canon, right_canon) {
        (Some(left), Some(right)) => left == right,
        _ => {
            // The output does not exist yet; compare absolute paths.
            let cwd = std::env::current_dir().unwrap_or_default();
            absolutize(left, &cwd) == absolutize(right, &cwd)
        }
    }
}

fn absolutize(path: &Path, cwd: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

/// Applies the quality preset for a software or hardware H.264 encoder.
///
/// Hardware encoders do not use libx264's `crf` option. Each vendor has its own
/// constant-quality control: NVENC `cq`, QSV `global_quality`, AMF `qp_*`.
fn configure_h264_encoder(
    output: Output,
    quality: QualityProfile,
    hardware: HardwareAcceleration,
) -> Output {
    match hardware {
        HardwareAcceleration::Cpu => output
            .set_video_codec_opt("preset", "medium")
            .set_video_codec_opt("crf", quality.crf())
            // Not every old player handles B-frames in AVI. Disable them for
            // compatibility; the file grows only slightly.
            .set_video_codec_opt("bf", "0"),
        HardwareAcceleration::Nvenc => output
            .set_video_codec_opt("preset", quality.nvenc_preset())
            .set_video_codec_opt("rc", "vbr")
            .set_video_codec_opt("cq", quality.crf())
            // CQ mode needs an explicit zero target bitrate.
            .set_video_bitrate("0")
            .set_video_codec_opt("bf", "0"),
        HardwareAcceleration::Qsv => output
            .set_video_codec_opt("preset", quality.qsv_preset())
            .set_video_codec_opt("global_quality", quality.crf())
            .set_video_codec_opt("bf", "0"),
        HardwareAcceleration::Amf => output
            .set_video_codec_opt("quality", quality.amf_quality())
            .set_video_codec_opt("rc", "cqp")
            .set_video_codec_opt("qp_i", quality.crf())
            .set_video_codec_opt("qp_p", quality.crf())
            .set_video_codec_opt("bf", "0"),
    }
}

fn ensure_encoder(name: &'static str) -> Result<(), AppError> {
    let available = get_encoders()
        .iter()
        .any(|codec| codec.codec_name.eq_ignore_ascii_case(name));
    if available {
        Ok(())
    } else {
        Err(AppError::EncoderUnavailable(name))
    }
}

/// Computes the video `maxrate`: source video bitrate × 1.1.
///
/// If the container reports no video bitrate (common in MKV), estimate it from
/// the file size, duration and an approximate audio bitrate.
fn source_video_maxrate_bps(
    reported_video_bitrate: i64,
    input: &Path,
    duration_us: i64,
    has_audio: bool,
) -> Option<i64> {
    let video_bps = if reported_video_bitrate > 0 {
        reported_video_bitrate as f64
    } else {
        if duration_us <= 0 {
            return None;
        }
        let duration_s = duration_us as f64 / 1_000_000.0;
        if duration_s <= 0.0 {
            return None;
        }
        let bytes = fs::metadata(input).ok()?.len() as f64;
        let total_bps = bytes * 8.0 / duration_s;
        let estimated_audio_bps = if has_audio { 192_000.0 } else { 0.0 };
        // Keep the estimate from collapsing on a very short file.
        (total_bps - estimated_audio_bps).max(total_bps * 0.75)
    };

    if video_bps <= 0.0 {
        return None;
    }

    // The lower bound protects against broken metadata; the upper bound
    // protects against overflow from an absurd container bitrate.
    Some((video_bps * 1.1).clamp(250_000.0, 200_000_000.0) as i64)
}

/// H.264 in MP4/MKV/MOV is usually AVCC (length-prefixed NAL units), while AVI
/// expects Annex B. TS and raw .h264 need no filter.
fn needs_h264_annexb(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .map(|value| value.to_ascii_lowercase());
    matches!(extension.as_deref(), Some("mp4" | "mov" | "m4v" | "mkv"))
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), AppError> {
    if cancel.load(Ordering::SeqCst) {
        Err(AppError::Cancelled)
    } else {
        Ok(())
    }
}

fn send_stage(tx: &Sender<Event>, stage: Stage) {
    let _ = tx.send(Event::Stage(stage));
}

/// Hidden temporary file in the destination directory. `set_format("avi")`
/// still forces FFmpeg to use the AVI muxer.
fn temp_output_path(output: &Path) -> PathBuf {
    let file_name = output
        .file_name()
        .map(|value| value.to_string_lossy())
        .unwrap_or_else(|| "output.avi".into());
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".{file_name}.{}.part", std::process::id()))
}

/// On Windows `fs::rename` does not overwrite an existing file. Try rename
/// first, and on conflict remove the old result only after the new temporary
/// file has been completed.
fn finalize_output(temp: &Path, destination: &Path) -> Result<(), AppError> {
    match fs::rename(temp, destination) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            if destination.exists() {
                fs::remove_file(destination).map_err(|e| AppError::Io {
                    action: "could not overwrite the existing file",
                    path: destination.to_path_buf(),
                    source: e,
                })?;
                fs::rename(temp, destination).map_err(|e| AppError::Io {
                    action: "could not rename the completed file",
                    path: destination.to_path_buf(),
                    source: e,
                })
            } else {
                Err(AppError::Io {
                    action: "could not rename the completed file",
                    path: destination.to_path_buf(),
                    source: rename_error,
                })
            }
        }
    }
}

fn remove_temp(path: &Path) {
    // Do not surface a temporary-file removal error: it must not hide the
    // original conversion error.
    let _ = fs::remove_file(path);
}

fn path_to_utf8(path: &Path) -> Result<String, AppError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::NonUtf8Path(path.to_path_buf()))
}
