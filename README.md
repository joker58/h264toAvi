# H.264 → AVI

![H.264 to AVI converter](docs/screenshot.png)

A native Windows desktop application that transcodes H.264 video from
MP4/MKV/MOV/TS into the legacy AVI container. Built with **Rust**, **egui/eframe**,
**rfd** and **ez-ffmpeg**, with a responsive GUI, typed FFmpeg progress, safe
cancellation and a portable single-folder distribution.

The UI is available in **English, Spanish, Portuguese (Brazil), Russian and
German** and can be switched at runtime from the language selector in the
header. English is the default and primary language. A Russian translation of
this document is available in [README.ru.md](README.ru.md).

## Description

### The best tool for DVR and dashcam H.264 videos with broken seeking

Many files downloaded from video recorders, dashcams and CCTV systems are H.264
streams with a missing, truncated or damaged index. The picture plays, but the
player cannot seek, rewind or jump to a timestamp. **This application is the best
tool for that job:** it rebuilds the container and its index by transcoding the
video into AVI. Seeking, fast-forward and rewind work again, while the output
stays compatible with older TVs, car head units and industrial players.

The source is decoded sequentially and written into a fresh AVI file, so the
broken index of the original does not carry over. If the H.264 stream is damaged
beyond recovery, the app reports a clear error instead of producing a corrupt
file.

AVI is still required by some TVs, car head units, industrial systems and old
media players, even though modern devices prefer MP4 or MKV. This project gives
those devices a practical bridge: choose a source file, choose an output path,
and let FFmpeg re-encode the video and audio into AVI-compatible streams.

The application deliberately does more than rename a container. H.264 inside AVI
is non-standard and needs an explicit `H264` FourCC, while AAC audio is poorly
supported by AVI players. The converter therefore offers:

- **H.264 (libx264)** with an AVI-compatible FourCC and no B-frames, or
  **MPEG-4 Part 2** for maximum compatibility with old hardware;
- **MP3** or **PCM** audio, always stereo 48 kHz;
- three quality profiles, an optional source-bitrate cap, and an optional
  **video stream copy** mode that avoids re-encoding entirely;
- a temporary-file workflow so an existing output is never damaged by a failed
  or cancelled job.

The GUI never calls FFmpeg on the UI thread and never parses FFmpeg stdout. Jobs
run in `tokio::task::spawn_blocking`, progress is read from ez-ffmpeg's typed
`ProgressHandle`, and events travel to the UI through `std::sync::mpsc`.

## Features

- Runtime interface language switch: **English**, **Español**, **Português**,
  **Русский**, **Deutsch**.
- Native Windows file dialogs (`rfd`) and drag-and-drop.
- Source formats: MP4, MKV, MOV, M4V, H.264, TS, M2TS.
- Video: H.264 (libx264) or MPEG-4 Part 2 (mpeg4).
- Audio: MP3 (192 kbps) or PCM 16-bit, stereo 48 kHz.
- Quality profiles:
  - **Compact** — CRF 26 / MPEG-4 `q:v 6`
  - **Balanced** — CRF 23 / MPEG-4 `q:v 4` (default)
  - **High quality** — CRF 20 / MPEG-4 `q:v 3`
- **Bitrate cap**: `maxrate = source video bitrate × 1.1`, with `bufsize = 2 × maxrate`.
  If the container reports no bitrate, it is estimated from file size and duration.
- **Copy video without re-encoding**: the stream is packet-copied, `h264_mp4toannexb`
  is applied for MP4/MKV/MOV sources, and audio is still converted to MP3/PCM.
- Live percentage, media time, speed and fps (when available).
- Cancel with the button or `Esc`; the incomplete temporary file is deleted.
- Start with `Ctrl+Enter` or `F5`.
- CLI convenience: `H264toAVI.exe "D:\video.mp4"` pre-fills the source.
- Clear English errors for missing files, unsupported formats, missing encoders,
  copy-mode incompatibilities and filesystem failures.

> H.264 in AVI is not an official standard. The app applies compatibility
> workarounds, but very old players may still refuse the result. MPEG-4 Part 2
> is the safer choice for such devices.

## Download

The portable Windows x64 build is published on GitHub Releases:

**https://github.com/joker58/h264toAvi/releases/latest**

Current release: **0.5.0** with English, Spanish, Portuguese, Russian and German UI.

The archive contains:

- `H264toAVI.exe`
- all seven required FFmpeg DLLs
- README, FFmpeg license and third-party notices
- SHA-256 manifest

Unpack the archive **as a whole** and run `H264toAVI-win64\H264toAVI.exe`.
Do not move the executable away from its DLLs.

> The source repository does not contain `dist/`: `avcodec-63.dll` and
> `avfilter-12.dll` exceed GitHub's 100 MB per-file limit. The release archive
> is the supported binary distribution.

## Quick start

1. Download and unpack the portable archive.
2. Run `H264toAVI.exe`.
3. Choose the source video.
4. Choose the output `.avi` path.
5. Leave **Balanced** and **Limit bitrate to source** enabled for a predictable
   output size, or disable the cap to prioritize quality.
6. Click **Convert**.

For the smallest file at a given quality, use **Compact** and keep the bitrate
cap enabled. For a file close to the source size, enable
**Copy video without re-encoding** and accept the compatibility trade-off.

The initial language can also be selected from the command line:

```powershell
H264toAVI.exe --lang de "D:\video.mp4"
```

Language codes: `en`, `es`, `pt`, `ru`, `de`.

## Interface language

Use the selector in the top-right corner to switch the interface at runtime:

- **English** (default and primary language)
- **Español** (Spanish)
- **Português** (Brazilian Portuguese)
- **Русский** (Russian)
- **Deutsch** (German)

The switch applies immediately to labels, tooltips, dialogs, status messages,
progress details and error messages. The selection is remembered for the
current session.

| Español | Português |
|---|---|
| ![Spanish interface](docs/screenshot-es.png) | ![Portuguese interface](docs/screenshot-pt.png) |

| Русский | Deutsch |
|---|---|
| ![Russian interface](docs/screenshot-ru.png) | ![German interface](docs/screenshot-de.png) |

Translations live in `src/i18n.rs`; error localization lives in `src/error.rs`.
To add another language, add a variant to `Language`, a `Strings` table and the
corresponding error messages.

## Quality and bitrate control

The default profile is **Balanced (CRF 23)**. CRF is a quality target, not a
size target, so the optional cap prevents the encoder from spending far more
bits than the source:

```text
maxrate = source_video_bitrate × 1.1
bufsize = maxrate × 2
```

If `AVCodecContext` has no video bitrate, the app estimates it as:

```text
(file_size_bits / duration_seconds − approximate_audio_bitrate)
```

The cap is applied with FFmpeg encoder options (`maxrate` and `bufsize`) and is
ignored automatically in stream-copy mode.

## Stream copy mode

Copy mode is available for H.264 and MPEG-4 Part 2 sources:

| Source | FourCC | Bitstream filter |
|---|---|---|
| H.264 in MP4/MKV/MOV | `H264` | `h264_mp4toannexb` |
| H.264 in TS or raw `.h264` | `H264` | none |
| MPEG-4 Part 2 | `XVID` | none |

Audio is always re-encoded to MP3 or PCM, because AVI players generally cannot
handle AAC/Opus audio. Video quality, CRF and bitrate-limit controls are disabled
while copy mode is active.

## Architecture

```text
UI (egui) ── Job ──> ConversionRunner::start()
                         │
                         └─ Tokio runtime ── spawn_blocking(run_job)
                                                    │
                              ez-ffmpeg: FfmpegContext::builder()
                                  .input(path)
                                  .output(Output ... avi ...)
                                  .build()?.start()?
                                                    │
                              ProgressHandle::snapshot() every ~100 ms
                                                    │
                              std::sync::mpsc::Sender<Event> ──> UI
```

Cancellation uses `Arc<AtomicBool>`. The worker checks it between progress
samples, calls `scheduler.abort()` and removes the temporary `.part` file.
Completed jobs are renamed into place atomically within the destination folder,
so a previous AVI is only replaced after the new file is complete.

### Project layout

```text
.
├─ Cargo.toml
├─ src/
│  ├─ main.rs       — entry point, window/icon/logger setup
│  ├─ lib.rs        — library exports for tests and headless reuse
│  ├─ ui.rs         — egui UI, dialogs, progress rendering
│  ├─ i18n.rs       — English/Spanish/Portuguese string tables
│  ├─ converter.rs  — ez-ffmpeg pipeline, progress, cancellation
│  └─ error.rs      — typed, localized error messages
├─ tests/convert.rs — real transcoding integration tests
├─ scripts/
│  ├─ build.ps1     — MSVC/SDK/libclang/FFmpeg-aware build
│  └─ package.ps1   — portable dist/H264toAVI-win64 folder
├─ docs/            — screenshot
└─ README.ru.md     — Russian documentation
```

## Build from source

### Requirements

- Rust stable (MSVC toolchain), 1.88 or newer.
- Visual Studio 2022 Build Tools with **Desktop development with C++**
  (MSVC x64 + Windows 10/11 SDK).
- LLVM/libclang for `bindgen` (`winget install LLVM.LLVM`).
- FFmpeg development build with `include/`, `lib/` and `bin/`.

`ez-ffmpeg` links against FFmpeg libraries, not the CLI. `ffmpeg.exe` in `PATH`
is not required by the application; the libraries/DLLs are. The full shared
build from [gyan.dev](https://www.gyan.dev/ffmpeg/builds/) is used for releases.

### Dynamic build (recommended)

```powershell
$env:FFMPEG_DIR = "C:\ffmpeg"
.\scripts\build.ps1 -Package
```

The script discovers Visual Studio, the Windows SDK and libclang, configures
`BINDGEN_EXTRA_CLANG_ARGS`, runs `cargo build --release` and creates:

```text
target\release\h264-to-avi.exe
dist\H264toAVI-win64\H264toAVI.exe
dist\H264toAVI-win64\*.dll
```

For a manual build from an **x64 Native Tools Command Prompt for VS 2022**:

```powershell
$env:FFMPEG_DIR = "C:\ffmpeg"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo build --release
```

If `bindgen` cannot find `stdint.h`, add the MSVC and Windows SDK include paths
to `BINDGEN_EXTRA_CLANG_ARGS`; `scripts/build.ps1` does this automatically.

### Static build (single exe)

```powershell
git clone https://github.com/microsoft/vcpkg C:\vcpkg
C:\vcpkg\bootstrap-vcpkg.bat
$env:VCPKG_ROOT = "C:\vcpkg"
C:\vcpkg\vcpkg install "ffmpeg[avcodec,avformat,avfilter,avdevice,swresample,swscale,x264,mp3lame]:x64-windows-static-md"
.\scripts\build.ps1 -Static
```

The `static-ffmpeg` Cargo feature enables `ez-ffmpeg/static`. The
`x64-windows-static-md` triplet matches Rust's `/MD` CRT. Building FFmpeg and
x264 from source takes a long time, but the result has no DLL dependencies.

### Runtime DLLs

For the dynamic build, keep these next to the executable (or on `PATH`):

```text
avcodec-63.dll
avdevice-63.dll
avfilter-12.dll
avformat-63.dll
avutil-61.dll
swresample-7.dll
swscale-10.dll
```

If they are missing, Windows reports a DLL load error before `main()` runs.
The portable release includes all of them.

## Generated FFmpeg commands

The application uses libav* through `ez-ffmpeg`, but its settings correspond to:

**H.264 + MP3 (Balanced, source bitrate cap):**

```bat
ffmpeg -i "input.mp4" ^
  -map 0:v:0 -map 0:a:0? ^
  -c:v libx264 -vtag H264 -pix_fmt yuv420p ^
  -preset medium -crf 23 -maxrate 2M -bufsize 4M -bf 0 ^
  -c:a libmp3lame -b:a 192k -ar 48000 -ac 2 ^
  -f avi "output.avi"
```

**MPEG-4 Part 2 + PCM (maximum compatibility):**

```bat
ffmpeg -i "input.mkv" ^
  -map 0:v:0 -map 0:a:0? ^
  -c:v mpeg4 -vtag XVID -pix_fmt yuv420p -q:v 4 ^
  -c:a pcm_s16le -ar 48000 -ac 2 ^
  -f avi "output.avi"
```

**Video stream copy:**

```bat
ffmpeg -i "input.mp4" ^
  -map 0:v:0 -map 0:a:0? ^
  -c:v copy -bsf:v h264_mp4toannexb -vtag H264 ^
  -c:a libmp3lame -b:a 192k -ar 48000 -ac 2 ^
  -f avi "output.avi"
```

Why these settings:

- `-vtag H264` gives AVI players the expected FourCC.
- `-bf 0` removes B-frames for better compatibility with old AVI decoders.
- `-pix_fmt yuv420p` is the most compatible 8-bit pixel format.
- `-ar 48000 -ac 2` keeps audio in the stereo 48 kHz form AVI expects.
- `-f avi` is explicit because output is written to a temporary `.part` file.
- Subtitles and extra tracks are not mapped; AVI does not store them reliably.

## Build artifacts and releases

`dist/` is intentionally ignored by Git. It contains FFmpeg DLLs larger than
GitHub's per-file limit. Portable archives are distributed through
[GitHub Releases](https://github.com/joker58/h264toAvi/releases). Each release
includes a `.sha256` checksum file.

The release workflow used for this repository:

```powershell
.\scripts\build.ps1 -Package
Compress-Archive -Path dist\H264toAVI-win64 `
  -DestinationPath dist\H264toAVI-<version>-win64-portable.zip
```

## Tests

The repository includes integration tests that create a real H.264/AAC MP4,
run it through the same `ConversionRunner` used by the GUI, validate the output
with `ffprobe` and fully decode the resulting AVI.

```powershell
$env:FFMPEG_BIN  = "C:\ffmpeg\bin\ffmpeg.exe"
$env:FFPROBE_BIN = "C:\ffmpeg\bin\ffprobe.exe"
$env:PATH = "C:\ffmpeg\bin;$env:PATH"
cargo test -- --nocapture
```

Covered cases: H.264 + MP3 in AVI, MPEG-4 Part 2 + PCM in AVI, and paths with
spaces and Cyrillic characters.

## Known limitations

1. **AVI is legacy.** Indexing and size handling are limited; files over 2 GB
   require OpenDML and may not work everywhere.
2. **H.264 in AVI is non-standard.** FourCC and B-frame workarounds improve
   compatibility, but old players may still reject the file.
3. **Stereo 48 kHz only.** Multichannel audio is downmixed; surround is lost.
4. **Copy mode supports only H.264 and MPEG-4 Part 2.** Other codecs must be
   re-encoded.
5. **8-bit yuv420p for re-encoding.** HDR/10-bit sources are not tone-mapped
   automatically; copy mode preserves the source pixel format.
6. **No hardware acceleration.** libx264 runs on the CPU, so 4K and long jobs
   are slow.
7. **One job at a time.** No batch queue yet.
8. **No resolution/fps selector or two-pass mode.** Bitrate can be capped to the
   source, but an exact target size is not guaranteed.
9. **Subtitles, chapters and multiple audio tracks are not preserved.**
10. **No log file in release builds.** Set `RUST_LOG=debug` and run from a
    terminal for diagnostics.
11. **The exe is unsigned.** SmartScreen may warn on first launch.
12. **Large dynamic distribution.** The full shared FFmpeg build makes the
    portable folder roughly 242 MB.
13. **Licensing.** The bundled gyan.dev full build is GPL v3. A closed-source
    product needs a separate LGPL-compatible FFmpeg build and encoder.

## Roadmap

- Batch queue with per-file and total progress.
- Resolution, fps, x264 preset and exact target-size (two-pass) controls.
- Hardware encoders: NVENC, QSV and AMF with libx264 fallback.
- Audio stream copy when the source codec is already AVI-compatible.
- Pause/resume (`FfmpegScheduler::pause/resume` is available in ez-ffmpeg).
- HDR → SDR tone mapping and color metadata preservation.
- ETA based on encoding speed and duration.
- FFmpeg log file plus a "Show log" action.
- Remember the last folder and settings.
- Multi-file drag-and-drop and file associations.
- Light theme, UI scaling and localization.
- Signed installer (MSIX/Inno Setup).
- CI with `cargo fmt --check`, `clippy` and FFmpeg integration tests.

## License

Application code is MIT-licensed; see [LICENSE](LICENSE). FFmpeg and its
third-party libraries have their own licenses. When redistributing the dynamic
build, include `FFMPEG-LICENSE.txt` and `THIRD_PARTY_NOTICES.txt` from the
portable folder.

## Links

- egui/eframe: <https://github.com/emilk/egui>
- ez-ffmpeg: <https://github.com/YeautyYE/ez-ffmpeg>
- rfd: <https://github.com/PolyMeilex/rfd>
- FFmpeg: <https://ffmpeg.org>
- FFmpeg Windows builds: <https://www.gyan.dev/ffmpeg/builds/>
- GitHub repository: <https://github.com/joker58/h264toAvi>
