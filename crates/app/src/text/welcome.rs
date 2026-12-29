// SPDX-License-Identifier: GPL-3.0-or-later

//! The welcome screen and the list of recent workspaces.

use super::pick;
use open_productivity_core::Language;

pub fn welcome_title(l: Language) -> &'static str {
    pick(
        l,
        "Bienvenido a Open Productivity",
        "Welcome to Open Productivity",
    )
}

pub fn welcome_body(l: Language) -> &'static str {
    pick(
        l,
        "Todo se guarda en la carpeta que elijas: tus notas, adjuntos y datos viajan con ella.",
        "Everything is saved in the folder you choose: your notes, attachments and data travel with it.",
    )
}

pub fn create_workspace(l: Language) -> &'static str {
    pick(l, "Crear workspace", "Create workspace")
}

pub fn open_workspace(l: Language) -> &'static str {
    pick(l, "Abrir workspace", "Open workspace")
}

pub fn change_workspace(l: Language) -> &'static str {
    pick(l, "Cambiar de workspace", "Switch workspace")
}

pub fn today(l: Language) -> &'static str {
    pick(l, "hoy", "today")
}

pub fn day_field_label(l: Language) -> &'static str {
    pick(
        l,
        "Campo del día, de las 06 a las 24 horas. La columna naranja es la hora actual.",
        "Field of the day, from 06 to 24 hours. The orange column is the current time.",
    )
}

pub fn python_label(l: Language) -> &'static str {
    pick(
        l,
        "Python, el perro de la aplicación, dibujado con cuadrados",
        "Python, the app's dog, drawn with squares",
    )
}

pub fn path_label(l: Language) -> &'static str {
    pick(l, "Ruta", "Path")
}

pub fn picker_prompt(l: Language) -> &'static str {
    pick(l, "Elegir carpeta", "Choose folder")
}

pub fn path_placeholder(l: Language) -> &'static str {
    pick(l, "Ruta de la carpeta", "Folder path")
}

pub fn recent_title(l: Language) -> &'static str {
    pick(l, "Recientes", "Recent")
}

pub fn recent_list(l: Language) -> &'static str {
    pick(l, "Workspaces recientes", "Recent workspaces")
}

/// The sentence over the two actions when there is a list under them.
pub fn recent_intro(l: Language) -> &'static str {
    pick(
        l,
        "Crea un workspace nuevo o abre una carpeta que ya tengas.",
        "Create a new workspace or open a folder you already have.",
    )
}

/// How many workspaces the list has. Both languages use the same words.
pub fn recent_count(count: usize) -> String {
    match count {
        1 => "1 workspace".to_string(),
        _ => format!("{count} workspaces"),
    }
}

/// The shortcut of the row at `index`, as drawn and as said.
pub fn recent_shortcut(index: usize) -> String {
    format!("Ctrl+{}", index + 1)
}

/// What is said of a workspace whose folder is not there.
pub fn folder_missing(l: Language) -> &'static str {
    pick(l, "No se encuentra la carpeta", "Folder not found")
}

/// What a screen reader says for a row of the list: the whole path, even when it is drawn
/// shortened, that the folder is gone if it is, and the shortcut.
pub fn recent_open(l: Language, name: &str, path: &str, missing: bool, index: usize) -> String {
    let open = pick(l, "Abrir", "Open");
    let gone = if missing {
        format!(", {}", folder_missing(l))
    } else {
        String::new()
    };
    format!("{open} {name}, {path}{gone}, {}", recent_shortcut(index))
}

/// The button next to each row. The name tells which one it is.
pub fn recent_forget(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Quitar de la lista: {name}"),
        Language::En => format!("Remove from the list: {name}"),
    }
}
