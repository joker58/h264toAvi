//! Application errors.
//!
//! This module keeps `converter` independent of egui and gives the UI a ready
//! human-readable message. Every variant is `Send + Sync`, so errors can cross
//! the background-thread channel safely.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// Every error the application can display.
#[derive(Debug)]
pub enum AppError {
    /// The selected input does not exist (for example, it was removed after the dialog).
    InputNotFound(PathBuf),

    /// Input metadata could not be read.
    InputRead { path: PathBuf, source: io::Error },

    /// The extension is not one of the supported containers.
    UnsupportedInputExtension {
        path: PathBuf,
        supported: &'static str,
    },

    /// The output file must use the `.avi` extension.
    OutputMustBeAvi(PathBuf),

    /// The source and destination point to the same file.
    SameInputOutput(PathBuf),

    /// The destination directory does not exist.
    OutputDirectoryMissing(PathBuf),

    /// The path cannot be passed to FFmpeg as UTF-8.
    NonUtf8Path(PathBuf),

    /// The input has no video stream.
    NoVideoStream(PathBuf),

    /// Stream copy supports only H.264 and MPEG-4 Part 2.
    CopyUnsupported { codec: String },

    /// The linked FFmpeg build has no required encoder.
    EncoderUnavailable(&'static str),

    /// Any libav*/ez-ffmpeg error with the pipeline stage attached.
    Ffmpeg {
        stage: &'static str,
        details: String,
    },

    /// A filesystem error (create/remove/rename).
    Io {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },

    /// The user pressed Cancel or closed the window while a job was running.
    Cancelled,

    /// An unexpected internal error (for example, a worker-thread panic).
    Internal(String),
}

impl AppError {
    /// Cancellation is shown neutrally in the UI, not as a red failure.
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputNotFound(path) => {
                write!(f, "File not found: {}", path.display())
            }
            Self::InputRead { path, source } => {
                write!(f, "Could not read \"{}\": {source}", path.display())
            }
            Self::UnsupportedInputExtension { path, supported } => write!(
                f,
                "Unsupported extension \"{}\". Supported: {supported}",
                path.extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("<no extension>")
            ),
            Self::OutputMustBeAvi(path) => {
                write!(
                    f,
                    "The output file must use the .avi extension: {}",
                    path.display()
                )
            }
            Self::SameInputOutput(path) => write!(
                f,
                "The input and output files are the same. Choose another name: {}",
                path.display()
            ),
            Self::OutputDirectoryMissing(path) => {
                write!(f, "The output directory does not exist: {}", path.display())
            }
            Self::NonUtf8Path(path) => write!(
                f,
                "The path contains characters that cannot be passed to FFmpeg: {}",
                path.display()
            ),
            Self::NoVideoStream(path) => {
                write!(f, "The input has no video stream: {}", path.display())
            }
            Self::CopyUnsupported { codec } => write!(
                f,
                "Video stream copy is supported only for H.264 and MPEG-4 Part 2. \
                 The input codec is \"{codec}\"; choose re-encoding instead."
            ),
            Self::EncoderUnavailable(name) => write!(
                f,
                "This FFmpeg build has no \"{name}\" encoder. \
                 A build with libx264 and libmp3lame is required (for example, a full build)."
            ),
            Self::Ffmpeg { stage, details } => {
                write!(f, "FFmpeg error during \"{stage}\": {details}")
            }
            Self::Io {
                action,
                path,
                source,
            } => write!(f, "{action} \"{}\": {source}", path.display()),
            Self::Cancelled => f.write_str("Conversion cancelled by the user"),
            Self::Internal(message) => write!(f, "Internal error: {message}"),
        }
    }
}

impl Error for AppError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InputRead { source, .. } | Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
