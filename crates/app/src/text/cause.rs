// SPDX-License-Identifier: GPL-3.0-or-later

//! What a notice says, by cause.

use super::{
    create_workspace, date_short, list_title, lower_first, pick, quadrant_name, repeat_summary,
    stamp, time_of_day, today, tomorrow,
};
use crate::state::TaskList;
use crate::state::cause::{Cause, ProblemKind};
use crate::state::undo::Undoable;
use open_productivity_core::dates::Date;
use open_productivity_core::{Due, Language, Quadrant, Recurrence, Weekday};

/// The message for a notice. Rendered when drawn, so it follows the language.
pub fn cause(l: Language, c: &Cause) -> String {
    let create = create_workspace(l);
    match c {
        Cause::TaskNotSaved(detail) => match l {
            Language::Es => format!("No se pudo guardar la tarea: {detail}"),
            Language::En => format!("Could not save the task: {detail}"),
        },
        Cause::GroupNameTaken => pick(
            l,
            "No se movió el grupo: ya hay un grupo con ese nombre.",
            "The group was not moved: there is already a group with that name.",
        )
        .to_string(),
        Cause::GroupNotSaved(detail) => match l {
            Language::Es => format!("No se pudo guardar el grupo: {detail}"),
            Language::En => format!("Could not save the group: {detail}"),
        },
        Cause::TasksNotRead(detail) => match l {
            Language::Es => format!("No se pudieron leer las tareas: {detail}"),
            Language::En => format!("Could not read the tasks: {detail}"),
        },
        Cause::PickerFailed => pick(
            l,
            "No se pudo abrir el selector de carpetas. Escribe la ruta de la carpeta.",
            "Could not open the folder picker. Type the folder path.",
        )
        .into(),
        Cause::ExportPathEmpty => pick(
            l,
            "Escribe la ruta del archivo.",
            "Type the path of the file.",
        )
        .into(),
        Cause::ExportPathNotAbsolute(path) => match l {
            Language::Es => {
                format!("La ruta «{path}» no es absoluta. Escribe la ruta completa del archivo.")
            }
            Language::En => {
                format!("The path “{path}” is not absolute. Type the full path of the file.")
            }
        },
        Cause::ExportIsFolder(path) => match l {
            Language::Es => format!(
                "{} es una carpeta. Escribe el nombre del archivo.",
                breakable_path(path)
            ),
            Language::En => format!(
                "{} is a folder. Type the name of the file.",
                breakable_path(path)
            ),
        },
        Cause::ExportFailed(detail) => match l {
            Language::Es => format!("No se pudieron exportar las tareas: {detail}"),
            Language::En => format!("Could not export the tasks: {detail}"),
        },
        Cause::Exported { count, path } => {
            let path = breakable_path(path);
            match (l, count) {
                (Language::Es, 1) => format!("Exportada 1 tarea en {path}"),
                (Language::Es, n) => format!("Exportadas {n} tareas en {path}"),
                (Language::En, 1) => format!("Exported 1 task to {path}"),
                (Language::En, n) => format!("Exported {n} tasks to {path}"),
            }
        }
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
        Cause::UpgradeBackup(detail) => match l {
            Language::Es => format!(
                "Esta versión necesita actualizar la base de datos de este equipo, pero no pudo guardar antes una copia. No se modificó nada. Revisa el espacio en disco y abre el workspace de nuevo. ({detail})"
            ),
            Language::En => format!(
                "This version needs to upgrade this computer's database, but could not save a copy first. Nothing was changed. Check the disk space and open the workspace again. ({detail})"
            ),
        },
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
        Cause::DeviceUnavailable(detail) => match l {
            Language::Es => format!(
                "No se pudo preparar la base de datos de este equipo, así que no se pueden abrir workspaces: {detail}"
            ),
            Language::En => format!(
                "Could not prepare this computer's database, so no workspace can be opened: {detail}"
            ),
        },
        Cause::DatabaseOtherWorkspace => pick(
            l,
            "La base de datos que este equipo guardó para este workspace pertenece a otro workspace, así que no se abrió. No se modificó nada.",
            "The database this computer kept for this workspace belongs to another workspace, so it was not opened. Nothing was changed.",
        )
        .into(),
        Cause::WorkspaceUnavailable => pick(
            l,
            "La carpeta del workspace no está disponible: se movió, se desconectó o ahora es otro workspace. No se modificó nada.",
            "The workspace folder is not available: it was moved, disconnected or is now another workspace. Nothing was changed.",
        )
        .into(),
        Cause::StaleArrival => pick(
            l,
            "Los datos de este equipo cambiaron mientras se revisaban las copias. Abre el workspace de nuevo.",
            "The data on this computer changed while the copies were being checked. Open the workspace again.",
        )
        .into(),
        Cause::InvalidChoice => pick(
            l,
            "Esa versión no se puede elegir. Abre el workspace de nuevo.",
            "That version cannot be chosen. Open the workspace again.",
        )
        .into(),
        Cause::DamagedCopy => pick(
            l,
            "La copia que ibas a cargar cambió o se dañó mientras se cargaba, así que no se reemplazó nada. Abre el workspace de nuevo.",
            "The copy about to be loaded changed or broke while it was being loaded, so nothing was replaced. Open the workspace again.",
        )
        .into(),
        Cause::NotInWal => pick(
            l,
            "Se cargó la versión elegida, pero la base de datos de este equipo quedó en un estado inesperado. Cierra y abre la aplicación; tus datos anteriores están guardados como respaldo en este equipo.",
            "The chosen version was loaded, but this computer's database ended up in an unexpected state. Close and open the application; your previous data is kept as a backup on this computer.",
        )
        .into(),
        Cause::Loaded { device, when } => {
            let when = stamp(l, *when);
            match l {
                Language::Es => format!("Se cargaron los cambios de {device}, del {when}."),
                Language::En => format!("Loaded the changes from {device}, made on {when}."),
            }
        }
        Cause::CopyProblem { kind, file } => match (l, kind) {
            (Language::Es, ProblemKind::Damaged) => format!(
                "La copia {file} está dañada o incompleta (puede que aún se esté sincronizando). Se ignoró y tus datos no cambiaron."
            ),
            (Language::En, ProblemKind::Damaged) => format!(
                "The copy {file} is damaged or incomplete (it may still be syncing). It was ignored and your data did not change."
            ),
            (Language::Es, ProblemKind::NewerVersion) => format!(
                "La copia {file} es de una versión más nueva de Open Productivity. Se ignoró; actualiza la aplicación para usarla."
            ),
            (Language::En, ProblemKind::NewerVersion) => format!(
                "The copy {file} is from a newer version of Open Productivity. It was ignored; update the application to use it."
            ),
            (Language::Es, ProblemKind::Unreadable) => format!(
                "No se pudo leer la copia {file}. Se ignoró y tus datos no cambiaron."
            ),
            (Language::En, ProblemKind::Unreadable) => format!(
                "The copy {file} could not be read. It was ignored and your data did not change."
            ),
            (Language::Es, ProblemKind::OtherWorkspace) => format!(
                "La copia {file} es de otro workspace. Se ignoró y tus datos no cambiaron."
            ),
            (Language::En, ProblemKind::OtherWorkspace) => format!(
                "The copy {file} belongs to another workspace. It was ignored and your data did not change."
            ),
        },
        Cause::CopyProblems { count } => match l {
            Language::Es => format!(
                "Se ignoraron {count} copias de la carpeta data/ porque están dañadas, son de una versión más nueva, son de otro workspace o no se pudieron leer. Tus datos no cambiaron."
            ),
            Language::En => format!(
                "{count} copies in the data/ folder were ignored because they are damaged, from a newer version, from another workspace or could not be read. Your data did not change."
            ),
        },
        Cause::PublishFailed => pick(
            l,
            "No se pudo actualizar la copia en la carpeta. Tus datos siguen en este equipo; se volverá a intentar con el próximo cambio.",
            "Could not update the copy in the folder. Your data is still on this computer; it will be tried again with the next change.",
        )
        .into(),
        Cause::Created {
            title,
            place,
            due,
            today,
            recurrence,
            first,
        } => created(l, title, place.as_deref(), *due, *today, recurrence.as_ref(), *first),
        Cause::Repeats { title, next } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            let when = date_short(l, *next);
            match l {
                Language::Es => format!("Completada: «{title}». Vuelve el {when}."),
                Language::En => format!("Completed: “{title}”. Comes back on {when}."),
            }
        }
        Cause::Completed { title } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            match l {
                Language::Es => format!("Completada: «{title}»."),
                Language::En => format!("Completed: “{title}”."),
            }
        }
        Cause::Reopened { title } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            match l {
                Language::Es => format!("Pendiente otra vez: «{title}»."),
                Language::En => format!("Pending again: “{title}”."),
            }
        }
        Cause::Deleted { title } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            match l {
                Language::Es => format!("Eliminada: «{title}»."),
                Language::En => format!("Deleted: “{title}”."),
            }
        }
        Cause::StepDeleted { title } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            match l {
                Language::Es => format!("Subtarea eliminada: «{title}»."),
                Language::En => format!("Subtask deleted: “{title}”."),
            }
        }
        Cause::Rescheduled { count, date } => {
            let when = date_short(l, *date);
            match (l, count) {
                (Language::Es, 1) => format!("Reprogramada: 1 tarea para el {when}."),
                (Language::Es, n) => format!("Reprogramadas: {n} tareas para el {when}."),
                (Language::En, 1) => format!("Rescheduled: 1 task to {when}."),
                (Language::En, n) => format!("Rescheduled: {n} tasks to {when}."),
            }
        }
        Cause::Unscheduled { title } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            match l {
                Language::Es => format!("Sin fecha: «{title}»."),
                Language::En => format!("No date: “{title}”."),
            }
        }
        Cause::KeepsItsDate { title } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            match l {
                Language::Es => format!(
                    "«{title}» se repite y necesita una fecha: no puede quedar sin fecha."
                ),
                Language::En => format!(
                    "“{title}” repeats and needs a date: it cannot be left without one."
                ),
            }
        }
        Cause::Marked {
            title,
            urgent,
            important,
        } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            let to = quadrant_name(l, Quadrant::of(*urgent, *important));
            match l {
                Language::Es => format!("Movida a {to}: «{title}»."),
                Language::En => format!("Moved to {to}: “{title}”."),
            }
        }
        Cause::Progressed { title, column } => {
            let title = shorten(title, TITLE_IN_NOTICE);
            let to = super::progress_column(l, *column);
            match l {
                Language::Es => format!("Movida a {to}: «{title}»."),
                Language::En => format!("Moved to {to}: “{title}”."),
            }
        }
        Cause::Undone(what) => undone(l, what),
        Cause::TooLate => pick(
            l,
            "Ya no se puede deshacer: la tarea cambió después.",
            "It can no longer be undone: the task changed afterwards.",
        )
        .into(),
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
        Cause::FirstWeekdayNotSaved(detail) => match l {
            Language::Es => {
                format!("No se pudo guardar el primer día de la semana: {detail}")
            }
            Language::En => format!("Could not save the first day of the week: {detail}"),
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

/// The longest a title is said in the notice of a task that comes back.
const TITLE_IN_NOTICE: usize = 40;

/// The text cut to `max` letters, with an ellipsis if it was longer.
fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

pub fn undo(l: Language) -> &'static str {
    pick(l, "Deshacer", "Undo")
}

/// The key of "Undo", the same in both languages.
pub fn undo_hint() -> &'static str {
    "Ctrl+Z"
}

pub fn close_notice(l: Language) -> &'static str {
    pick(l, "Cerrar aviso", "Close notice")
}

/// What was brought back by undoing.
fn undone(l: Language, what: &Undoable) -> String {
    let quoted = |title: &str| shorten(title, TITLE_IN_NOTICE);
    match (l, what) {
        (Language::Es, Undoable::Completed(t) | Undoable::Deleted(t)) => {
            format!("Deshecho: «{}» está de vuelta.", quoted(t))
        }
        (Language::En, Undoable::Completed(t) | Undoable::Deleted(t)) => {
            format!("Undone: “{}” is back.", quoted(t))
        }
        (Language::Es, Undoable::Reopened(t)) => {
            format!("Deshecho: «{}» vuelve a estar completada.", quoted(t))
        }
        (Language::En, Undoable::Reopened(t)) => {
            format!("Undone: “{}” is completed again.", quoted(t))
        }
        (Language::Es, Undoable::StepDeleted(t)) => {
            format!("Deshecho: la subtarea «{}» está de vuelta.", quoted(t))
        }
        (Language::En, Undoable::StepDeleted(t)) => {
            format!("Undone: the subtask “{}” is back.", quoted(t))
        }
        (Language::Es, Undoable::Rescheduled(1)) => {
            "Deshecho: la tarea recuperó su fecha.".to_string()
        }
        (Language::Es, Undoable::Rescheduled(n)) => {
            format!("Deshecho: {n} tareas recuperaron su fecha.")
        }
        (Language::Es, Undoable::Marked(t)) => {
            format!("Deshecho: «{}» volvió a su cuadrante.", quoted(t))
        }
        (Language::En, Undoable::Marked(t)) => {
            format!("Undone: “{}” is back in its quadrant.", quoted(t))
        }
        (Language::Es, Undoable::Progressed(t)) => {
            format!("Deshecho: «{}» volvió a su columna.", quoted(t))
        }
        (Language::En, Undoable::Progressed(t)) => {
            format!("Undone: “{}” is back in its column.", quoted(t))
        }
        (Language::En, Undoable::Rescheduled(1)) => "Undone: the task has its date back.".into(),
        (Language::En, Undoable::Rescheduled(n)) => {
            format!("Undone: {n} tasks have their date back.")
        }
    }
}

/// "Creada: «Comprar pan» en Hogar › Cocina, para mañana a las 18:00."
fn created(
    l: Language,
    title: &str,
    place: Option<&str>,
    due: Option<Due>,
    today: Date,
    recurrence: Option<&Recurrence>,
    first: Weekday,
) -> String {
    let title = shorten(title, TITLE_IN_NOTICE);
    let place = place.map_or_else(
        || list_title(l, TaskList::Inbox).to_string(),
        str::to_string,
    );
    let tomorrow_is = |date: Date| today.tomorrow().is_ok_and(|next| next == date);
    let when = due.map(|due| {
        let day = match (l, due.date) {
            (_, date) if date == today => self::today(l).to_string(),
            (_, date) if tomorrow_is(date) => tomorrow(l).to_lowercase(),
            (Language::Es, date) => format!("el {}", date_short(l, date)),
            (Language::En, date) => date_short(l, date),
        };
        let time = due.time.map(|time| match l {
            Language::Es if time.hour() == 1 => format!(" a la {}", time_of_day(l, time)),
            Language::Es => format!(" a las {}", time_of_day(l, time)),
            Language::En => format!(" at {}", time_of_day(l, time)),
        });
        let lead = pick(l, ", para ", ", for ");
        format!("{lead}{day}{}", time.unwrap_or_default())
    });
    let repeats = recurrence.map(|rule| {
        let rule = lower_first(&repeat_summary(l, rule, first));
        match l {
            Language::Es => format!(" Se repite: {rule}."),
            Language::En => format!(" Repeats: {rule}."),
        }
    });
    let head = match l {
        Language::Es => format!("Creada: «{title}» en {place}"),
        Language::En => format!("Created: “{title}” in {place}"),
    };
    format!(
        "{head}{}.{}",
        when.unwrap_or_default(),
        repeats.unwrap_or_default()
    )
}

/// A path with a zero-width space after each separator, so a long one breaks there.
fn breakable_path(path: &std::path::Path) -> String {
    let mut out = String::new();
    for c in path.display().to_string().chars() {
        out.push(c);
        if c == '/' || c == '\\' {
            out.push('\u{200B}');
        }
    }
    out
}
