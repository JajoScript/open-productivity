// SPDX-License-Identifier: GPL-3.0-or-later

//! Every user-facing string. Translation arrives in slice 03.

use std::path::Path;

use open_productivity_core::{DatabaseError, WorkspaceError};

pub const APP_TITLE: &str = "Open Productivity";
pub const WELCOME_TITLE: &str = "Bienvenido a Open Productivity";
pub const WELCOME_BODY: &str =
    "Todo se guarda en la carpeta que elijas: tus notas, adjuntos y datos viajan con ella.";
pub const CREATE_WORKSPACE: &str = "Crear workspace";
pub const OPEN_WORKSPACE: &str = "Abrir workspace";
pub const CHANGE_WORKSPACE: &str = "Cambiar de workspace";
pub const PATH_LABEL: &str = "Ruta";
pub const PICKER_PROMPT: &str = "Elegir carpeta";

pub fn workspace_error(err: &WorkspaceError) -> String {
    match err {
        WorkspaceError::NotFound(p) => format!("No se encontró la carpeta {}.", p.display()),
        WorkspaceError::NotEmpty(p) => format!(
            "La carpeta {} ya tiene otros archivos. Elige una carpeta vacía o un workspace existente.",
            p.display()
        ),
        WorkspaceError::NotAWorkspace(p) => format!(
            "La carpeta {} no es un workspace. Para crear uno nuevo, usa «{CREATE_WORKSPACE}».",
            p.display()
        ),
        WorkspaceError::NewerFormat { .. } => {
            "Este workspace fue creado por una versión más nueva de Open Productivity. Actualiza la aplicación para abrirlo.".into()
        }
        WorkspaceError::Invalid(detail) => format!(
            "El archivo workspace.json de la carpeta no se puede leer ({detail}). No se modificó nada."
        ),
        WorkspaceError::Io(e) => format!("No se pudo acceder a la carpeta: {e}"),
    }
}

pub fn database_error(err: &DatabaseError) -> String {
    match err {
        DatabaseError::NewerSchema { .. } => {
            "La base de datos de este workspace en este equipo es de una versión más nueva de Open Productivity. Actualiza la aplicación.".into()
        }
        DatabaseError::Sqlite(e) => format!("No se pudo abrir la base de datos de este equipo: {e}"),
        DatabaseError::Io(e) => format!("No se pudo preparar la base de datos de este equipo: {e}"),
    }
}

pub fn preferences_not_saved(detail: &std::io::Error) -> String {
    format!(
        "El workspace está abierto, pero no se pudo guardar para abrirlo la próxima vez: {detail}"
    )
}

pub fn last_workspace_failed(path: &Path, reason: &str) -> String {
    let path = path.display().to_string();
    // Most reasons already name the folder.
    if reason.contains(&path) {
        format!("No se pudo abrir el último workspace. {reason}")
    } else {
        format!("No se pudo abrir el último workspace ({path}). {reason}")
    }
}

pub const PICKER_FAILED: &str =
    "No se pudo abrir el selector de carpetas. Escribe la ruta de la carpeta.";
pub const PATH_PLACEHOLDER: &str = "Ruta de la carpeta";
pub const PATH_EMPTY: &str = "Escribe la ruta de la carpeta.";
pub const PATH_NO_HOME: &str =
    "No se pudo determinar tu carpeta personal. Escribe la ruta completa.";

pub fn path_not_absolute(path: &str) -> String {
    format!("La ruta «{path}» no es absoluta. Escribe la ruta completa de la carpeta.")
}
