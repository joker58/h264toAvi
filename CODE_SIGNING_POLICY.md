# Code signing policy

**Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).**

This policy covers the Windows executable and portable archive published for
H.264 to AVI Converter. The application is an open-source project under the MIT
license and does not contain proprietary components.

## What is signed

- `H264toAVI.exe`, built from the source in this repository.
- The Windows build produced by the GitHub Actions workflow in
  `.github/workflows/windows-ci.yml`.
- Third-party FFmpeg DLLs included in the portable archive are upstream
  components and are not signed by this project or by SignPath.

## Team and roles

This is currently a single-maintainer project.

| Role | Member |
|---|---|
| Author / committer | [@joker58](https://github.com/joker58) |
| Reviewer | [@joker58](https://github.com/joker58) |
| Approver for signing requests | [@joker58](https://github.com/joker58) |

Multi-factor authentication is required on the GitHub account used to approve
signing requests. Every release binary must be produced by the public GitHub
Actions workflow from the tagged source revision; local binaries are not
submitted for signing.

## Build and release process

1. A maintainer creates a version tag.
2. The Windows CI workflow builds the executable and portable archive.
3. The workflow records SHA-256 checksums for every distributed file.
4. The approver reviews the workflow run and approves the SignPath signing
   request.
5. Only the artifact produced by the reviewed workflow is published.

## Privacy

The application does not send files, logs or telemetry to the developer or to
any third party. It runs offline and processes media locally. The optional log
file is stored on the user's computer and is only opened or copied when the user
clicks **Diagnostics**. See [PRIVACY.md](PRIVACY.md) for details.

## Security

- No malware, potentially unwanted software or system modification.
- No installer and no background service.
- No network access is required for conversion.
- Report security issues as described in [SECURITY.md](SECURITY.md).

## Verification

Users can verify the signature from PowerShell:

```powershell
Get-AuthenticodeSignature .\H264toAVI.exe | Format-List Status, SignerCertificate
```

A valid SignPath Foundation signature shows a trusted chain and a signer
certificate issued to SignPath Foundation. The exact publisher identity is
defined by the certificate attached to the release artifact.

## Contact

Repository owner: [@joker58](https://github.com/joker58)  
Project: https://github.com/joker58/h264toAvi
