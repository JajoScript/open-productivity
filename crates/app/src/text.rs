// SPDX-License-Identifier: GPL-3.0-or-later

//! Every user-facing string, in both languages. Each function takes the language and
//! must give both versions, so a missing translation does not compile.

use open_productivity_core::{Language, Weekday};

use crate::state::Cause;

pub const APP_TITLE: &str = "Open Productivity";

fn pick(l: Language, es: &'static str, en: &'static str) -> &'static str {
    match l {
        Language::Es => es,
        Language::En => en,
    }
}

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

pub fn path_label(l: Language) -> &'static str {
    pick(l, "Ruta", "Path")
}

pub fn picker_prompt(l: Language) -> &'static str {
    pick(l, "Elegir carpeta", "Choose folder")
}

pub fn path_placeholder(l: Language) -> &'static str {
    pick(l, "Ruta de la carpeta", "Folder path")
}

#[cfg_attr(not(test), expect(dead_code))]
pub fn weekday_name(l: Language, day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => pick(l, "lunes", "Monday"),
        Weekday::Tuesday => pick(l, "martes", "Tuesday"),
        Weekday::Wednesday => pick(l, "miércoles", "Wednesday"),
        Weekday::Thursday => pick(l, "jueves", "Thursday"),
        Weekday::Friday => pick(l, "viernes", "Friday"),
        Weekday::Saturday => pick(l, "sábado", "Saturday"),
        Weekday::Sunday => pick(l, "domingo", "Sunday"),
    }
}

#[cfg_attr(not(test), expect(dead_code))]
pub fn weekday_short(l: Language, day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => pick(l, "lun", "Mon"),
        Weekday::Tuesday => pick(l, "mar", "Tue"),
        Weekday::Wednesday => pick(l, "mié", "Wed"),
        Weekday::Thursday => pick(l, "jue", "Thu"),
        Weekday::Friday => pick(l, "vie", "Fri"),
        Weekday::Saturday => pick(l, "sáb", "Sat"),
        Weekday::Sunday => pick(l, "dom", "Sun"),
    }
}

/// The message for a notice. Rendered when drawn, so it follows the language.
pub fn cause(l: Language, c: &Cause) -> String {
    let create = create_workspace(l);
    match c {
        Cause::PickerFailed => pick(
            l,
            "No se pudo abrir el selector de carpetas. Escribe la ruta de la carpeta.",
            "Could not open the folder picker. Type the folder path.",
        )
        .into(),
        Cause::PathEmpty => pick(
            l,
            "Escribe la ruta de la carpeta.",
            "Type the folder path.",
        )
        .into(),
        Cause::PathNoHome => pick(
            l,
            "No se pudo determinar tu carpeta personal. Escribe la ruta completa.",
            "Could not determine your home folder. Type the full path.",
        )
        .into(),
        Cause::PathNotAbsolute(path) => match l {
            Language::Es => format!(
                "La ruta «{path}» no es absoluta. Escribe la ruta completa de la carpeta."
            ),
            Language::En => {
                format!("The path “{path}” is not absolute. Type the full path of the folder.")
            }
        },
        Cause::NotFound(p) => match l {
            Language::Es => format!("No se encontró la carpeta {}.", p.display()),
            Language::En => format!("The folder {} was not found.", p.display()),
        },
        Cause::NotEmpty(p) => match l {
            Language::Es => format!(
                "La carpeta {} ya tiene otros archivos. Elige una carpeta vacía o un workspace existente.",
                p.display()
            ),
            Language::En => format!(
                "The folder {} already has other files. Choose an empty folder or an existing workspace.",
                p.display()
            ),
        },
        Cause::NotAWorkspace(p) => match l {
            Language::Es => format!(
                "La carpeta {} no es un workspace. Para crear uno nuevo, usa «{create}».",
                p.display()
            ),
            Language::En => format!(
                "The folder {} is not a workspace. To create a new one, use “{create}”.",
                p.display()
            ),
        },
        Cause::NewerFormat => pick(
            l,
            "Este workspace fue creado por una versión más nueva de Open Productivity. Actualiza la aplicación para abrirlo.",
            "This workspace was created by a newer version of Open Productivity. Update the application to open it.",
        )
        .into(),
        Cause::InvalidManifest(detail) => match l {
            Language::Es => format!(
                "El archivo workspace.json de la carpeta no se puede leer ({detail}). No se modificó nada."
            ),
            Language::En => format!(
                "The workspace.json file in the folder cannot be read ({detail}). Nothing was changed."
            ),
        },
        Cause::WorkspaceIo(detail) => match l {
            Language::Es => format!("No se pudo acceder a la carpeta: {detail}"),
            Language::En => format!("Could not access the folder: {detail}"),
        },
        Cause::NewerSchema => pick(
            l,
            "La base de datos de este workspace en este equipo es de una versión más nueva de Open Productivity. Actualiza la aplicación.",
            "This workspace's database on this computer is from a newer version of Open Productivity. Update the application.",
        )
        .into(),
        Cause::DatabaseOpen(detail) => match l {
            Language::Es => format!("No se pudo abrir la base de datos de este equipo: {detail}"),
            Language::En => format!("Could not open this computer's database: {detail}"),
        },
        Cause::DatabaseIo(detail) => match l {
            Language::Es => {
                format!("No se pudo preparar la base de datos de este equipo: {detail}")
            }
            Language::En => format!("Could not prepare this computer's database: {detail}"),
        },
        Cause::LastWorkspaceFailed { path, reason } => {
            let path = path.display().to_string();
            let reason = cause(l, reason);
            // Most reasons already name the folder.
            let named = reason.contains(&path);
            match (l, named) {
                (Language::Es, true) => format!("No se pudo abrir el último workspace. {reason}"),
                (Language::Es, false) => {
                    format!("No se pudo abrir el último workspace ({path}). {reason}")
                }
                (Language::En, true) => format!("Could not open the last workspace. {reason}"),
                (Language::En, false) => {
                    format!("Could not open the last workspace ({path}). {reason}")
                }
            }
        }
        Cause::LastWorkspaceNotSaved(detail) => match l {
            Language::Es => format!(
                "El workspace está abierto, pero no se pudo guardar para abrirlo la próxima vez: {detail}"
            ),
            Language::En => format!(
                "The workspace is open, but it could not be saved to open it next time: {detail}"
            ),
        },
        Cause::SettingNotSaved(detail) => match l {
            Language::Es => format!(
                "El cambio se aplicó, pero no se pudo guardar y se perderá al cerrar: {detail}"
            ),
            Language::En => format!(
                "The change was applied, but it could not be saved and will be lost on exit: {detail}"
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn every_weekday_has_distinct_names_in_both_languages() {
        for l in Language::ALL {
            let full: Vec<_> = Weekday::ALL.iter().map(|d| weekday_name(l, *d)).collect();
            let short: Vec<_> = Weekday::ALL.iter().map(|d| weekday_short(l, *d)).collect();
            for list in [full, short] {
                let mut sorted = list.clone();
                sorted.sort_unstable();
                sorted.dedup();
                assert_eq!(sorted.len(), 7, "{list:?}");
            }
        }
        assert_eq!(weekday_name(Language::Es, Weekday::Wednesday), "miércoles");
        assert_eq!(weekday_short(Language::En, Weekday::Wednesday), "Wed");
    }

    #[test]
    fn every_cause_reads_differently_in_each_language() {
        let p = PathBuf::from("/some/folder");
        let causes = [
            Cause::PickerFailed,
            Cause::PathEmpty,
            Cause::PathNoHome,
            Cause::PathNotAbsolute("rel".into()),
            Cause::NotFound(p.clone()),
            Cause::NotEmpty(p.clone()),
            Cause::NotAWorkspace(p.clone()),
            Cause::NewerFormat,
            Cause::InvalidManifest("bad".into()),
            Cause::WorkspaceIo("disk".into()),
            Cause::NewerSchema,
            Cause::DatabaseOpen("sqlite".into()),
            Cause::DatabaseIo("disk".into()),
            Cause::LastWorkspaceFailed {
                path: p.clone(),
                reason: Box::new(Cause::NewerFormat),
            },
            Cause::LastWorkspaceFailed {
                path: p.clone(),
                reason: Box::new(Cause::NotFound(p)),
            },
            Cause::LastWorkspaceNotSaved("denied".into()),
            Cause::SettingNotSaved("denied".into()),
        ];
        for c in &causes {
            let es = cause(Language::Es, c);
            let en = cause(Language::En, c);
            assert!(!es.is_empty() && !en.is_empty(), "{c:?}");
            assert_ne!(es, en, "{c:?}");
        }
        // Details and paths are carried into the text in both languages.
        for l in Language::ALL {
            assert!(cause(l, &Cause::InvalidManifest("bad".into())).contains("bad"));
            assert!(cause(l, &Cause::NotFound("/some/folder".into())).contains("/some/folder"));
            assert!(cause(l, &Cause::SettingNotSaved("denied".into())).contains("denied"));
        }
        assert!(
            cause(Language::En, &Cause::NotAWorkspace("/x".into())).contains("Create workspace")
        );
    }

    #[test]
    fn the_last_workspace_path_is_not_repeated_when_the_reason_has_it() {
        let path = PathBuf::from("/gone");
        let named = Cause::LastWorkspaceFailed {
            path: path.clone(),
            reason: Box::new(Cause::NotFound(path.clone())),
        };
        assert_eq!(cause(Language::En, &named).matches("/gone").count(), 1);
        let unnamed = Cause::LastWorkspaceFailed {
            path,
            reason: Box::new(Cause::NewerFormat),
        };
        assert!(cause(Language::En, &unnamed).contains("(/gone)"));
    }
}
