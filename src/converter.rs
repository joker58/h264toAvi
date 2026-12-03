//! Вся работа с FFmpeg: проверка входа, настройка энкодеров, запуск задачи,
//! прогресс и отмена.
//!
//! Важно: здесь нет ни одной строки `unsafe` — всем C-API FFmpeg управляет
//! `ez-ffmpeg`. Мы работаем только с безопасными типами `FfmpegContext`,
//! `FfmpegScheduler`, `Output`, `ProgressHandle`.
//!
//! Поток выполнения:
//!   1. UI вызывает [`ConversionRunner::start`] (быстро, без блокировки).
//!   2. `tokio::task::spawn_blocking` запускает [`run_job`] в отдельном потоке
//!      блокирующего пула Tokio.
//!   3. `run_job` раз в ~100 мс снимает `ProgressHandle::snapshot()` и шлёт
//!      [`Event::Progress`] в UI через `std::sync::mpsc`.
//!   4. При нажатии «Отмена» UI выставляет `AtomicBool`; цикл замечает флаг,
//!      вызывает `scheduler.abort()` и удаляет недописанный временный файл.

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

/// Поддерживаемые входные контейнеры. H.264 обычно лежит в MP4/MKV/MOV,
/// но иногда встречается в «сыром» .h264 или .ts — их тоже принимаем.
pub const SUPPORTED_INPUT_EXTENSIONS: &[&str] =
    &["mp4", "mkv", "mov", "m4v", "h264", "264", "ts", "m2ts"];

/// Видеокодек выходного AVI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoCodec {
    /// H.264 (libx264) + FourCC `H264`. Основной вариант.
    #[default]
    H264,
    /// MPEG-4 Part 2 (mpeg4) + FourCC `XVID`. Запасной вариант для старых
    /// плееров, которые плохо понимают H.264 внутри AVI.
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
                "Лучшее качество. В AVI требует FourCC H264; часть старых плееров может не открыть файл."
            }
            Self::Mpeg4 => {
                "Максимальная совместимость со старыми AVI-плеерами, но качество/сжатие хуже."
            }
        }
    }

    fn encoder(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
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

/// Аудиокодек выходного AVI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioCodec {
    /// MP3 (libmp3lame) — привычный для AVI и компактный вариант.
    #[default]
    Mp3,
    /// PCM signed 16-bit little-endian — без потерь, но файл заметно больше.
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
            Self::Mp3 => "Битрейт 192 кбит/с, стерео 48 кГц.",
            Self::Pcm => "Без потерь, стерео 48 кГц. AVI будет в несколько раз больше.",
        }
    }

    fn encoder(self) -> &'static str {
        match self {
            Self::Mp3 => "libmp3lame",
            Self::Pcm => "pcm_s16le",
        }
    }
}

/// Профиль качества для перекодирования H.264.
///
/// Для MPEG-4 Part 2 CRF не применяется, поэтому профили отображаются
/// в `q:v` (6 / 4 / 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QualityProfile {
    /// Меньше файл, заметнее компрессионные артефакты.
    Compact,
    /// Разумный компромисс; используется по умолчанию.
    #[default]
    Balanced,
    /// Максимальное качество; файл может быть значительно больше исходника.
    High,
}

impl QualityProfile {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Компактно (CRF 26)",
            Self::Balanced => "Баланс (CRF 23)",
            Self::High => "Высокое качество (CRF 20)",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Compact => "CRF 26 — минимальный размер, возможны артефакты.",
            Self::Balanced => "CRF 23 — баланс размера и качества.",
            Self::High => "CRF 20 — высокое качество, файл может вырасти.",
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
}

/// Параметры одного задания. Все пути — `PathBuf`, а не строки: так мы не
/// теряем кириллицу, пробелы и длинные имена на Windows.
#[derive(Debug, Clone)]
pub struct Job {
    pub input: PathBuf,
    pub output: PathBuf,
    pub video: VideoCodec,
    pub audio: AudioCodec,
    pub quality: QualityProfile,
    /// Не давать видеобитрейту превысить битрейт исходника более чем на 10 %.
    pub limit_bitrate: bool,
    /// Не перекодировать видео, только сменить контейнер и аудио.
    pub copy_video: bool,
}

/// Этап, который сейчас выполняется. UI переводит его в русский текст.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Analyzing,
    Encoding,
    Finalizing,
}

/// Снимок прогресса, безопасный для передачи в UI (без указателей FFmpeg).
#[derive(Debug, Clone)]
pub struct ProgressInfo {
    /// `None`, если длительность контейнера неизвестна (VFR/битый индекс).
    pub percent: Option<f32>,
    pub out_time: Duration,
    pub total: Option<Duration>,
    /// Скорость кодирования в «медиасекундах за секунду» (как `speed=` FFmpeg).
    pub speed: Option<f32>,
    pub fps: Option<f32>,
}

/// События фоновой задачи.
#[derive(Debug)]
pub enum Event {
    Stage(Stage),
    Progress(ProgressInfo),
    Finished { output: PathBuf, elapsed: Duration },
    Failed(String),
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

/// Итог успешной конвертации.
struct JobSummary {
    output: PathBuf,
    elapsed: Duration,
}

/// Владелец Tokio-рантайма и канала событий.
///
/// Живёт в UI-потоке. Сам рантайм нужен только как исполнитель
/// `spawn_blocking`; UI при этом не блокируется.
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
            .map_err(|e| AppError::Internal(format!("не удалось создать Tokio runtime: {e}")))?;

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

    /// Запускает задание. Возвращает управление сразу после постановки задачи
    /// в Tokio, поэтому egui продолжает перерисовываться.
    pub fn start(&mut self, job: Job) -> Result<(), AppError> {
        if self.busy {
            return Err(AppError::Internal(
                "предыдущая конвертация ещё выполняется".to_owned(),
            ));
        }

        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| AppError::Internal("Tokio runtime уже остановлен".to_owned()))?;

        // Новый канал на каждое задание: старые события не «протекут» в UI.
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.cancel.store(false, Ordering::SeqCst);
        self.busy = true;

        let cancel = Arc::clone(&self.cancel);
        let handle = runtime.handle().clone();

        handle.spawn(async move {
            let blocking_tx = tx.clone();
            let joined = tokio::task::spawn_blocking(move || {
                // Паника внутри FFmpeg-обёртки или нашего кода не должна
                // оставить UI в вечном состоянии «Конвертация...».
                let result = catch_unwind(AssertUnwindSafe(|| run_job(job, blocking_tx, cancel)));
                match result {
                    Ok(value) => value,
                    Err(_) => Err(AppError::Internal(
                        "рабочий поток завершился с паникой".to_owned(),
                    )),
                }
            })
            .await;

            let event = match joined {
                Ok(Ok(summary)) => Event::Finished {
                    output: summary.output,
                    elapsed: summary.elapsed,
                },
                Ok(Err(error)) if error.is_cancelled() => Event::Cancelled,
                Ok(Err(error)) => Event::Failed(error.to_string()),
                Err(join_error) => {
                    Event::Failed(format!("фоновый поток завершился с ошибкой: {join_error}"))
                }
            };
            // Если UI уже закрыт, отправка просто вернёт Err — игнорируем.
            let _ = tx.send(event);
        });

        Ok(())
    }

    /// Забирает все накопившиеся события. Вызывается каждый кадр UI.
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
                events.push(Event::Failed(
                    "фоновый поток неожиданно завершился без результата".to_owned(),
                ));
            }
            self.receiver = None;
        }

        events
    }

    /// Мягкая отмена: фоновый цикл увидит флаг максимум через ~100 мс.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Останавливает рантайм при выходе из приложения. Не ждём бесконечно:
    /// FFmpeg-потоки должны получить шанс завершиться, но закрытие окна не
    /// должно «висеть» из-за зависшего кодека.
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

/// Непосредственно конвертация. Выполняется в блокирующем потоке.
fn run_job(job: Job, tx: Sender<Event>, cancel: Arc<AtomicBool>) -> Result<JobSummary, AppError> {
    let started = Instant::now();
    send_stage(&tx, Stage::Analyzing);

    validate_job(&job)?;
    check_cancelled(&cancel)?;

    let input = path_to_utf8(&job.input)?;

    // Проверяем, что FFmpeg действительно видит видеодорожку. Заодно
    // получаем длительность для прогресс-бара. Ошибки probe превращаем в
    // понятное сообщение, а не в «FFmpeg error -1».
    let video_info = find_video_stream_info(input.clone()).map_err(|e| AppError::Ffmpeg {
        stage: "анализ входного файла",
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
            stage: "поиск аудиодорожки",
            details: e.to_string(),
        })?
        .is_some();

    let duration_us = get_duration_us(input.clone()).unwrap_or(0);
    let total = (duration_us > 0).then(|| Duration::from_micros(duration_us as u64));

    // Проверяем энкодеры заранее, чтобы ошибка была внятной, а не
    // «Unknown encoder 'libx264'» из недр libavcodec. В режиме copy
    // видеокодер не нужен вовсе.
    if !job.copy_video {
        ensure_encoder(job.video.encoder())?;
    }
    if has_audio {
        ensure_encoder(job.audio.encoder())?;
    }

    // Ограничение по исходнику: maxrate = видеобитрейт источника × 1,1.
    // Если контейнер не сообщает битрейт, оцениваем его по размеру файла
    // и длительности, вычитая примерный битрейт аудио.
    let maxrate_bps = if job.limit_bitrate && !job.copy_video {
        source_video_maxrate_bps(source_video_bitrate, &job.input, duration_us, has_audio)
    } else {
        None
    };

    check_cancelled(&cancel)?;

    // Пишем не сразу в выбранный файл, а в скрытый временный файл рядом.
    // Так существующий AVI не пострадает, если кодирование упадёт/отменится.
    let temp_output = temp_output_path(&job.output);
    if temp_output.exists() {
        fs::remove_file(&temp_output).map_err(|e| AppError::Io {
            action: "не удалось удалить старый временный файл",
            path: temp_output.clone(),
            source: e,
        })?;
    }
    let temp_output_str = path_to_utf8(&temp_output)?;

    // Явно задаём контейнер AVI: расширение временного файла (.part) не
    // должно влиять на выбор муксера.
    let mut output_cfg = Output::from(temp_output_str).set_format("avi");

    if job.copy_video {
        // Видео копируется пакетами, без декодирования и кодирования.
        // H.264 из MP4/MKV/MOV хранится в AVCC-формате, а AVI ожидает
        // Annex B — поэтому нужен bitstream-фильтр h264_mp4toannexb.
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
        output_cfg = output_cfg
            .set_video_codec(job.video.encoder())
            .set_video_codec_tag(job.video.avi_tag())
            .set_pix_fmt("yuv420p")
            // Только видео и (при наличии) первая аудиодорожка. Субтитры и
            // дополнительные дорожки в AVI не переносим.
            .add_stream_map("0:v:0");

        // Пресеты подбираем под кодек.
        output_cfg = match job.video {
            VideoCodec::H264 => output_cfg
                .set_video_codec_opt("preset", "medium")
                .set_video_codec_opt("crf", job.quality.crf())
                // B-кадры в AVI поддерживаются не всеми старыми плеерами.
                // Отключаем их ради совместимости (файл чуть больше).
                .set_video_codec_opt("bf", "0"),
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
            stage: "подготовка кодировщика",
            details: e.to_string(),
        })?;

    let scheduler = FfmpegScheduler::new(context)
        .start()
        .map_err(|e| AppError::Ffmpeg {
            stage: "запуск кодирования",
            details: e.to_string(),
        })?;

    let progress_handle = scheduler.progress_handle();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    // Ждём завершения, но не блокируемся в wait() — иначе нельзя отменить.
    while !progress_handle.is_ended() {
        if cancel.load(Ordering::SeqCst) {
            // abort() останавливает воркеры и не пытается дописать индекс AVI.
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

    // Потоки завершились; wait() здесь возвращается практически мгновенно и
    // отдаёт накопленную ошибку, если она была.
    scheduler.wait().map_err(|e| AppError::Ffmpeg {
        stage: "кодирование",
        details: e.to_string(),
    })?;

    if cancel.load(Ordering::SeqCst) {
        remove_temp(&temp_output);
        return Err(AppError::Cancelled);
    }

    let metadata = fs::metadata(&temp_output).map_err(|e| AppError::Io {
        action: "не удалось проверить результат",
        path: temp_output.clone(),
        source: e,
    })?;
    if metadata.len() == 0 {
        remove_temp(&temp_output);
        return Err(AppError::Internal(
            "FFmpeg создал пустой выходной файл".to_owned(),
        ));
    }

    send_stage(&tx, Stage::Finalizing);
    // Атомарно переименовываем temp -> выбранный путь (в пределах одной папки).
    finalize_output(&temp_output, &job.output)?;

    Ok(JobSummary {
        output: job.output,
        elapsed: started.elapsed(),
    })
}

/// Проверки, которые не требуют открытия файла.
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
            source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "это не обычный файл"),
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

/// Сравниваем канонизированные пути, чтобы `Movie.mp4` и `./movie.mp4`
/// не считались разными файлами. Если канонизация не удалась (например,
/// выходного файла ещё нет), сравниваем абсолютные пути.
fn paths_refer_to_same_file(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    let left_canon = fs::canonicalize(left).ok();
    let right_canon = fs::canonicalize(right).ok();
    match (left_canon, right_canon) {
        (Some(left), Some(right)) => left == right,
        _ => {
            // Выходного файла ещё нет — сравниваем нормализованные абсолютные пути.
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

/// Считает `maxrate` для видео: битрейт исходной видеодорожки × 1,1.
///
/// Если контейнер не сообщает битрейт видеопотока (частая ситуация у MKV),
/// оцениваем его по размеру файла, длительности и примерному битрейту аудио.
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
        // Не позволяем оценке упасть почти до нуля на очень коротком файле.
        (total_bps - estimated_audio_bps).max(total_bps * 0.75)
    };

    if video_bps <= 0.0 {
        return None;
    }

    // Нижняя граница защищает от совсем низких/битых метаданных, верхняя —
    // от переполнения при неверном битрейте в контейнере.
    Some((video_bps * 1.1).clamp(250_000.0, 200_000_000.0) as i64)
}

/// H.264 в MP4/MKV/MOV обычно хранится в AVCC (длина NAL перед каждым NAL),
/// а AVI ожидает Annex B. Для TS и сырого .h264 фильтр не нужен.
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

/// Скрытый временный файл в той же папке, что и результат. `set_format("avi")`
/// всё равно заставит FFmpeg использовать AVI-муксер.
fn temp_output_path(output: &Path) -> PathBuf {
    let file_name = output
        .file_name()
        .map(|value| value.to_string_lossy())
        .unwrap_or_else(|| "output.avi".into());
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!(".{file_name}.{}.part", std::process::id()))
}

/// На Windows `fs::rename` не перезаписывает существующий файл. Сначала
/// пробуем rename, а при конфликте удаляем старый результат только после
/// успешного создания нового временного файла.
fn finalize_output(temp: &Path, destination: &Path) -> Result<(), AppError> {
    match fs::rename(temp, destination) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            if destination.exists() {
                fs::remove_file(destination).map_err(|e| AppError::Io {
                    action: "не удалось перезаписать существующий файл",
                    path: destination.to_path_buf(),
                    source: e,
                })?;
                fs::rename(temp, destination).map_err(|e| AppError::Io {
                    action: "не удалось переименовать готовый файл",
                    path: destination.to_path_buf(),
                    source: e,
                })
            } else {
                Err(AppError::Io {
                    action: "не удалось переименовать готовый файл",
                    path: destination.to_path_buf(),
                    source: rename_error,
                })
            }
        }
    }
}

fn remove_temp(path: &Path) {
    // Ошибку удаления временного файла не показываем: она не должна
    // затирать исходную ошибку конвертации.
    let _ = fs::remove_file(path);
}

fn path_to_utf8(path: &Path) -> Result<String, AppError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::NonUtf8Path(path.to_path_buf()))
}
