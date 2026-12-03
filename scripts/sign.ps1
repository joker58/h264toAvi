<#
.SYNOPSIS
    Signs H264toAVI.exe with Authenticode.

.DESCRIPTION
    Uses signtool.exe from the Windows SDK. Provide either a PFX file or a
    certificate thumbprint from the CurrentUser/LocalMachine store.
    A trusted OV/EV code-signing certificate is required for public releases;
    a self-signed certificate is useful only for local pipeline testing.

.PARAMETER Exe
    Path to the executable to sign.

.PARAMETER Pfx
    PFX/P12 file with a code-signing certificate and private key.
    Falls back to $env:H264TOAVI_SIGN_PFX.

.PARAMETER Password
    PFX password. Falls back to $env:H264TOAVI_SIGN_PASSWORD.

.PARAMETER Thumbprint
    SHA-1 thumbprint of an installed code-signing certificate.
    Falls back to $env:H264TOAVI_SIGN_THUMBPRINT.

.PARAMETER TimestampUrl
    RFC 3161 timestamp server. Default: http://timestamp.digicert.com

.PARAMETER SkipTimestamp
    Do not timestamp. Useful for local/self-signed test signatures.

.EXAMPLE
    .\scripts\sign.ps1 -Exe .\target\release\h264-to-avi.exe `
        -Pfx .\secrets\codesign.pfx -Password $env:CERT_PASSWORD

.EXAMPLE
    .\scripts\sign.ps1 -Exe .\dist\H264toAVI-win64\H264toAVI.exe `
        -Thumbprint 0123456789ABCDEF...
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Exe,

    [string]$Pfx = $env:H264TOAVI_SIGN_PFX,
    [string]$Password = $env:H264TOAVI_SIGN_PASSWORD,
    [string]$Thumbprint = $env:H264TOAVI_SIGN_THUMBPRINT,
    [string]$TimestampUrl = 'http://timestamp.digicert.com',
    [switch]$SkipTimestamp
)

$ErrorActionPreference = 'Stop'

function Find-SignTool {
    $kitRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $tool = Get-ChildItem $kitRoot -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
    if (-not $tool) {
        throw 'signtool.exe was not found. Install the Windows 10/11 SDK.'
    }
    return $tool.FullName
}

$exePath = (Resolve-Path -LiteralPath $Exe).Path
if (-not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
    throw "Executable not found: $exePath"
}
if (-not $Pfx -and -not $Thumbprint) {
    throw 'Provide -Pfx or -Thumbprint (or set H264TOAVI_SIGN_PFX / H264TOAVI_SIGN_THUMBPRINT).'
}
if ($Pfx -and -not (Test-Path -LiteralPath $Pfx -PathType Leaf)) {
    throw "PFX file not found: $Pfx"
}

$signtool = Find-SignTool
$arguments = @('sign', '/fd', 'SHA256', '/d', 'H.264 to AVI Converter',
    '/du', 'https://github.com/joker58/h264toAvi')

if ($Pfx) {
    $arguments += @('/f', (Resolve-Path -LiteralPath $Pfx).Path)
    if ($Password) {
        $arguments += @('/p', $Password)
    }
} else {
    $arguments += @('/sha1', $Thumbprint)
}

if (-not $SkipTimestamp) {
    $arguments += @('/tr', $TimestampUrl, '/td', 'SHA256')
}
$arguments += $exePath

Write-Host "Signing: $exePath" -ForegroundColor Cyan
& $signtool @arguments
if ($LASTEXITCODE -ne 0) {
    throw "signtool failed with exit code $LASTEXITCODE"
}

$signature = Get-AuthenticodeSignature -LiteralPath $exePath
Write-Host "Signature status: $($signature.Status)"
if ($signature.SignerCertificate) {
    Write-Host "Signer: $($signature.SignerCertificate.Subject)"
}
if ($signature.Status -ne 'Valid') {
    Write-Warning @'
The signature exists, but Windows does not trust its chain. This is expected
for a self-signed test certificate. A public release needs a trusted OV/EV
code-signing certificate; otherwise SmartScreen will still warn.
'@
}
