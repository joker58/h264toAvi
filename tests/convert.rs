//! Интеграционные тесты реального транскодинга.
//!
//! Тесты создают короткий MP4 через ffmpeg.exe, затем прогоняют его через
//! `ConversionRunner` (тот же путь, что использует GUI) и проверяют результат
//! через ffprobe. Если FFmpeg CLI нет в PATH, тесты аккуратно пропускаются:
//! для самой программы CLI не нужен, он нужен только тестовой фикстуре.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use h264_to_avi::converter::{
    AudioCodec, ConversionRunner, Event, Job, QualityProfile, VideoCodec,
};

struct Fixture {
    dir: PathBuf,
    input: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn ffmpeg_path() -> PathBuf {
    std::env::var_os("FFMPEG_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg.exe"))
}

fn ffprobe_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FFPROBE_BIN") {
        return PathBuf::from(path);
    }
    if let Some(path) = std::env::var_os("FFMPEG_BIN") {
        let path = PathBuf::from(path);
        return path.with_file_name("ffprobe.exe");
    }
    PathBuf::from("ffprobe.exe")
}

fn ffmpeg_available() -> bool {
    Command::new(ffmpeg_path())
        .arg("-version")
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn make_fixture() -> Option<Fixture> {
    if !ffmpeg_available() {
        eprintln!("ffmpeg.exe не найден — интеграционный тест пропущен");
        return None;
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let dir = std::env::temp_dir().join(format!("h264-to-avi-test-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("не удалось создать temp-каталог");

    // В имени намеренно есть пробел и кириллица — проверяем Windows-пути.
    let input = dir.join("тест видео.mp4");
    let status = Command::new(ffmpeg_path())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=25:duration=3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=3",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-shortest",
            input.to_string_lossy().as_ref(),
        ])
        .status()
        .expect("не удалось запустить ffmpeg.exe");
    assert!(status.success(), "ffmpeg не смог создать тестовый MP4");
    Some(Fixture { dir, input })
}

fn convert(fixture: &Fixture, video: VideoCodec, audio: AudioCodec) -> PathBuf {
    let output = fixture.dir.join(match video {
        VideoCodec::H264 => "результат h264.avi",
        VideoCodec::Mpeg4 => "результат mpeg4.avi",
    });

    let mut runner = ConversionRunner::new().expect("Tokio runtime");
    runner
        .start(Job {
            input: fixture.input.clone(),
            output: output.clone(),
            video,
            audio,
            quality: QualityProfile::Balanced,
            limit_bitrate: true,
            copy_video: false,
        })
        .expect("запуск задания");

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut result = None;
    while Instant::now() < deadline {
        for event in runner.poll() {
            match event {
                Event::Finished { output, .. } => result = Some(Ok(output)),
                Event::Failed(message) => result = Some(Err(message)),
                Event::Cancelled => result = Some(Err("отменено".to_owned())),
                Event::Stage(_) | Event::Progress(_) => {}
            }
        }
        if result.is_some() {
            break;
        }
        if !runner.is_busy() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }

    match result {
        Some(Ok(path)) => path,
        Some(Err(message)) => panic!("конвертация завершилась ошибкой: {message}"),
        None => panic!("конвертация не завершилась за 60 секунд"),
    }
}

fn decode_check(path: &Path) {
    let output = Command::new(ffmpeg_path())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            path.to_string_lossy().as_ref(),
            "-f",
            "null",
            "-",
        ])
        .output()
        .expect("не удалось запустить ffmpeg.exe");
    assert!(
        output.status.success(),
        "итоговый AVI не декодируется: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn probe(path: &Path, stream: &str, entry: &str) -> String {
    let output = Command::new(ffprobe_path())
        .args([
            "-v",
            "error",
            "-select_streams",
            stream,
            "-show_entries",
            entry,
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            path.to_string_lossy().as_ref(),
        ])
        .output()
        .expect("не удалось запустить ffprobe.exe");
    assert!(
        output.status.success(),
        "ffprobe завершился с ошибкой: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn h264_mp3_in_avi() {
    let Some(fixture) = make_fixture() else {
        return;
    };
    let output = convert(&fixture, VideoCodec::H264, AudioCodec::Mp3);

    assert!(output.exists(), "выходной AVI не создан");
    assert!(
        std::fs::metadata(&output).unwrap().len() > 10_000,
        "выходной AVI подозрительно мал"
    );

    // ffprobe, собранный MinGW, не всегда принимает кириллицу в argv.
    // Сам конвертер с таким путём уже справился (файл создан); для проверки
    // кодеков копируем результат под ASCII-именем.
    let ascii = fixture.dir.join("probe_h264.avi");
    std::fs::copy(&output, &ascii).unwrap();
    assert_eq!(
        probe(&ascii, "v:0", "stream=codec_name"),
        "h264",
        "видеокодек должен быть H.264"
    );
    assert_eq!(
        probe(&ascii, "a:0", "stream=codec_name"),
        "mp3",
        "аудиокодек должен быть MP3"
    );
    assert_eq!(
        probe(&ascii, "", "format=format_name"),
        "avi",
        "контейнер должен быть AVI"
    );
    decode_check(&ascii);
}

#[test]
fn mpeg4_pcm_in_avi() {
    let Some(fixture) = make_fixture() else {
        return;
    };
    let output = convert(&fixture, VideoCodec::Mpeg4, AudioCodec::Pcm);

    assert!(output.exists(), "выходной AVI не создан");
    let ascii = fixture.dir.join("probe_mpeg4.avi");
    std::fs::copy(&output, &ascii).unwrap();
    assert_eq!(
        probe(&ascii, "v:0", "stream=codec_name"),
        "mpeg4",
        "видеокодек должен быть MPEG-4 Part 2"
    );
    assert_eq!(
        probe(&ascii, "a:0", "stream=codec_name"),
        "pcm_s16le",
        "аудиокодек должен быть PCM"
    );
    assert_eq!(
        probe(&ascii, "", "format=format_name"),
        "avi",
        "контейнер должен быть AVI"
    );
    decode_check(&ascii);
}
