//! Application errors.
//!
//! This module keeps `converter` independent of egui and gives the UI a ready
//! human-readable message. Every variant is `Send + Sync`, so errors can cross
//! the background-thread channel safely. `localized()` renders an error in the
//! active UI language; `Display` stays English for logs and tests.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::i18n::Language;

/// Every error the application can display.
#[derive(Debug)]
pub enum AppError {
    /// No source or destination has been selected yet.
    MissingSelection,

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

    /// Render this error in the active interface language.
    pub fn localized(&self, language: Language) -> String {
        match self {
            Self::MissingSelection => match language {
                Language::English => {
                    "Select a source file and an output location first.".to_owned()
                }
                Language::Spanish => {
                    "Seleccione primero un archivo de origen y un destino.".to_owned()
                }
                Language::Portuguese => {
                    "Selecione primeiro um arquivo de origem e um destino.".to_owned()
                }
            },
            Self::InputNotFound(path) => match language {
                Language::English => format!("File not found: {}", path.display()),
                Language::Spanish => format!("No se encontró el archivo: {}", path.display()),
                Language::Portuguese => format!("Arquivo não encontrado: {}", path.display()),
            },
            Self::InputRead { path, source } => match language {
                Language::English => {
                    format!("Could not read \"{}\": {source}", path.display())
                }
                Language::Spanish => {
                    format!("No se pudo leer \"{}\": {source}", path.display())
                }
                Language::Portuguese => {
                    format!("Não foi possível ler \"{}\": {source}", path.display())
                }
            },
            Self::UnsupportedInputExtension { path, supported } => {
                let extension =
                    path.extension()
                        .and_then(|value| value.to_str())
                        .unwrap_or(match language {
                            Language::English => "<no extension>",
                            Language::Spanish => "<sin extensión>",
                            Language::Portuguese => "<sem extensão>",
                        });
                match language {
                    Language::English => {
                        format!("Unsupported extension \"{extension}\". Supported: {supported}")
                    }
                    Language::Spanish => format!(
                        "Extensión no compatible \"{extension}\". Formatos admitidos: {supported}"
                    ),
                    Language::Portuguese => format!(
                        "Extensão não suportada \"{extension}\". Formatos suportados: {supported}"
                    ),
                }
            }
            Self::OutputMustBeAvi(path) => match language {
                Language::English => {
                    format!(
                        "The output file must use the .avi extension: {}",
                        path.display()
                    )
                }
                Language::Spanish => {
                    format!(
                        "El archivo de salida debe usar la extensión .avi: {}",
                        path.display()
                    )
                }
                Language::Portuguese => {
                    format!(
                        "O arquivo de saída deve usar a extensão .avi: {}",
                        path.display()
                    )
                }
            },
            Self::SameInputOutput(path) => match language {
                Language::English => format!(
                    "The input and output files are the same. Choose another name: {}",
                    path.display()
                ),
                Language::Spanish => format!(
                    "Los archivos de origen y destino son el mismo. Elija otro nombre: {}",
                    path.display()
                ),
                Language::Portuguese => format!(
                    "Os arquivos de origem e destino são o mesmo. Escolha outro nome: {}",
                    path.display()
                ),
            },
            Self::OutputDirectoryMissing(path) => match language {
                Language::English => {
                    format!("The output directory does not exist: {}", path.display())
                }
                Language::Spanish => {
                    format!("La carpeta de destino no existe: {}", path.display())
                }
                Language::Portuguese => {
                    format!("A pasta de destino não existe: {}", path.display())
                }
            },
            Self::NonUtf8Path(path) => match language {
                Language::English => format!(
                    "The path contains characters that cannot be passed to FFmpeg: {}",
                    path.display()
                ),
                Language::Spanish => format!(
                    "La ruta contiene caracteres que no se pueden pasar a FFmpeg: {}",
                    path.display()
                ),
                Language::Portuguese => format!(
                    "O caminho contém caracteres que não podem ser passados ao FFmpeg: {}",
                    path.display()
                ),
            },
            Self::NoVideoStream(path) => match language {
                Language::English => {
                    format!("The input has no video stream: {}", path.display())
                }
                Language::Spanish => {
                    format!("La entrada no tiene pista de vídeo: {}", path.display())
                }
                Language::Portuguese => {
                    format!("A entrada não tem faixa de vídeo: {}", path.display())
                }
            },
            Self::CopyUnsupported { codec } => match language {
                Language::English => format!(
                    "Video stream copy is supported only for H.264 and MPEG-4 Part 2. \
                     The input codec is \"{codec}\"; choose re-encoding instead."
                ),
                Language::Spanish => format!(
                    "La copia del flujo de vídeo solo es compatible con H.264 y MPEG-4 Part 2. \
                     El códec de entrada es \"{codec}\"; elija recodificar."
                ),
                Language::Portuguese => format!(
                    "A cópia do fluxo de vídeo só é compatível com H.264 e MPEG-4 Part 2. \
                     O codec de entrada é \"{codec}\"; escolha recodificar."
                ),
            },
            Self::EncoderUnavailable(name) => match language {
                Language::English => format!(
                    "This FFmpeg build has no \"{name}\" encoder. \
                     A build with libx264 and libmp3lame is required (for example, a full build)."
                ),
                Language::Spanish => format!(
                    "Esta compilación de FFmpeg no tiene el codificador \"{name}\". \
                     Se requiere una compilación con libx264 y libmp3lame (por ejemplo, una full build)."
                ),
                Language::Portuguese => format!(
                    "Esta compilação do FFmpeg não tem o codificador \"{name}\". \
                     É necessária uma compilação com libx264 e libmp3lame (por exemplo, uma full build)."
                ),
            },
            Self::Ffmpeg { stage, details } => {
                let stage = localize_stage(stage, language);
                match language {
                    Language::English => {
                        format!("FFmpeg error during \"{stage}\": {details}")
                    }
                    Language::Spanish => {
                        format!("Error de FFmpeg durante \"{stage}\": {details}")
                    }
                    Language::Portuguese => {
                        format!("Erro do FFmpeg durante \"{stage}\": {details}")
                    }
                }
            }
            Self::Io {
                action,
                path,
                source,
            } => {
                let action = localize_action(action, language);
                match language {
                    Language::English => format!("{action} \"{}\": {source}", path.display()),
                    Language::Spanish => format!("{action} \"{}\": {source}", path.display()),
                    Language::Portuguese => format!("{action} \"{}\": {source}", path.display()),
                }
            }
            Self::Cancelled => match language {
                Language::English => "Conversion cancelled by the user".to_owned(),
                Language::Spanish => "Conversión cancelada por el usuario".to_owned(),
                Language::Portuguese => "Conversão cancelada pelo usuário".to_owned(),
            },
            Self::Internal(message) => match language {
                Language::English => format!("Internal error: {message}"),
                Language::Spanish => format!("Error interno: {message}"),
                Language::Portuguese => format!("Erro interno: {message}"),
            },
        }
    }
}

fn localize_stage(stage: &'static str, language: Language) -> &'static str {
    match (stage, language) {
        ("input analysis", Language::Spanish) => "análisis de entrada",
        ("input analysis", Language::Portuguese) => "análise da entrada",
        ("audio stream lookup", Language::Spanish) => "búsqueda de la pista de audio",
        ("audio stream lookup", Language::Portuguese) => "busca da faixa de áudio",
        ("encoder setup", Language::Spanish) => "configuración del codificador",
        ("encoder setup", Language::Portuguese) => "configuração do codificador",
        ("encoder start", Language::Spanish) => "inicio del codificador",
        ("encoder start", Language::Portuguese) => "início do codificador",
        ("encoding", Language::Spanish) => "codificación",
        ("encoding", Language::Portuguese) => "codificação",
        _ => stage,
    }
}

fn localize_action(action: &'static str, language: Language) -> &'static str {
    match (action, language) {
        ("could not remove the old temporary file", Language::Spanish) => {
            "No se pudo eliminar el archivo temporal antiguo"
        }
        ("could not remove the old temporary file", Language::Portuguese) => {
            "Não foi possível remover o arquivo temporário antigo"
        }
        ("could not verify the output", Language::Spanish) => "No se pudo verificar el resultado",
        ("could not verify the output", Language::Portuguese) => {
            "Não foi possível verificar o resultado"
        }
        ("could not overwrite the existing file", Language::Spanish) => {
            "No se pudo sobrescribir el archivo existente"
        }
        ("could not overwrite the existing file", Language::Portuguese) => {
            "Não foi possível sobrescrever o arquivo existente"
        }
        ("could not rename the completed file", Language::Spanish) => {
            "No se pudo renombrar el archivo final"
        }
        ("could not rename the completed file", Language::Portuguese) => {
            "Não foi possível renomear o arquivo concluído"
        }
        _ => action,
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.localized(Language::English))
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
