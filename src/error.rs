//! Ошибки приложения.
//!
//! Отдельный модуль нужен, чтобы `converter` не зависел от egui, а UI получал
//! уже готовое человекочитаемое сообщение. Все варианты `Send + Sync`, поэтому
//! ошибку можно передавать из фонового потока в UI через канал.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

/// Все ошибки, которые может показать приложение.
#[derive(Debug)]
pub enum AppError {
    /// Пользователь выбрал несуществующий файл (например, файл удалили после диалога).
    InputNotFound(PathBuf),

    /// Не удалось прочитать метаданные входного файла.
    InputRead { path: PathBuf, source: io::Error },

    /// Расширение не входит в список поддерживаемых контейнеров.
    UnsupportedInputExtension {
        path: PathBuf,
        supported: &'static str,
    },

    /// Выходной файл должен иметь расширение `.avi`.
    OutputMustBeAvi(PathBuf),

    /// Нельзя перезаписывать исходник результатом.
    SameInputOutput(PathBuf),

    /// Папки для сохранения не существует (её могли удалить после диалога).
    OutputDirectoryMissing(PathBuf),

    /// Путь невозможно передать в FFmpeg как UTF-8.
    NonUtf8Path(PathBuf),

    /// Во входном файле нет видеодорожки.
    NoVideoStream(PathBuf),

    /// Режим copy поддерживает только H.264 и MPEG-4 Part 2.
    CopyUnsupported { codec: String },

    /// В конкретной сборке FFmpeg отсутствует нужный энкодер.
    EncoderUnavailable(&'static str),

    /// Любая ошибка libav*/ez-ffmpeg с указанием этапа.
    Ffmpeg {
        stage: &'static str,
        details: String,
    },

    /// Ошибка файловой системы (создание/удаление/переименование).
    Io {
        action: &'static str,
        path: PathBuf,
        source: io::Error,
    },

    /// Пользователь нажал «Отмена» или закрыл окно во время работы.
    Cancelled,

    /// Непредвиденная внутренняя ошибка (например, паника рабочего потока).
    Internal(String),
}

impl AppError {
    /// Удобно для UI: отмену не нужно рисовать красным как сбой.
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputNotFound(path) => {
                write!(f, "Файл не найден: {}", path.display())
            }
            Self::InputRead { path, source } => {
                write!(f, "Не удалось прочитать «{}»: {source}", path.display())
            }
            Self::UnsupportedInputExtension { path, supported } => write!(
                f,
                "Неподдерживаемое расширение «{}». Поддерживаются: {supported}",
                path.extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("<без расширения>")
            ),
            Self::OutputMustBeAvi(path) => {
                write!(
                    f,
                    "Выходной файл должен иметь расширение .avi: {}",
                    path.display()
                )
            }
            Self::SameInputOutput(path) => write!(
                f,
                "Исходный и выходной файлы совпадают. Выберите другое имя: {}",
                path.display()
            ),
            Self::OutputDirectoryMissing(path) => {
                write!(f, "Папка для сохранения не существует: {}", path.display())
            }
            Self::NonUtf8Path(path) => write!(
                f,
                "Путь содержит символы, которые нельзя передать в FFmpeg: {}",
                path.display()
            ),
            Self::NoVideoStream(path) => {
                write!(f, "Во входном файле нет видеодорожки: {}", path.display())
            }
            Self::CopyUnsupported { codec } => write!(
                f,
                "Копирование видео поддерживается только для H.264 и MPEG-4 Part 2. \
                 Во входном файле кодек «{codec}» — выберите перекодирование."
            ),
            Self::EncoderUnavailable(name) => write!(
                f,
                "В этой сборке FFmpeg отсутствует кодировщик «{name}». \
                 Нужна сборка с libx264 и libmp3lame (например, full build)."
            ),
            Self::Ffmpeg { stage, details } => {
                write!(f, "FFmpeg, этап «{stage}»: {details}")
            }
            Self::Io {
                action,
                path,
                source,
            } => write!(f, "{action} «{}»: {source}", path.display()),
            Self::Cancelled => f.write_str("Конвертация отменена пользователем"),
            Self::Internal(message) => write!(f, "Внутренняя ошибка: {message}"),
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
