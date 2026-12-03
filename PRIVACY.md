# Privacy policy

H.264 to AVI Converter is an offline Windows application.

## Data processing

- The application reads only the media files selected by the user.
- Conversion happens locally on the user's computer using bundled FFmpeg
  libraries.
- Files are never uploaded to a server.
- The application contains no telemetry, analytics, advertising or account
  system.
- No network connection is required for normal operation.

## Local log

Diagnostic information is written locally to:

```text
%LOCALAPPDATA%\H264toAVI\logs\app.log
```

The log can contain file paths, FFmpeg diagnostics and application errors. It is
never transmitted automatically. The **Diagnostics** button copies the log tail
to the clipboard and opens the log location so the user can decide whether to
share it.

## Third-party components

FFmpeg is used as a dynamically linked library and runs locally. It does not
receive data from the application's network (the application has no such
feature). FFmpeg and its third-party libraries have their own licenses; see
`FFMPEG-LICENSE.txt` and `THIRD_PARTY_NOTICES.txt` in the portable archive.

## Contact

Questions about privacy can be filed in the repository issue tracker:
https://github.com/joker58/h264toAvi/issues
