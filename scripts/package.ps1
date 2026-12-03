<#
.SYNOPSIS
    Собирает переносимую папку dist\H264toAVI-win64 с exe и DLL FFmpeg.

.EXAMPLE
    .\scripts\package.ps1 -FfmpegDir C:\ffmpeg
#>
[CmdletBinding()]
param(
    [string]$FfmpegDir = $env:FFMPEG_DIR,
    [switch]$Zip
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\release\h264-to-avi.exe'
$distRoot = Join-Path $root 'dist'
$outDir = Join-Path $distRoot 'H264toAVI-win64'
$ffmpegBin = if ($FfmpegDir) { Join-Path $FfmpegDir 'bin' } else { $null }

if (-not (Test-Path $exe)) {
    throw "Нет $exe. Сначала выполните: cargo build --release"
}
if (-not $ffmpegBin -or -not (Test-Path $ffmpegBin)) {
    throw 'Не задан FfmpegDir (или в нём нет bin). Для dynamic-сборки DLL обязательны.'
}

# Защита от случайного удаления не того каталога.
$resolvedDist = [System.IO.Path]::GetFullPath($distRoot)
if ($resolvedDist -ne (Join-Path ([System.IO.Path]::GetFullPath($root)) 'dist')) {
    throw "Неожиданный путь dist: $resolvedDist"
}
if (Test-Path $outDir) {
    Remove-Item -LiteralPath $outDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

Copy-Item -LiteralPath $exe -Destination (Join-Path $outDir 'H264toAVI.exe')
Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination (Join-Path $outDir 'README.md') -ErrorAction SilentlyContinue
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $outDir 'LICENSE.txt') -ErrorAction SilentlyContinue
$docsOut = Join-Path $outDir 'docs'
New-Item -ItemType Directory -Force -Path $docsOut | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'docs\screenshot.png') -Destination (Join-Path $docsOut 'screenshot.png') -ErrorAction SilentlyContinue

# ez-ffmpeg линкуется со всеми семью библиотеками, поэтому DLL должны лежать
# рядом с exe (или быть в PATH). Имена версионированы — копируем по маске.
$patterns = @(
    'avcodec-*.dll',
    'avdevice-*.dll',
    'avfilter-*.dll',
    'avformat-*.dll',
    'avutil-*.dll',
    'swresample-*.dll',
    'swscale-*.dll'
)
$copied = @()
foreach ($pattern in $patterns) {
    $dll = Get-ChildItem -LiteralPath $ffmpegBin -Filter $pattern -File -ErrorAction SilentlyContinue
    if (-not $dll) {
        throw "Не найдена DLL по маске $pattern в $ffmpegBin"
    }
    foreach ($file in $dll) {
        Copy-Item -LiteralPath $file.FullName -Destination $outDir
        $copied += $file.Name
    }
}

$license = Join-Path $FfmpegDir 'LICENSE'
if (Test-Path $license) {
    Copy-Item -LiteralPath $license -Destination (Join-Path $outDir 'FFMPEG-LICENSE.txt')
}
$ffmpegReadme = Join-Path $FfmpegDir 'README.txt'
if (Test-Path $ffmpegReadme) {
    Copy-Item -LiteralPath $ffmpegReadme -Destination (Join-Path $outDir 'FFMPEG-README.txt')
}

@'
H.264 to AVI
============

Приложение: MIT, исходники в каталоге проекта.
FFmpeg: GPL v3 (использована full shared-сборка с libx264/libmp3lame).
FFmpeg source: https://ffmpeg.org / https://github.com/FFmpeg/FFmpeg
Сборка FFmpeg: https://www.gyan.dev/ffmpeg/builds/

DLL из этой папки являются отдельными компонентами FFmpeg.
При распространении приложения соблюдайте условия лицензии FFmpeg (GPL v3)
и лицензий сторонних библиотек, включённых в сборку FFmpeg.
'@ | Set-Content -LiteralPath (Join-Path $outDir 'THIRD_PARTY_NOTICES.txt') -Encoding UTF8

$hashLines = Get-ChildItem -LiteralPath $outDir -File |
    Where-Object Name -ne 'SHA256SUMS.txt' |
    ForEach-Object {
        $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
        "$hash  $($_.Name)"
    }
$hashLines | Set-Content -LiteralPath (Join-Path $outDir 'SHA256SUMS.txt') -Encoding ASCII

Write-Host "Готово: $outDir" -ForegroundColor Green
Get-ChildItem -LiteralPath $outDir -File |
    Measure-Object Length -Sum |
    ForEach-Object { "Файлов: $($_.Count), суммарно: $([math]::Round($_.Sum / 1MB, 1)) МБ" }

if ($Zip) {
    $zipPath = Join-Path $distRoot 'H264toAVI-win64.zip'
    if (Test-Path $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
    Compress-Archive -Path (Join-Path $outDir '*') -DestinationPath $zipPath -CompressionLevel Optimal
    Write-Host "Архив: $zipPath" -ForegroundColor Green
}
