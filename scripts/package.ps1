<#
.SYNOPSIS
    Builds the portable dist\H264toAVI-win64 folder with the exe and FFmpeg DLLs.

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

function Find-VcRuntimeDir {
    $candidates = @()
    if ($env:VCToolsRedistDir) {
        $candidates += (Join-Path $env:VCToolsRedistDir 'x64\Microsoft.VC143.CRT')
    }
    $vsRoots = @(
        (Join-Path $env:ProgramFiles 'Microsoft Visual Studio'),
        (Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio')
    )
    foreach ($root in $vsRoots) {
        if (-not (Test-Path $root)) { continue }
        foreach ($year in Get-ChildItem $root -Directory -ErrorAction SilentlyContinue) {
            foreach ($edition in Get-ChildItem $year.FullName -Directory -ErrorAction SilentlyContinue) {
                $redist = Join-Path $edition.FullName 'VC\Redist\MSVC'
                if (-not (Test-Path $redist)) { continue }
                foreach ($version in Get-ChildItem $redist -Directory -ErrorAction SilentlyContinue |
                    Sort-Object Name -Descending) {
                    $candidates += (Join-Path $version.FullName 'x64\Microsoft.VC143.CRT')
                }
            }
        }
    }
    foreach ($candidate in $candidates) {
        if (Test-Path (Join-Path $candidate 'vcruntime140.dll')) {
            return $candidate
        }
    }
    throw 'Microsoft VC++ runtime redistributable DLLs were not found. Install the Visual Studio C++ workload.'
}

$vcRuntimeDir = Find-VcRuntimeDir

if (-not (Test-Path $exe)) {
    throw "$exe is missing. Run cargo build --release first."
}
if (-not $ffmpegBin -or -not (Test-Path $ffmpegBin)) {
    throw 'FfmpegDir is not set (or has no bin directory). A dynamic build requires the DLLs.'
}

# Guard against deleting the wrong directory by accident.
$resolvedDist = [System.IO.Path]::GetFullPath($distRoot)
if ($resolvedDist -ne (Join-Path ([System.IO.Path]::GetFullPath($root)) 'dist')) {
    throw "Unexpected dist path: $resolvedDist"
}
if (Test-Path $outDir) {
    Remove-Item -LiteralPath $outDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

Copy-Item -LiteralPath $exe -Destination (Join-Path $outDir 'H264toAVI.exe')
Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination (Join-Path $outDir 'README.md') -ErrorAction SilentlyContinue
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $outDir 'LICENSE.txt') -ErrorAction SilentlyContinue
Copy-Item -LiteralPath (Join-Path $root 'CODE_SIGNING_POLICY.md') -Destination $outDir -ErrorAction SilentlyContinue
Copy-Item -LiteralPath (Join-Path $root 'PRIVACY.md') -Destination $outDir -ErrorAction SilentlyContinue
Copy-Item -LiteralPath (Join-Path $root 'SECURITY.md') -Destination $outDir -ErrorAction SilentlyContinue
$docsOut = Join-Path $outDir 'docs'
New-Item -ItemType Directory -Force -Path $docsOut | Out-Null
Copy-Item -Path (Join-Path $root 'docs\*') -Destination $docsOut -ErrorAction SilentlyContinue

# ez-ffmpeg links all seven libraries, so their DLLs must sit next to the exe
# (or be on PATH). Names are versioned, so copy them by pattern.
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
        throw "No DLL matching $pattern was found in $ffmpegBin"
    }
    foreach ($file in $dll) {
        Copy-Item -LiteralPath $file.FullName -Destination $outDir
        $copied += $file.Name
    }
}

# Rust's MSVC target imports VCRUNTIME140.dll. Windows 10/11 does not guarantee
# the VC++ redistributable on a clean installation, so ship the app-local
# runtime DLLs next to the executable.
foreach ($dllName in 'vcruntime140.dll', 'vcruntime140_1.dll') {
    $source = Join-Path $vcRuntimeDir $dllName
    if (-not (Test-Path -LiteralPath $source)) {
        throw "VC++ runtime DLL not found: $source"
    }
    Copy-Item -LiteralPath $source -Destination $outDir
    $copied += $dllName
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

Application: MIT; source code is in the project repository.
FFmpeg: GPL v3 (a full shared build with libx264/libmp3lame is used).
FFmpeg source: https://ffmpeg.org / https://github.com/FFmpeg/FFmpeg
FFmpeg build: https://www.gyan.dev/ffmpeg/builds/

The FFmpeg DLLs in this folder are separate FFmpeg components.
When redistributing the application, comply with the FFmpeg GPL v3 license and
the licenses of the third-party libraries included in the FFmpeg build.

vcruntime140.dll and vcruntime140_1.dll are the Microsoft Visual C++ Runtime,
redistributed app-local under the Microsoft Visual Studio license terms:
https://visualstudio.microsoft.com/license-terms/
'@ | Set-Content -LiteralPath (Join-Path $outDir 'THIRD_PARTY_NOTICES.txt') -Encoding UTF8

$hashLines = Get-ChildItem -LiteralPath $outDir -File |
    Where-Object Name -ne 'SHA256SUMS.txt' |
    ForEach-Object {
        $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
        "$hash  $($_.Name)"
    }
$hashLines | Set-Content -LiteralPath (Join-Path $outDir 'SHA256SUMS.txt') -Encoding ASCII

Write-Host "Done: $outDir" -ForegroundColor Green
Get-ChildItem -LiteralPath $outDir -File |
    Measure-Object Length -Sum |
    ForEach-Object { "Files: $($_.Count), total: $([math]::Round($_.Sum / 1MB, 1)) MB" }

if ($Zip) {
    $zipPath = Join-Path $distRoot 'H264toAVI-win64.zip'
    if (Test-Path $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
    Compress-Archive -Path (Join-Path $outDir '*') -DestinationPath $zipPath -CompressionLevel Optimal
    Write-Host "Archive: $zipPath" -ForegroundColor Green
}
