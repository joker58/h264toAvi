<#
.SYNOPSIS
    Сборка H.264 → AVI под Windows (MSVC, x86_64).

.DESCRIPTION
    Скрипт сам находит Visual Studio/MSVC и Windows SDK, libclang для bindgen
    и (для динамической сборки) каталог FFmpeg с include/lib/bin.

.PARAMETER FfmpegDir
    Корень prebuilt FFmpeg (внутри должны быть include, lib, bin).
    По умолчанию берётся $env:FFMPEG_DIR.

.PARAMETER Static
    Статическая линковка FFmpeg через vcpkg (triplet x64-windows-static-md).
    Требует установленный vcpkg и пакет ffmpeg с x264/mp3lame.

.PARAMETER Package
    После успешной dynamic-сборки собрать папку dist\H264toAVI-win64.

.EXAMPLE
    .\scripts\build.ps1 -FfmpegDir C:\ffmpeg -Package

.EXAMPLE
    .\scripts\build.ps1 -Static
#>
[CmdletBinding()]
param(
    [string]$FfmpegDir = $env:FFMPEG_DIR,
    [switch]$Static,
    [switch]$Package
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

    # vswhere иногда не видит Preview/portable-установки. Ищем MSVC напрямую.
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

    throw 'Не найдена установка Visual Studio с MSVC x64. Установите Build Tools с компонентом "Desktop development with C++".'
}

function Find-MsvcInclude {
    param([string]$VsPath)
    $tools = Join-Path $VsPath 'VC\Tools\MSVC'
    $version = Get-ChildItem $tools -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        Select-Object -First 1
    if (-not $version) {
        throw "Не найден MSVC в $tools"
    }
    $include = Join-Path $version.FullName 'include'
    if (-not (Test-Path (Join-Path $include 'stdint.h'))) {
        throw "Не найден stdint.h в $include"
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
        throw "Не найден Windows SDK в $base"
    }
    foreach ($part in 'ucrt', 'shared', 'um', 'winrt') {
        if (-not (Test-Path (Join-Path $version.FullName $part))) {
            throw "В Windows SDK отсутствует ${part}: $($version.FullName)"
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
libclang.dll не найден. Установите LLVM:
  winget install LLVM.LLVM
или скачайте LLVM с https://releases.llvm.org/ и задайте:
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
    throw "В $resolved нет каталога include. Укажите корень FFmpeg (include/lib/bin)."
}

$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) {
    throw 'cargo.exe не найден. Установите Rust: https://rustup.rs'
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
        throw 'Для -Static задайте VCPKG_ROOT и установите ffmpeg:x64-windows-static-md.'
    }
    $env:VCPKG_DEFAULT_TRIPLET = 'x64-windows-static-md'
    # ffmpeg-sys-next сам найдёт vcpkg; FFMPEG_DIR не должен перекрывать его.
    Remove-Item Env:FFMPEG_DIR -ErrorAction SilentlyContinue
    $buildArgs += @('--features', 'static-ffmpeg')
    Write-Host 'Режим: static FFmpeg (vcpkg x64-windows-static-md)' -ForegroundColor Cyan
} else {
    $FfmpegDir = Normalize-FfmpegDir $FfmpegDir
    if (-not $FfmpegDir) {
        throw @'
Не задан каталог FFmpeg. Скачайте shared-сборку и укажите путь:
  $env:FFMPEG_DIR = "C:\ffmpeg"
  .\scripts\build.ps1 -Package
'@
    }
    if (-not (Test-Path (Join-Path $FfmpegDir 'lib'))) {
        throw "В $FfmpegDir нет lib (нужна shared/dev-сборка FFmpeg)."
    }
    $env:FFMPEG_DIR = $FfmpegDir
    $env:Path = "$(Join-Path $FfmpegDir 'bin');$env:Path"
    Write-Host "Режим: dynamic FFmpeg ($FfmpegDir)" -ForegroundColor Cyan
}

Write-Host "MSVC include: $msvcInclude"
Write-Host "Windows SDK:  $sdkInclude"
Write-Host "libclang:     $env:LIBCLANG_PATH"
Write-Host ''
# Cargo пишет прогресс в stderr. В PowerShell 5.1 при ErrorActionPreference=Stop
# это может превратиться в NativeCommandError и оборвать скрипт, поэтому на
# время вызова временно разрешаем non-terminating errors.
$savedEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
& $cargo @buildArgs
$cargoExit = $LASTEXITCODE
$ErrorActionPreference = $savedEap
if ($cargoExit -ne 0) { throw "cargo build завершился с кодом $cargoExit" }

$exe = Join-Path $root 'target\release\h264-to-avi.exe'
if (-not (Test-Path $exe)) { throw "Не найден $exe" }
Write-Host ''
Write-Host "Готово: $exe" -ForegroundColor Green

if ($Package) {
    if ($Static) {
        Write-Warning '-Package поддерживает только dynamic-режим: DLL уже встроены в static exe.'
    } else {
        & (Join-Path $PSScriptRoot 'package.ps1') -FfmpegDir $FfmpegDir
    }
}
