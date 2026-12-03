<#
.SYNOPSIS
    Build H.264 to AVI for Windows (MSVC, x86_64).

.DESCRIPTION
    Locates Visual Studio/MSVC and the Windows SDK, libclang for bindgen and
    (for a dynamic build) the FFmpeg directory with include/lib/bin.

.PARAMETER FfmpegDir
    Prebuilt FFmpeg root (must contain include, lib and bin).
    Defaults to $env:FFMPEG_DIR.

.PARAMETER Static
    Static FFmpeg linking through vcpkg (x64-windows-static-md triplet).
    Requires vcpkg and the ffmpeg port with x264/mp3lame.

.PARAMETER Package
    After a successful dynamic build, create dist\H264toAVI-win64.

.PARAMETER Sign
    Sign the executable with scripts\sign.ps1. Configure
    H264TOAVI_SIGN_PFX/H264TOAVI_SIGN_PASSWORD or
    H264TOAVI_SIGN_THUMBPRINT first.

.EXAMPLE
    .\scripts\build.ps1 -FfmpegDir C:\ffmpeg -Package

.EXAMPLE
    .\scripts\build.ps1 -Static

.EXAMPLE
    $env:H264TOAVI_SIGN_PFX = "C:\keys\codesign.pfx"
    $env:H264TOAVI_SIGN_PASSWORD = "..."
    .\scripts\build.ps1 -FfmpegDir C:\ffmpeg -Sign -Package
#>
[CmdletBinding()]
param(
    [string]$FfmpegDir = $env:FFMPEG_DIR,
    [switch]$Static,
    [switch]$Package,
    [switch]$Sign
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Find-VsInstall {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $path = & $vswhere -latest -products * `
            -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
            -property installationPath
        if ($path) { return $path.Trim() }
    }

    # vswhere sometimes misses Preview/portable installs. Search for MSVC directly.
    $bases = @(
        (Join-Path $env:ProgramFiles 'Microsoft Visual Studio'),
        (Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio')
    )
    foreach ($base in $bases) {
        if (-not (Test-Path $base)) { continue }
        foreach ($year in Get-ChildItem $base -Directory -ErrorAction SilentlyContinue) {
            foreach ($edition in Get-ChildItem $year.FullName -Directory -ErrorAction SilentlyContinue) {
                if (Test-Path (Join-Path $edition.FullName 'VC\Tools\MSVC')) {
                    return $edition.FullName
                }
            }
        }
    }

    throw 'No Visual Studio installation with MSVC x64 was found. Install Build Tools with the "Desktop development with C++" workload.'
}

function Find-MsvcInclude {
    param([string]$VsPath)
    $tools = Join-Path $VsPath 'VC\Tools\MSVC'
    $version = Get-ChildItem $tools -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if (-not $version) {
        throw "MSVC was not found in $tools"
    }
    $include = Join-Path $version.FullName 'include'
    if (-not (Test-Path (Join-Path $include 'stdint.h'))) {
        throw "stdint.h was not found in $include"
    }
    return $include
}

function Find-SdkInclude {
    $base = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\Include'
    $version = Get-ChildItem $base -Directory -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^10\.' } |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if (-not $version) {
        throw "Windows SDK was not found in $base"
    }
    foreach ($part in 'ucrt', 'shared', 'um', 'winrt') {
        if (-not (Test-Path (Join-Path $version.FullName $part))) {
            throw "Windows SDK is missing ${part}: $($version.FullName)"
        }
    }
    return $version.FullName
}

function Find-LibClang {
    $candidates = @()
    if ($env:LIBCLANG_PATH) { $candidates += $env:LIBCLANG_PATH }
    $candidates += @(
        'C:\Program Files\LLVM\bin',
        'C:\Program Files (x86)\LLVM\bin',
        (Join-Path $env:USERPROFILE 'scoop\apps\llvm\current\bin')
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path (Join-Path $candidate 'libclang.dll'))) {
            return (Resolve-Path $candidate).Path
        }
    }
    throw @'
libclang.dll was not found. Install LLVM:
  winget install LLVM.LLVM
or download LLVM from https://releases.llvm.org/ and set:
  $env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
'@
}

function Normalize-FfmpegDir {
    param([string]$Path)
    if (-not $Path) { return $null }
    $resolved = (Resolve-Path $Path).Path
    if (Test-Path (Join-Path $resolved 'include')) { return $resolved }
    $parent = Split-Path -Parent $resolved
    if (Test-Path (Join-Path $parent 'include')) { return $parent }
    throw "$resolved has no include directory. Point to the FFmpeg root (include/lib/bin)."
}

$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) {
    throw 'cargo.exe was not found. Install Rust: https://rustup.rs'
}
$env:Path = "$(Join-Path $env:USERPROFILE '.cargo\bin');$env:Path"

$vsPath = Find-VsInstall
$msvcInclude = Find-MsvcInclude $vsPath
$sdkInclude = Find-SdkInclude

$env:LIBCLANG_PATH = Find-LibClang
if (-not $env:BINDGEN_EXTRA_CLANG_ARGS) {
    $parts = @('--target=x86_64-pc-windows-msvc')
    $parts += "-I`"$msvcInclude`""
    foreach ($part in 'ucrt', 'shared', 'um', 'winrt') {
        $parts += "-I`"$(Join-Path $sdkInclude $part)`""
    }
    $env:BINDGEN_EXTRA_CLANG_ARGS = $parts -join ' '
}

$buildArgs = @('build', '--release')
if ($Static) {
    if (-not $env:VCPKG_ROOT) {
        throw 'For -Static, set VCPKG_ROOT and install ffmpeg:x64-windows-static-md.'
    }
    $env:VCPKG_DEFAULT_TRIPLET = 'x64-windows-static-md'
    # ffmpeg-sys-next discovers vcpkg itself; FFMPEG_DIR must not override it.
    Remove-Item Env:FFMPEG_DIR -ErrorAction SilentlyContinue
    $buildArgs += @('--features', 'static-ffmpeg')
    Write-Host 'Mode: static FFmpeg (vcpkg x64-windows-static-md)' -ForegroundColor Cyan
} else {
    $FfmpegDir = Normalize-FfmpegDir $FfmpegDir
    if (-not $FfmpegDir) {
        throw @'
FFmpeg directory is not set. Download a shared build and provide the path:
  $env:FFMPEG_DIR = "C:\ffmpeg"
  .\scripts\build.ps1 -Package
'@
    }
    if (-not (Test-Path (Join-Path $FfmpegDir 'lib'))) {
        throw "$FfmpegDir has no lib directory (an FFmpeg shared/dev build is required)."
    }
    $env:FFMPEG_DIR = $FfmpegDir
    $env:Path = "$(Join-Path $FfmpegDir 'bin');$env:Path"
    Write-Host "Mode: dynamic FFmpeg ($FfmpegDir)" -ForegroundColor Cyan
}

Write-Host "MSVC include: $msvcInclude"
Write-Host "Windows SDK:  $sdkInclude"
Write-Host "libclang:     $env:LIBCLANG_PATH"
Write-Host ''
# Cargo writes progress to stderr. In PowerShell 5.1 with ErrorActionPreference=Stop
# that can become a NativeCommandError and abort the script, so allow
# non-terminating errors for the duration of the call.
$savedEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
& $cargo @buildArgs
$cargoExit = $LASTEXITCODE
$ErrorActionPreference = $savedEap
if ($cargoExit -ne 0) { throw "cargo build failed with exit code $cargoExit" }

$exe = Join-Path $root 'target\release\h264-to-avi.exe'
if (-not (Test-Path $exe)) { throw "$exe was not found" }
Write-Host ''

if ($Sign) {
    & (Join-Path $PSScriptRoot 'sign.ps1') -Exe $exe
}
Write-Host "Done: $exe" -ForegroundColor Green

if ($Package) {
    if ($Static) {
        Write-Warning '-Package supports dynamic mode only: a static exe already contains the DLLs.'
    } else {
        & (Join-Path $PSScriptRoot 'package.ps1') -FfmpegDir $FfmpegDir
    }
}
