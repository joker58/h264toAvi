//! Integration tests for real transcoding.
//!
//! The tests create a short MP4 with ffmpeg.exe, run it through
//! `ConversionRunner` (the same path as the GUI) and validate the result with
//! ffprobe. If the FFmpeg CLI is not on PATH the tests are skipped cleanly:
//! the application itself needs no CLI, only the test fixture does.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use h264_to_avi::converter::{
    AudioCodec, ConversionRunner, Event, HardwareAcceleration, Job, QualityProfile, VideoCodec,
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
        eprintln!("ffmpeg.exe not found; skipping integration test");
        return None;
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let dir = std::env::temp_dir().join(format!("h264-to-avi-test-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("could not create temp directory");

    // The name intentionally contains a space and Cyrillic characters to test
    // Windows path handling.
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
        .expect("could not start ffmpeg.exe");
    assert!(status.success(), "ffmpeg failed to create the test MP4");
    Some(Fixture { dir, input })
}

fn convert(fixture: &Fixture, video: VideoCodec, audio: AudioCodec) -> PathBuf {
    convert_with_hardware(fixture, video, audio, HardwareAcceleration::Cpu)
}

fn convert_with_hardware(
    fixture: &Fixture,
    video: VideoCodec,
    audio: AudioCodec,
    hardware: HardwareAcceleration,
) -> PathBuf {
    let output = fixture.dir.join(match (video, hardware) {
        (VideoCodec::H264, HardwareAcceleration::Cpu) => "result h264.avi",
        (VideoCodec::Mpeg4, _) => "result mpeg4.avi",
        (VideoCodec::H264, _) => "result h264 gpu.avi",
    });

    let mut runner = ConversionRunner::new().expect("Tokio runtime");
    runner
        .start(Job {
            input: fixture.input.clone(),
            output: output.clone(),
            video,
            audio,
            quality: QualityProfile::Balanced,
            hardware,
            limit_bitrate: true,
            copy_video: false,
        })
        .expect("starting the job");

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut result = None;
    while Instant::now() < deadline {
        for event in runner.poll() {
            match event {
                Event::Finished { output, .. } => result = Some(Ok(output)),
                Event::Failed(error) => result = Some(Err(error.to_string())),
                Event::Cancelled => result = Some(Err("cancelled".to_owned())),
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
        Some(Err(message)) => panic!("conversion failed: {message}"),
        None => panic!("conversion did not finish within 60 seconds"),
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
        .expect("could not start ffmpeg.exe");
    assert!(
        output.status.success(),
        "the resulting AVI does not decode: {}",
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
        .expect("could not start ffprobe.exe");
    assert!(
        output.status.success(),
        "ffprobe failed: {}",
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

    assert!(output.exists(), "output AVI was not created");
    assert!(
        std::fs::metadata(&output).unwrap().len() > 10_000,
        "output AVI is suspiciously small"
    );

    // MinGW-built ffprobe does not always accept Cyrillic arguments. The
    // converter itself already handled this path (the file exists), so copy the
    // result to an ASCII name before checking codecs.
    let ascii = fixture.dir.join("probe_h264.avi");
    std::fs::copy(&output, &ascii).unwrap();
    assert_eq!(
        probe(&ascii, "v:0", "stream=codec_name"),
        "h264",
        "video codec should be H.264"
    );
    assert_eq!(
        probe(&ascii, "a:0", "stream=codec_name"),
        "mp3",
        "audio codec should be MP3"
    );
    assert_eq!(
        probe(&ascii, "", "format=format_name"),
        "avi",
        "container should be AVI"
    );
    decode_check(&ascii);
}

#[test]
#[ignore = "requires Intel Quick Sync hardware and driver"]
fn qsv_h264_mp3_in_avi() {
    let Some(fixture) = make_fixture() else {
        return;
    };
    let output = convert_with_hardware(
        &fixture,
        VideoCodec::H264,
        AudioCodec::Mp3,
        HardwareAcceleration::Qsv,
    );

    assert!(output.exists(), "QSV output AVI was not created");
    let ascii = fixture.dir.join("probe_qsv.avi");
    std::fs::copy(&output, &ascii).unwrap();
    assert_eq!(
        probe(&ascii, "v:0", "stream=codec_name"),
        "h264",
        "QSV video codec should be H.264"
    );
    assert_eq!(
        probe(&ascii, "a:0", "stream=codec_name"),
        "mp3",
        "QSV audio codec should be MP3"
    );
    assert_eq!(
        probe(&ascii, "", "format=format_name"),
        "avi",
        "QSV container should be AVI"
    );
    decode_check(&ascii);
}

#[test]
fn mpeg4_pcm_in_avi() {
    let Some(fixture) = make_fixture() else {
        return;
    };
    let output = convert(&fixture, VideoCodec::Mpeg4, AudioCodec::Pcm);

    assert!(output.exists(), "output AVI was not created");
    let ascii = fixture.dir.join("probe_mpeg4.avi");
    std::fs::copy(&output, &ascii).unwrap();
    assert_eq!(
        probe(&ascii, "v:0", "stream=codec_name"),
        "mpeg4",
        "video codec should be MPEG-4 Part 2"
    );
    assert_eq!(
        probe(&ascii, "a:0", "stream=codec_name"),
        "pcm_s16le",
        "audio codec should be PCM"
    );
    assert_eq!(
        probe(&ascii, "", "format=format_name"),
        "avi",
        "container should be AVI"
    );
    decode_check(&ascii);
}
