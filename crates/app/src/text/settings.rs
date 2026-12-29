// SPDX-License-Identifier: GPL-3.0-or-later

//! The sidebar and the settings.

use super::pick;
use open_productivity_core::Language;

pub fn nav_home(l: Language) -> &'static str {
    pick(l, "Inicio", "Home")
}

pub fn nav_settings(l: Language) -> &'static str {
    pick(l, "Configuración", "Settings")
}

pub fn nav_label(l: Language) -> &'static str {
    pick(l, "Secciones", "Sections")
}

pub fn sidebar_collapse(l: Language) -> &'static str {
    pick(l, "Contraer barra lateral", "Collapse sidebar")
}

pub fn sidebar_expand(l: Language) -> &'static str {
    pick(l, "Expandir barra lateral", "Expand sidebar")
}

pub fn settings_title(l: Language) -> &'static str {
    nav_settings(l)
}

pub fn group_device(l: Language) -> &'static str {
    pick(l, "Este equipo", "This computer")
}

pub fn group_device_note(l: Language) -> &'static str {
    pick(
        l,
        "Se queda en este equipo, para cualquier workspace.",
        "Stays on this computer, for any workspace.",
    )
}

pub fn group_workspace(l: Language) -> &'static str {
    pick(l, "Este workspace", "This workspace")
}

pub fn group_workspace_note(l: Language) -> &'static str {
    pick(
        l,
        "Viaja con la carpeta del workspace.",
        "Travels with the workspace folder.",
    )
}

pub fn language_label(l: Language) -> &'static str {
    pick(l, "Idioma", "Language")
}

pub fn language_description(l: Language) -> &'static str {
    pick(
        l,
        "El idioma de toda la interfaz. «Sistema» usa el de este equipo.",
        "The language of the whole interface. “System” uses this computer's.",
    )
}

pub fn system_option(l: Language) -> &'static str {
    pick(l, "Sistema", "System")
}

/// Language names are never translated.
pub fn language_name(language: Language) -> &'static str {
    match language {
        Language::Es => "Español",
        Language::En => "English",
    }
}

pub fn theme_label(l: Language) -> &'static str {
    pick(l, "Tema", "Theme")
}

pub fn theme_description(l: Language) -> &'static str {
    pick(
        l,
        "Claro, oscuro o el que use el sistema.",
        "Light, dark or the one the system uses.",
    )
}

pub fn theme_light(l: Language) -> &'static str {
    pick(l, "Claro", "Light")
}

pub fn theme_dark(l: Language) -> &'static str {
    pick(l, "Oscuro", "Dark")
}

pub fn motion_label(l: Language) -> &'static str {
    pick(l, "Movimiento", "Motion")
}

pub fn motion_description(l: Language) -> &'static str {
    pick(
        l,
        "«Detenido» deja quieto el campo de cuadrados. «Sistema» sigue lo que pida este equipo.",
        "“Still” keeps the field of squares still. “System” follows what this computer asks for.",
    )
}

pub fn motion_still(l: Language) -> &'static str {
    pick(l, "Detenido", "Still")
}

pub fn first_day_label(l: Language) -> &'static str {
    pick(l, "Primer día de la semana", "First day of the week")
}

pub fn first_day_description(l: Language) -> &'static str {
    pick(
        l,
        "Con qué día empieza la semana en este workspace.",
        "Which day the week starts on in this workspace.",
    )
}

pub fn week_preview(l: Language) -> &'static str {
    pick(l, "Así se ve la semana", "How the week looks")
}

pub fn export_label(l: Language) -> &'static str {
    pick(l, "Exportar tareas", "Export tasks")
}

pub fn export_description(l: Language) -> &'static str {
    pick(
        l,
        "Todas las tareas y grupos en un archivo JSON. No cambia nada en el workspace.",
        "All the tasks and groups in a JSON file. Nothing in the workspace changes.",
    )
}

pub fn export_button(l: Language) -> &'static str {
    pick(l, "Exportar…", "Export…")
}

pub fn export_path_placeholder(l: Language) -> &'static str {
    pick(l, "Ruta del archivo", "File path")
}

pub fn export_save(l: Language) -> &'static str {
    pick(l, "Guardar", "Save")
}

pub fn export_cancel(l: Language) -> &'static str {
    pick(l, "Cancelar", "Cancel")
}

/// Beside the field, when the file is already there.
pub fn export_replace_note(l: Language) -> &'static str {
    pick(
        l,
        "Ya existe un archivo con ese nombre. Pulsa Guardar de nuevo para reemplazarlo.",
        "A file with that name already exists. Press Save again to replace it.",
    )
}
