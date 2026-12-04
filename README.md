# H.264 to AVI Converter for Windows — MP4/MKV to AVI + DVR Seek Fix

[![Download for Windows x64](https://img.shields.io/badge/Download-Windows%20x64-2ea44f?style=for-the-badge)](https://github.com/joker58/h264toAvi/releases/latest)
[![Windows 10/11](https://img.shields.io/badge/Windows-10%2F11-0078D4?style=flat-square)](#requirements)
[![Rust](https://img.shields.io/badge/Rust-stable-000000?style=flat-square&logo=rust)](#build-from-source)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg?style=flat-square)](LICENSE)
[![Windows CI](https://github.com/joker58/h264toAvi/actions/workflows/windows-ci.yml/badge.svg)](https://github.com/joker58/h264toAvi/actions/workflows/windows-ci.yml)

![H.264 to AVI converter for Windows](docs/screenshot.png)

**H.264 to AVI Converter for Windows** is a free, open-source desktop app that
transcodes H.264 video from **MP4, MKV, MOV, M4V, TS and raw .h264** files into
**AVI**. It is built for old TVs, car head units, industrial players and
**DVR, dashcam, NVR and CCTV recordings that play but cannot seek**.

The converter is a native Windows **FFmpeg GUI** written in **Rust** with
**egui/eframe**, **rfd** and **ez-ffmpeg**. It provides a responsive interface,
typed FFmpeg progress, safe cancellation, five UI languages and a portable
single-folder distribution. It runs offline on Windows 10/11 x64 and uploads
nothing.

The UI is available in **English, Spanish, Portuguese (Brazil), Russian and
German** and can be switched at runtime from the language selector in the
header. English is the default and primary language. A Russian translation of
this document is available in [README.ru.md](README.ru.md).

## Why use this H.264 to AVI converter?

### Fix DVR, dashcam, NVR and CCTV videos that will not seek

Many videos downloaded from video recorders, dashcams and surveillance systems
are H.264 streams with a missing, truncated or damaged index. The picture plays,
but the player cannot seek, rewind or jump to a timestamp. **This application is
the best tool for that job:** it decodes the source sequentially, repairs the
missing index by rebuilding the container, and writes a fresh AVI file. Seeking,
fast-forward and rewind work again, while the result stays compatible with older
TVs, car head units and industrial players.

If the H.264 stream is damaged beyond recovery, the app reports a clear error
instead of producing a corrupt file.

### Convert MP4 to AVI on Windows

Select an MP4 file, choose the output name and click **Convert**. The app maps
the first video and audio streams and creates an AVI-compatible H.264 video
stream with MP3 or PCM audio.

### Convert MKV, MOV, TS, M4V and raw H.264 to AVI

The same workflow handles MKV, MOV, M4V, MPEG-TS, M2TS and raw `.h264`/`.264`
files. This is useful when a TV, car stereo or legacy player only accepts AVI.

### Maximum compatibility with old AVI players

Use **H.264 (libx264)** with the `H264` FourCC and no B-frames, or switch to
**MPEG-4 Part 2** for the widest compatibility with old hardware. Audio is
encoded as MP3 or PCM at stereo 48 kHz, avoiding AVI-related AAC problems.

### Free, portable and open source

No installer, no command line, no FFmpeg CLI setup and no watermark. The portable
archive contains the executable and all required FFmpeg DLLs. The source code is
MIT-licensed.

## Features

- **H.264 to AVI**, **MP4 to AVI**, **MKV to AVI**, MOV/TS/M4V to AVI conversion.
- Best-in-class workflow for **DVR/dashcam H.264 files with broken seeking**.
- Video: H.264 (libx264) or MPEG-4 Part 2 (mpeg4).
- Optional hardware H.264 encoding: **NVIDIA NVENC**, **Intel Quick Sync** and
  **AMD AMF**. CPU remains the default and fallback.
- Audio: MP3 (192 kbps) or PCM 16-bit, stereo 48 kHz.
- Quality profiles:
  - **Compact** — CRF 26 / MPEG-4 `q:v 6`
  - **Balanced** — CRF 23 / MPEG-4 `q:v 4` (default)
  - **High quality** — CRF 20 / MPEG-4 `q:v 3`
- **Bitrate cap**: `maxrate = source video bitrate × 1.1`, with `bufsize = 2 × maxrate`.
  If the container reports no bitrate, it is estimated from file size and duration.
- **Copy video without re-encoding**: the stream is packet-copied, `h264_mp4toannexb`
  is applied for MP4/MKV/MOV sources, and audio is still converted to MP3/PCM.
- Runtime UI languages: **English**, **Español**, **Português**, **Русский**, **Deutsch**.
- Native Windows file dialogs, drag-and-drop and responsive progress.
- Cancel with the button or `Esc`; the incomplete temporary file is deleted.
- CLI convenience: `H264toAVI.exe "D:\video.mp4"` pre-fills the source.
- Clear localized errors for missing files, unsupported formats, missing encoders,
  copy-mode incompatibilities and filesystem failures.
- Local diagnostic log plus a **Diagnostics** button that copies the log tail and
  opens the log folder.

> H.264 in AVI is not an official standard. The app applies compatibility
> workarounds, but very old players may still refuse the result. MPEG-4 Part 2
> is the safer choice for such devices.

## Download H.264 to AVI Converter for Windows

Free download for Windows 10/11 x64. The portable build is published on GitHub
Releases:

**https://github.com/joker58/h264toAvi/releases/latest**

Current release: **0.7.0** with GPU encoding, info dialog and GitHub links.

> **v0.7.0 is unsigned while the SignPath Foundation application is pending.**
> Windows SmartScreen may show “Unknown publisher”; choose **More info → Run
> anyway** only after verifying the SHA-256 checksum. The source code and
> reproducible CI build are public.

The archive contains:

- `H264toAVI.exe`
- all seven required FFmpeg DLLs
- Microsoft VC++ runtime DLLs (`vcruntime140.dll`, `vcruntime140_1.dll`)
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

## Frequently asked questions

### How do I convert MP4 to AVI on Windows?

Download the portable build, open `H264toAVI.exe`, select the MP4 file, choose
the output `.avi` name and click **Convert**. The default settings produce an
AVI with H.264 video and MP3 audio.

### How do I fix an H.264 video that will not seek?

Open the DVR or dashcam file in this converter and create a new AVI. The video is
decoded sequentially and written into a fresh container with a new index, so
seeking, rewind and timestamp jumps work again. This is the main reason the
project exists.

### Can I convert MKV to AVI with this app?

Yes. MKV, MP4, MOV, M4V, TS, M2TS and raw `.h264` files are supported inputs.

### Is this a free H.264 to AVI converter for Windows?

Yes. The application is free and open source under the MIT license. There is no
installer, subscription, watermark or upload to a cloud service.

### Does it work with DVR, dashcam, NVR and CCTV footage?

Yes, provided the H.264 stream itself is readable. These devices often produce
files with damaged indexes; rebuilding the index in an AVI is exactly what this
tool is designed for. If the video data is unrecoverable, the app reports an
error instead of writing a corrupt file.

### Why is the AVI larger than the source video?

The default profile is quality-based (CRF 23), not size-based. Enable
**Limit bitrate to source** to keep the output near the source bitrate, choose
**Compact**, or use **Copy video without re-encoding** for a size close to the
original.

### Can I convert H.264 to AVI without re-encoding?

Yes. Enable **Copy video without re-encoding**. The video stream is copied and
audio is converted to MP3 or PCM. This is fast and keeps the original size, but
H.264 in AVI may not open in very old players.

### Which AVI codec should I use for an old TV or car head unit?

Try **MPEG-4 Part 2** with MP3 audio first. If the device supports H.264 in AVI,
use **H.264 (libx264)** for better quality at the same file size.

**Popular search terms:** H.264 to AVI converter, MP4 to AVI converter Windows,
MKV to AVI, convert H.264 to AVI, DVR H.264 no seeking, dashcam video seeking
fix, AVI converter for old TV, H.264 to AVI FFmpeg.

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
| ![Spanish H.264 to AVI converter interface](docs/screenshot-es.png) | ![Portuguese H.264 to AVI converter interface](docs/screenshot-pt.png) |

| Русский | Deutsch |
|---|---|
| ![Russian H.264 to AVI converter interface](docs/screenshot-ru.png) | ![German H.264 to AVI converter interface](docs/screenshot-de.png) |

Translations live in `src/i18n.rs`; error localization lives in `src/error.rs`.
To add another language, add a variant to `Language`, a `Strings` table and the
corresponding error messages.

## GPU acceleration

GPU acceleration is optional and applies only to **H.264 re-encoding**. It is
disabled for MPEG-4 Part 2 and stream-copy mode.

| Option | Encoder | Constant-quality control |
|---|---|---|
| CPU (default) | `libx264` | CRF 26 / 23 / 20 |
| NVIDIA NVENC | `h264_nvenc` | CQ 26 / 23 / 20 |
| Intel Quick Sync | `h264_qsv` | global quality 26 / 23 / 20 |
| AMD AMF | `h264_amf` | QP 26 / 23 / 20 |

Hardware encoders receive NV12 frames and B-frames are disabled for AVI
compatibility. A compatible GPU and driver are required. If hardware encoding
fails, select **CPU (software)** and retry; the output AVI is generated by the
same FFmpeg muxer in either case.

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
vcruntime140.dll
vcruntime140_1.dll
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

## Code signing

The executable embeds an icon and Windows VERSIONINFO (product name, company,
version, original filename). Maintainers can sign it with
[scripts/sign.ps1](scripts/sign.ps1) using a PFX or an installed certificate
thumbprint.

Public releases require a trusted OV/EV code-signing certificate, or the
[SignPath Foundation](https://signpath.org) OSS signing program. A self-signed
certificate is useful only for testing the pipeline and will not satisfy
SmartScreen. Release 0.6.0 is published unsigned while the SignPath application
is pending; later releases will be signed through SignPath.

The project is prepared for a SignPath application: see the
[code signing policy](CODE_SIGNING_POLICY.md), [privacy policy](PRIVACY.md),
[security policy](SECURITY.md), [changelog](CHANGELOG.md) and
[docs/SIGNING.md](docs/SIGNING.md).

## Logs and diagnostics

Release builds write a local log to:

```text
%LOCALAPPDATA%\H264toAVI\logs\app.log
```

The log records startup, FFmpeg diagnostics, conversion errors and panics. The
**Diagnostics** button in the footer copies a system summary and the last part of
the log to the clipboard, then opens the log location. No data is sent over the
network.

## Build artifacts and releases

`dist/` is intentionally ignored by Git. It contains FFmpeg DLLs larger than
GitHub's per-file limit. Portable archives are distributed through
[GitHub Releases](https://github.com/joker58/h264toAvi/releases). Each release
includes a `.sha256` checksum file.

The [Windows CI workflow](.github/workflows/windows-ci.yml) builds and tests on a
clean `windows-latest` runner. FFmpeg is downloaded from a pinned URL and
verified against a fixed SHA-256 before the build, so the release artifact is
not tied to a local developer installation. The workflow also runs the GUI
startup smoke test and uploads the portable build.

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
