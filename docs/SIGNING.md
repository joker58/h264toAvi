# Code signing

`H264toAVI.exe` embeds a Windows icon and VERSIONINFO metadata:

- FileDescription: `H.264 to AVI Converter for Windows`
- ProductName: `H.264 to AVI Converter`
- CompanyName: `joker58`
- FileVersion/ProductVersion: the Cargo package version
- OriginalFilename: `H264toAVI.exe`

The executable can be signed with `scripts/sign.ps1`.

## Public releases: use a trusted certificate

Windows SmartScreen only trusts signatures chained to a publicly trusted
certificate. For a public release you need an **OV or EV code-signing
certificate** from a commercial CA. A self-signed certificate is suitable only
for testing the signing pipeline; it does **not** make SmartScreen trust the
binary.

Never commit a PFX/P12 file or its password. The `*.pfx`, `*.p12` and `.secrets/`
patterns are ignored by Git.

## Sign with a PFX

```powershell
$env:H264TOAVI_SIGN_PFX = "C:\secure\codesign.pfx"
$env:H264TOAVI_SIGN_PASSWORD = "<password>"
.\scripts\build.ps1 -FfmpegDir C:\ffmpeg -Sign -Package
```

The build script signs `target\release\h264-to-avi.exe` **before** copying it to
`dist\H264toAVI-win64`, so the portable archive contains the signed executable.

Alternatively, sign an existing file:

```powershell
.\scripts\sign.ps1 -Exe .\dist\H264toAVI-win64\H264toAVI.exe `
  -Pfx C:\secure\codesign.pfx -Password $env:H264TOAVI_SIGN_PASSWORD
```

## Sign with an installed certificate

```powershell
$env:H264TOAVI_SIGN_THUMBPRINT = "0123456789ABCDEF..."
.\scripts\build.ps1 -FfmpegDir C:\ffmpeg -Sign -Package
```

## Timestamping

By default `sign.ps1` uses the DigiCert RFC 3161 timestamp server. Timestamping
keeps the signature valid after the certificate expires. For a local
self-signed test you can pass `-SkipTimestamp`.

## Verify

```powershell
Get-AuthenticodeSignature .\dist\H264toAVI-win64\H264toAVI.exe |
  Format-List Status, StatusMessage, SignerCertificate

signtool verify /pa /all /v .\dist\H264toAVI-win64\H264toAVI.exe
```

`Status` is `Valid` only when the certificate chain is trusted by Windows.
A self-signed development signature reports `UnknownError` or an untrusted-root
status even though the file contains a signature.

## SmartScreen reputation

A new OV certificate does not give instant SmartScreen reputation. Reputation is
built over time; an EV certificate may shorten the process. Submit the signed
release for malware scanning and keep the binary hash stable.

## Current release status

A local self-signed certificate was used to validate the signing pipeline and
the version/icon resources. The published **0.7.0** release is unsigned while
the SignPath Foundation application is pending. It is accompanied by a SHA-256
checksum and a SmartScreen warning. Shipping the self-signed development binary
as a production release would still show an unknown publisher, so it is not
published.

After SignPath approval, the 0.6.0 source will be rebuilt and signed through
SignPath, and the unsigned asset will be replaced or superseded by a signed
release.
