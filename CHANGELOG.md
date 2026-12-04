# Changelog

## 0.7.0 — 2026-12-04

### Added

- Optional hardware H.264 encoding: NVIDIA NVENC, Intel Quick Sync and AMD AMF.
  CPU (libx264) remains the default. NVENC uses CQ, QSV global quality and AMF
  CQP, all with B-frames disabled for AVI compatibility.
- Info button with version, license, project link and GitHub account link.
- GitHub link in the title bar.

### Fixed

- Hardware encoders receive NV12 frames; this fixes QSV initialization failures.

### Notes

- GPU acceleration applies only to H.264 re-encoding, not MPEG-4 Part 2 or
  stream-copy mode.
- A compatible GPU and driver are required; if hardware encoding fails, switch
  back to CPU.

## 0.6.0 — 2026-12-03

### Fixed

- **Startup crash on clean Windows VMs.** The executable now embeds a Common
  Controls 6 manifest. `rfd` uses `TaskDialogIndirect`, which is unavailable in
  the legacy `comctl32.dll`; without the manifest Windows terminated the process
  with `0xC0000139` before `main()`.
- The portable package now ships `vcruntime140.dll` and `vcruntime140_1.dll`, so
  a clean Windows installation does not need a separately installed VC++
  redistributable.
- Added a DX12/WARP (`wgpu`) renderer path for virtual machines and remote
  desktops without OpenGL 3.3. `H264TOAVI_RENDERER=glow` remains available as an
  escape hatch.

### Added

- Local log file at `%LOCALAPPDATA%\H264toAVI\logs\app.log`.
- **Diagnostics** button: copies a system summary and the log tail to the
  clipboard and opens the log location.
- File and Windows VERSIONINFO resources, plus the application icon.
- GUI startup smoke test (`--smoke-test`) for CI.
- Windows GitHub Actions workflow with a pinned FFmpeg archive and SHA-256
  verification.
- Code-signing policy for SignPath Foundation, privacy policy and security policy.

## 0.5.0

- Russian and German interface languages.
- DVR/dashcam use case documented.
- Portable Windows x64 release.

## 0.4.0

- Runtime language switch: English, Spanish, Portuguese.
- Typed FFmpeg progress, cancellation and localized errors.
