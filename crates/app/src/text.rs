// SPDX-License-Identifier: GPL-3.0-or-later

//! Every user-facing string, in both languages. Each function takes the language and
//! must give both versions, so a missing translation does not compile.

use open_productivity_core::dates::{Date, Time};
use open_productivity_core::recurrence;
use open_productivity_core::{Due, Every, Language, Recurrence, Weekday};

use crate::state::TaskList;
use crate::state::cause::{Cause, ProblemKind};
use crate::state::clock::Stamp;

pub const APP_TITLE: &str = "Open Productivity";

fn pick(l: Language, es: &'static str, en: &'static str) -> &'static str {
    match l {
        Language::Es => es,
        Language::En => en,
    }
}

pub fn nav_tasks(l: Language) -> &'static str {
    pick(l, "Tareas", "Tasks")
}

pub fn groups_title(l: Language) -> &'static str {
    pick(l, "Grupos", "Groups")
}

pub fn new_group(l: Language) -> &'static str {
    pick(l, "Nuevo grupo", "New group")
}

pub fn new_subgroup(l: Language) -> &'static str {
    pick(l, "Nuevo subgrupo", "New subgroup")
}

pub fn rename(l: Language) -> &'static str {
    pick(l, "Renombrar", "Rename")
}

pub fn move_into_group(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Mover dentro de {name}"),
        Language::En => format!("Move into {name}"),
    }
}

pub fn move_out_of_group(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Sacar de {name}"),
        Language::En => format!("Move out of {name}"),
    }
}

pub fn delete_group(l: Language) -> &'static str {
    pick(l, "Eliminar grupo…", "Delete group…")
}

pub fn group_name_label(l: Language) -> &'static str {
    pick(l, "Nombre del grupo", "Group name")
}

pub fn group_name_hint(l: Language) -> &'static str {
    pick(l, "Enter guarda · Esc cancela", "Enter saves · Esc cancels")
}

pub fn group_name_empty(l: Language) -> &'static str {
    pick(l, "Escribe un nombre.", "Write a name.")
}

pub fn group_name_taken(l: Language) -> &'static str {
    pick(
        l,
        "Ya hay un grupo con ese nombre.",
        "There is already a group with that name.",
    )
}

/// The button that opens the menu of a group.
pub fn group_actions(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Acciones de {name}"),
        Language::En => format!("Actions for {name}"),
    }
}

/// The button that shows or hides the subgroups.
pub fn show_subgroups(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Subgrupos de {name}"),
        Language::En => format!("Subgroups of {name}"),
    }
}

/// What a screen reader says of a group in the panel.
pub fn group_row_name(l: Language, name: &str, pending: usize) -> String {
    format!("{name}, {}", pending_count(l, pending).to_lowercase())
}

/// A subgroup with the group it is in.
pub fn group_path(parent: &str, name: &str) -> String {
    format!("{parent} › {name}")
}

/// What deleting a group does: what goes and where its tasks end up.
pub fn delete_group_question(l: Language, name: &str, subgroups: usize, tasks: usize) -> String {
    let gone = match (l, subgroups) {
        (Language::Es, 0) => format!("Se elimina {name}."),
        (Language::Es, 1) => format!("Se elimina {name} y su subgrupo."),
        (Language::Es, _) => format!("Se elimina {name} y sus {subgroups} subgrupos."),
        (Language::En, 0) => format!("{name} will be deleted."),
        (Language::En, 1) => format!("{name} and its subgroup will be deleted."),
        (Language::En, _) => format!("{name} and its {subgroups} subgroups will be deleted."),
    };
    match (l, tasks) {
        (_, 0) => gone,
        (Language::Es, 1) => format!("{gone} Su tarea pasa a Entrada."),
        (Language::Es, _) => format!("{gone} Sus {tasks} tareas pasan a Entrada."),
        (Language::En, 1) => format!("{gone} Its task moves to the Inbox."),
        (Language::En, _) => format!("{gone} Its {tasks} tasks move to the Inbox."),
    }
}

pub fn add_task_in(l: Language, group: &str) -> String {
    match l {
        Language::Es => format!("Agregar tarea en {group}"),
        Language::En => format!("Add task in {group}"),
    }
}

pub fn no_group_tasks_title(l: Language) -> &'static str {
    pick(l, "Sin tareas en este grupo", "No tasks in this group")
}

pub fn no_group_tasks_body(l: Language) -> &'static str {
    pick(
        l,
        "Escribe una arriba, o mueve aquí una desde su detalle.",
        "Write one above, or move one here from its detail.",
    )
}

pub fn group_label(l: Language) -> &'static str {
    pick(l, "Grupo", "Group")
}

pub fn move_to_group(l: Language) -> &'static str {
    pick(l, "Mover a un grupo", "Move to a group")
}

pub fn filter_groups(l: Language) -> &'static str {
    pick(l, "Filtrar grupos", "Filter groups")
}

pub fn move_hint(l: Language) -> &'static str {
    pick(
        l,
        "Enter mueve · Esc cancela · Ctrl+Mayús+M",
        "Enter moves · Esc cancels · Ctrl+Shift+M",
    )
}

/// What is announced of something moved by hand, with its place from one.
pub fn moved_to(l: Language, name: &str, place: usize, count: usize) -> String {
    match l {
        Language::Es => format!("{name}: posición {place} de {count}"),
        Language::En => format!("{name}: position {place} of {count}"),
    }
}

/// The button that opens the panel of the tasks where it does not fit beside them.
pub fn lists_button(l: Language) -> &'static str {
    pick(l, "Listas", "Lists")
}

pub fn close_lists(l: Language) -> &'static str {
    pick(l, "Cerrar listas", "Close lists")
}

pub fn lists_and_groups(l: Language) -> &'static str {
    pick(l, "Listas y grupos de Tareas", "Lists and groups of Tasks")
}

pub fn list_title(l: Language, list: TaskList) -> &'static str {
    match list {
        TaskList::Today => pick(l, "Hoy", "Today"),
        TaskList::Inbox => pick(l, "Entrada", "Inbox"),
        TaskList::Scheduled => pick(l, "Programadas", "Scheduled"),
        TaskList::All => pick(l, "Todas", "All"),
        TaskList::Group(_) => pick(l, "Grupo", "Group"),
    }
}

/// The sentence under the title of a list. Today says its date.
pub fn list_note(l: Language, list: TaskList, today: Date) -> String {
    match list {
        TaskList::Today => date_long(l, today),
        TaskList::Inbox => pick(
            l,
            "Lo que anotas para ordenarlo después.",
            "What you write down to sort out later.",
        )
        .into(),
        TaskList::Scheduled => pick(
            l,
            "Lo que tiene fecha, día por día.",
            "What has a date, day by day.",
        )
        .into(),
        TaskList::All => pick(
            l,
            "Todo lo pendiente, en un solo lugar.",
            "Everything pending, in one place.",
        )
        .into(),
        TaskList::Group(_) => String::new(),
    }
}

/// What a screen reader says of a list in the sidebar.
pub fn list_name(l: Language, list: TaskList, pending: Option<usize>) -> String {
    let title = list_title(l, list);
    match pending {
        Some(count) => format!("{title}, {}", pending_count(l, count).to_lowercase()),
        None => title.into(),
    }
}

/// The count of a list and its shortcut, if it has one, as the header says them.
pub fn pending_with_shortcut(l: Language, count: usize, list: TaskList) -> String {
    let count = pending_count(l, count);
    match TaskList::ALL.iter().position(|&fixed| fixed == list) {
        Some(at) => format!("{count} · Ctrl+{}", at + 1),
        None => count,
    }
}

pub fn add_task_today(l: Language) -> &'static str {
    pick(l, "Agregar tarea para hoy", "Add task for today")
}

pub fn overdue(l: Language) -> &'static str {
    pick(l, "Atrasadas", "Overdue")
}

/// What a screen reader says for the button that opens and closes the overdue tasks.
pub fn overdue_toggle(l: Language, count: usize) -> String {
    format!("{} ({count})", overdue(l))
}

pub fn tasks_count(l: Language, count: usize) -> String {
    match (l, count) {
        (Language::Es, 1) => "1 tarea".into(),
        (Language::En, 1) => "1 task".into(),
        (Language::Es, _) => format!("{count} tareas"),
        (Language::En, _) => format!("{count} tasks"),
    }
}

pub fn overdue_tasks(l: Language) -> &'static str {
    pick(l, "Tareas atrasadas", "Overdue tasks")
}

/// The name of the list of the tasks of one day of Scheduled.
pub fn tasks_of(l: Language, day: &str) -> String {
    match l {
        Language::Es => format!("Tareas: {day}"),
        Language::En => format!("Tasks: {day}"),
    }
}

pub fn reschedule(l: Language) -> &'static str {
    pick(l, "Reprogramar", "Reschedule")
}

pub fn choose_other_date(l: Language) -> &'static str {
    pick(l, "Elegir fecha…", "Choose date…")
}

pub fn nothing_today_title(l: Language) -> &'static str {
    pick(l, "Nada para hoy", "Nothing for today")
}

pub fn nothing_today_body(l: Language) -> &'static str {
    pick(
        l,
        "Escribe arriba lo que quieras hacer hoy y pulsa Enter.",
        "Write above what you want to do today and press Enter.",
    )
}

pub fn nothing_scheduled_title(l: Language) -> &'static str {
    pick(l, "Nada programado", "Nothing scheduled")
}

pub fn nothing_scheduled_body(l: Language) -> &'static str {
    pick(
        l,
        "Abre una tarea y ponle una fecha en su detalle: aparecerá aquí, en su día.",
        "Open a task and give it a date in its detail: it will show up here, on its day.",
    )
}

pub fn pending_count(l: Language, count: usize) -> String {
    match (l, count) {
        (Language::Es, 0) => "Sin pendientes".into(),
        (Language::En, 0) => "Nothing pending".into(),
        (Language::Es, 1) => "1 pendiente".into(),
        (Language::Es, _) => format!("{count} pendientes"),
        (Language::En, _) => format!("{count} pending"),
    }
}

pub fn add_task(l: Language) -> &'static str {
    pick(l, "Agregar tarea", "Add task")
}

pub fn add_task_hint(l: Language) -> &'static str {
    pick(l, "Enter para agregar", "Enter to add")
}

pub fn pending_tasks(l: Language) -> &'static str {
    pick(l, "Tareas pendientes", "Pending tasks")
}

pub fn completed_tasks(l: Language) -> &'static str {
    pick(l, "Tareas completadas", "Completed tasks")
}

pub fn completed(l: Language) -> &'static str {
    pick(l, "Completadas", "Completed")
}

/// What a screen reader says for the button that opens and closes the completed tasks.
pub fn completed_toggle(l: Language, count: usize) -> String {
    format!("{} ({count})", completed(l))
}

pub fn task_detail(l: Language) -> &'static str {
    pick(l, "Detalle de la tarea", "Task detail")
}

pub fn close_detail(l: Language) -> &'static str {
    pick(l, "Cerrar el detalle", "Close the detail")
}

pub fn back_to(l: Language, title: &str) -> String {
    match l {
        Language::Es => format!("Volver a {title}"),
        Language::En => format!("Back to {title}"),
    }
}

/// The box of one task.
pub fn completed_box(l: Language) -> &'static str {
    pick(l, "Completada", "Completed")
}

pub fn title_label(l: Language) -> &'static str {
    pick(l, "Título", "Title")
}

pub fn note_label(l: Language) -> &'static str {
    pick(l, "Nota", "Note")
}

pub fn urgent(l: Language) -> &'static str {
    pick(l, "Urgente", "Urgent")
}

pub fn important(l: Language) -> &'static str {
    pick(l, "Importante", "Important")
}

pub fn delete_task(l: Language) -> &'static str {
    pick(l, "Eliminar tarea", "Delete task")
}

/// The question before deleting a task that has `steps` subtasks.
pub fn delete_question(l: Language, steps: usize) -> String {
    match (l, steps) {
        (Language::Es, 0) => "¿Eliminar la tarea?".into(),
        (Language::En, 0) => "Delete the task?".into(),
        (Language::Es, 1) => "¿Eliminar esta tarea y su subtarea?".into(),
        (Language::En, 1) => "Delete this task and its subtask?".into(),
        (Language::Es, n) => format!("¿Eliminar esta tarea y sus {n} subtareas?"),
        (Language::En, n) => format!("Delete this task and its {n} subtasks?"),
    }
}

pub fn subtasks(l: Language) -> &'static str {
    pick(l, "Subtareas", "Subtasks")
}

pub fn add_subtask(l: Language) -> &'static str {
    pick(l, "Agregar subtarea", "Add subtask")
}

/// "2 of 5": how many steps are done, or the place of one.
pub fn of_count(l: Language, part: usize, count: usize) -> String {
    match l {
        Language::Es => format!("{part} de {count}"),
        Language::En => format!("{part} of {count}"),
    }
}

/// What a row says of the steps of its task.
pub fn subtasks_done(l: Language, done: usize, count: usize) -> String {
    let steps = match (l, count) {
        (Language::Es, 1) => "subtarea",
        (Language::Es, _) => "subtareas",
        (Language::En, 1) => "subtask",
        (Language::En, _) => "subtasks",
    };
    format!("{} {steps}", of_count(l, done, count))
}

/// What a screen reader says of a step: its text, whether it is done and its place.
pub fn subtask_name(
    l: Language,
    title: &str,
    completed: bool,
    place: usize,
    count: usize,
) -> String {
    let state = if completed {
        pick(l, "completada", "completed")
    } else {
        pick(l, "pendiente", "not completed")
    };
    format!("{title}, {state}, {}", of_count(l, place, count))
}

pub fn delete_subtask(l: Language, title: &str) -> String {
    format!("{} {title}", pick(l, "Eliminar subtarea", "Delete subtask"))
}

pub fn subtask_label(l: Language) -> &'static str {
    pick(l, "Texto de la subtarea", "Subtask text")
}

pub fn delete(l: Language) -> &'static str {
    pick(l, "Eliminar", "Delete")
}

/// The name of the box in the row of a task.
pub fn complete_task(l: Language, title: &str) -> String {
    format!("{} {title}", pick(l, "Completar", "Complete"))
}

/// What a screen reader says for the row of a task: its title and, after it, when it is due,
/// whether that is past, and its marks.
pub fn task_row_name(
    l: Language,
    title: &str,
    group: Option<&str>,
    due: Option<(&str, bool)>,
    // Done and in all; `None` with no steps.
    steps: Option<(usize, usize)>,
    // Whether it is urgent, and whether it is important.
    (urgent_mark, important_mark): (bool, bool),
    // What the task repeats, as `repeat_summary` says it.
    repeats: Option<&str>,
) -> String {
    let mut name = title.to_string();
    if let Some(group) = group {
        name = format!("{name}, {group}");
    }
    if let Some((said, past)) = due {
        name = format!("{name}, {said}");
        if past {
            name = format!("{name}, {}", pick(l, "atrasada", "overdue"));
        }
    }
    if let Some((done, count)) = steps {
        name = format!("{name}, {}", subtasks_done(l, done, count));
    }
    if let Some(summary) = repeats {
        name = format!("{name}, {}", lower_first(summary));
    }
    for (shown, mark) in [(urgent_mark, urgent(l)), (important_mark, important(l))] {
        if shown {
            name = format!("{name}, {}", mark.to_lowercase());
        }
    }
    name
}

pub fn tasks_unknown(l: Language) -> &'static str {
    pick(
        l,
        "No se pudieron leer las tareas",
        "Could not read the tasks",
    )
}

pub fn no_tasks_title(l: Language) -> &'static str {
    pick(l, "Todavía no hay tareas", "No tasks yet")
}

pub fn no_tasks_body(l: Language) -> &'static str {
    pick(
        l,
        "Escribe arriba lo que tengas en la cabeza y pulsa Enter. Después lo ordenas.",
        "Write above whatever is on your mind and press Enter. You can sort it out later.",
    )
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

pub fn weekday_name(l: Language, day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => pick(l, "Lunes", "Monday"),
        Weekday::Tuesday => pick(l, "Martes", "Tuesday"),
        Weekday::Wednesday => pick(l, "Miércoles", "Wednesday"),
        Weekday::Thursday => pick(l, "Jueves", "Thursday"),
        Weekday::Friday => pick(l, "Viernes", "Friday"),
        Weekday::Saturday => pick(l, "Sábado", "Saturday"),
        Weekday::Sunday => pick(l, "Domingo", "Sunday"),
    }
}

/// `month` is 1 to 12. Lowercase, as it is written inside a sentence.
pub fn month_name(l: Language, month: u8) -> &'static str {
    const ES: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let index = usize::from(month.clamp(1, 12)) - 1;
    pick(l, ES[index], EN[index])
}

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

fn weekday_of(date: Date) -> Weekday {
    Weekday::ALL[date.weekday().to_monday_zero_offset() as usize]
}

/// The day of the week and the date: "viernes 2027-01-01". Numbers are always `YYYY-MM-DD`.
pub fn date_long(l: Language, date: Date) -> String {
    let day = weekday_name(l, weekday_of(date));
    match l {
        Language::Es => format!("{} {date}", day.to_lowercase()),
        Language::En => format!("{day} {date}"),
    }
}

/// 24 hours in Spanish, 12 in English.
pub fn time_of_day(l: Language, time: Time) -> String {
    let (hour, minute) = (time.hour(), time.minute());
    match l {
        Language::Es => format!("{hour:02}:{minute:02}"),
        Language::En => {
            let half = if hour < 12 { "AM" } else { "PM" };
            let hour = (hour + 11) % 12 + 1;
            format!("{hour}:{minute:02} {half}")
        }
    }
}

/// When a task is due, as a row of a list says it: "hoy", "mañana" or "vie 2027-01-01",
/// with the time after it if there is one.
pub fn due_short(l: Language, date: Date, time: Option<Time>, today: Date) -> String {
    let day = if date == today {
        self::today(l).to_string()
    } else if today.tomorrow().is_ok_and(|next| next == date) {
        tomorrow(l).to_lowercase()
    } else {
        date_short(l, date)
    };
    match time {
        Some(time) => format!("{day} · {}", time_of_day(l, time)),
        None => day,
    }
}

/// "sáb 2026-12-26": the date with its weekday, short.
pub fn date_short(l: Language, date: Date) -> String {
    format!("{} {date}", weekday_short(l, weekday_of(date)))
}

pub fn date_label(l: Language) -> &'static str {
    pick(l, "Fecha", "Date")
}

pub fn time_label(l: Language) -> &'static str {
    pick(l, "Hora", "Time")
}

pub fn no_date(l: Language) -> &'static str {
    pick(l, "Sin fecha", "No date")
}

pub fn no_time(l: Language) -> &'static str {
    pick(l, "Sin hora", "No time")
}

pub fn date_not_understood(l: Language) -> &'static str {
    pick(l, "No se entiende la fecha", "Date not understood")
}

pub fn time_not_understood(l: Language) -> &'static str {
    pick(l, "No se entiende la hora", "Time not understood")
}

/// The shortcuts of the calendar.
pub fn today_shortcut(l: Language) -> &'static str {
    pick(l, "Hoy", "Today")
}

pub fn tomorrow(l: Language) -> &'static str {
    pick(l, "Mañana", "Tomorrow")
}

pub fn open_calendar(l: Language) -> &'static str {
    pick(l, "Abrir el calendario", "Open the calendar")
}

pub fn choose_date(l: Language) -> &'static str {
    pick(l, "Elegir fecha", "Choose date")
}

pub fn previous_month(l: Language) -> &'static str {
    pick(l, "Mes anterior", "Previous month")
}

pub fn next_month(l: Language) -> &'static str {
    pick(l, "Mes siguiente", "Next month")
}

pub fn month_title(l: Language, date: Date) -> String {
    format!(
        "{} {}",
        month_name(l, date.month().unsigned_abs()),
        date.year()
    )
}

/// What a screen reader says for a day of the calendar.
pub fn calendar_day(l: Language, date: Date, today: bool, chosen: bool) -> String {
    let mut said = date_long(l, date);
    if today {
        said.push_str(", ");
        said.push_str(self::today(l));
    }
    if chosen {
        said.push_str(pick(l, ", elegido", ", chosen"));
    }
    said
}

/// A moment of the past, or a plain word if there is no date.
pub fn stamp(l: Language, when: Option<Stamp>) -> String {
    when.map_or_else(
        || pick(l, "una fecha desconocida", "an unknown date").into(),
        |stamp| stamp.text(l),
    )
}

pub fn opening(l: Language, name: &str) -> String {
    match l {
        Language::Es => format!("Abriendo «{name}»…"),
        Language::En => format!("Opening “{name}”…"),
    }
}

pub fn cancel(l: Language) -> &'static str {
    pick(l, "Cancelar", "Cancel")
}

pub fn conflict_title(l: Language) -> &'static str {
    pick(
        l,
        "Este workspace cambió en más de un equipo",
        "This workspace changed on more than one computer",
    )
}

pub fn conflict_body(l: Language) -> &'static str {
    pick(
        l,
        "Los cambios no se combinan: elige la versión con la que quieres seguir. Las versiones que no elijas quedan guardadas como respaldo en este equipo.",
        "Changes are not merged: choose the version you want to keep working with. The versions you do not choose are kept as a backup on this computer.",
    )
}

pub fn conflict_versions(l: Language) -> &'static str {
    pick(l, "Versiones", "Versions")
}

pub fn this_computer(l: Language) -> &'static str {
    group_device(l)
}

pub fn last_change(l: Language, when: Option<Stamp>) -> String {
    let when = stamp(l, when);
    match l {
        Language::Es => format!("Último cambio: {when}"),
        Language::En => format!("Last change: {when}"),
    }
}

pub fn use_version(l: Language) -> &'static str {
    pick(l, "Usar esta versión", "Use this version")
}

/// What a screen reader says for the button of a version: it names the computer.
pub fn use_version_of(l: Language, device: &str, local: bool) -> String {
    let here = if local {
        match l {
            Language::Es => " (este equipo)",
            Language::En => " (this computer)",
        }
    } else {
        ""
    };
    match l {
        Language::Es => format!("Usar esta versión de {device}{here}"),
        Language::En => format!("Use this version from {device}{here}"),
    }
}

pub fn resolving(l: Language) -> &'static str {
    pick(
        l,
        "Cargando la versión elegida…",
        "Loading the chosen version…",
    )
}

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
                Language::Es => format!("Completada. «{title}» vuelve el {when}."),
                Language::En => format!("Completed. “{title}” comes back on {when}."),
            }
        }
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

// ---------------------------------------------------------------------------------------
// Repeating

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

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a rule counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub const ALL: [Unit; 4] = [Unit::Day, Unit::Week, Unit::Month, Unit::Year];

    pub fn of(every: &Every) -> Unit {
        match every {
            Every::Days => Unit::Day,
            Every::Weeks(_) => Unit::Week,
            Every::Months { .. } => Unit::Month,
            Every::Years { .. } => Unit::Year,
        }
    }
}

/// "día" or "días": the unit, in the plural unless `n` is 1.
pub fn repeat_unit(l: Language, unit: Unit, n: u16) -> &'static str {
    let one = n == 1;
    match (unit, one) {
        (Unit::Day, true) => pick(l, "día", "day"),
        (Unit::Day, false) => pick(l, "días", "days"),
        (Unit::Week, true) => pick(l, "semana", "week"),
        (Unit::Week, false) => pick(l, "semanas", "weeks"),
        (Unit::Month, true) => pick(l, "mes", "month"),
        (Unit::Month, false) => pick(l, "meses", "months"),
        (Unit::Year, true) => pick(l, "año", "year"),
        (Unit::Year, false) => pick(l, "años", "years"),
    }
}

pub fn repeat_label(l: Language) -> &'static str {
    pick(l, "Repetir", "Repeat")
}

pub fn no_repeat(l: Language) -> &'static str {
    pick(l, "No se repite", "Does not repeat")
}

pub fn repeat_every_day(l: Language) -> &'static str {
    pick(l, "Cada día", "Every day")
}

pub fn repeat_every_week(l: Language) -> &'static str {
    pick(l, "Cada semana", "Every week")
}

pub fn repeat_every_month(l: Language) -> &'static str {
    pick(l, "Cada mes", "Every month")
}

pub fn repeat_every_year(l: Language) -> &'static str {
    pick(l, "Cada año", "Every year")
}

pub fn repeat_customize(l: Language) -> &'static str {
    pick(l, "Personalizar…", "Customize…")
}

pub fn repeat_marked(l: Language) -> &'static str {
    pick(l, "elegida", "selected")
}

pub fn repeat_every(l: Language) -> &'static str {
    pick(l, "Cada", "Every")
}

pub fn repeat_days(l: Language) -> &'static str {
    pick(l, "Días", "Days")
}

pub fn repeat_count_from(l: Language) -> &'static str {
    pick(l, "Contar desde", "Count from")
}

pub fn repeat_from_due(l: Language) -> &'static str {
    pick(l, "La fecha prevista", "The due date")
}

pub fn repeat_from_done(l: Language) -> &'static str {
    pick(l, "El día en que se completa", "The day it is completed")
}

pub fn repeat_unit_label(l: Language) -> &'static str {
    pick(l, "Unidad", "Unit")
}

pub fn repeat_menu(l: Language) -> &'static str {
    pick(l, "Opciones para repetir", "Repeat options")
}

/// The day a monthly rule falls on, as the menu says it: "el 28", "the 28th".
pub fn repeat_month_day(l: Language, day: u8) -> String {
    match l {
        Language::Es => format!("el {day}"),
        Language::En => format!("the {}", ordinal(day)),
    }
}

/// The day of a yearly rule, short: "28 dic", "Dec 28".
pub fn repeat_year_day(l: Language, month: u8, day: u8) -> String {
    let name = month_short(l, month);
    match l {
        Language::Es => format!("{day} {name}"),
        Language::En => format!("{name} {day}"),
    }
}

pub fn month_short(l: Language, month: u8) -> &'static str {
    const ES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let index = usize::from(month.clamp(1, 12)) - 1;
    pick(l, ES[index], EN[index])
}

fn ordinal(n: u8) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

/// "lun, mié y vie": the days in the order given.
fn day_list(l: Language, days: &[Weekday]) -> String {
    let names: Vec<&str> = days.iter().map(|day| weekday_short(l, *day)).collect();
    let and = pick(l, "y", "and");
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} {and} {last}", rest.join(", ")),
    }
}

/// What a rule says in the field and to a screen reader: "Cada semana: lun y jue". The days of
/// the week go in the order of the week of the workspace, which starts on `first`.
pub fn repeat_summary(l: Language, rule: &Recurrence, first: Weekday) -> String {
    let n = rule.interval;
    let unit = Unit::of(&rule.every);
    let name = repeat_unit(l, unit, n);
    if rule.from == recurrence::From::Done {
        return match l {
            Language::Es if n == 1 => format!("Cada {name}, desde que se completa"),
            Language::Es => format!("Cada {n} {name}, desde que se completa"),
            Language::En => format!("{n} {name} after it is completed"),
        };
    }
    let head = match (l, n) {
        (Language::Es, 1) => format!("Cada {name}"),
        (Language::Es, _) => format!("Cada {n} {name}"),
        (Language::En, 1) => format!("Every {name}"),
        (Language::En, _) => format!("Every {n} {name}"),
    };
    match &rule.every {
        Every::Days => head,
        Every::Weeks(days) => format!("{head}: {}", day_list(l, &in_week_order(days, first))),
        Every::Months { day } => match l {
            Language::Es => format!("{head}, {}", repeat_month_day(l, *day)),
            Language::En => format!("{head} on {}", repeat_month_day(l, *day)),
        },
        Every::Years { month, day } => match l {
            Language::Es => format!("{head}, el {}", repeat_year_day(l, *month, *day)),
            Language::En => format!("{head} on {}", repeat_year_day(l, *month, *day)),
        },
    }
}

/// The days sorted as a week that starts on `first`.
pub fn in_week_order(days: &[Weekday], first: Weekday) -> Vec<Weekday> {
    first
        .week_from()
        .into_iter()
        .filter(|day| days.contains(day))
        .collect()
}

/// The line under the options of a rule that says when the next one comes.
pub fn repeat_next(l: Language, from_done: bool, next: Date) -> String {
    let when = date_short(l, next);
    match (l, from_done) {
        (Language::Es, false) => format!("La siguiente será el {when}."),
        (Language::En, false) => format!("The next one will be {when}."),
        (Language::Es, true) => format!("Si la completas hoy, la siguiente será el {when}."),
        (Language::En, true) => format!("If you complete it today, the next one will be {when}."),
    }
}

pub fn repeat_stops(l: Language) -> &'static str {
    pick(l, "Dejará de repetirse.", "It will stop repeating.")
}

// ---------------------------------------------------------------------------------------
// Quick add

pub fn new_task(l: Language) -> &'static str {
    pick(l, "Nueva tarea", "New task")
}

pub const NEW_TASK_SHORTCUT: &str = "Ctrl+N";

pub fn quick_field_label(l: Language) -> &'static str {
    pick(l, "Escribe la tarea", "Write the task")
}

pub fn quick_placeholder(l: Language) -> &'static str {
    pick(
        l,
        "Comprar pan mañana 18:00 #cocina",
        "Buy bread tomorrow 6pm #kitchen",
    )
}

pub fn quick_help(l: Language) -> &'static str {
    pick(
        l,
        "Al final puedes poner la fecha, la hora, cada cuánto se repite y el grupo con #.",
        "At the end you can put the date, the time, how often it repeats and the group with #.",
    )
}

pub fn quick_preview(l: Language) -> &'static str {
    pick(l, "Se creará así", "Creates as")
}

pub fn quick_title_missing(l: Language) -> &'static str {
    pick(
        l,
        "Falta el título: escríbelo antes de la fecha, la hora o el grupo.",
        "The title is missing: write it before the date, the time or the group.",
    )
}

pub fn quick_hint(l: Language) -> &'static str {
    pick(
        l,
        "Mayús+Enter: crear y escribir otra",
        "Shift+Enter: create and write another",
    )
}

pub fn quick_create(l: Language) -> &'static str {
    pick(l, "Crear tarea", "Create task")
}

pub fn quick_create_key(_: Language) -> &'static str {
    "Enter"
}

pub fn quick_close(l: Language) -> &'static str {
    pick(l, "Cerrar", "Close")
}

/// What each part of the line is called, to take it off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Datum {
    Repeat,
    Date,
    Time,
    Group,
}

/// "Quitar fecha: mañana, mié 2026-12-30": the name of the button that takes a part off.
pub fn quick_remove(l: Language, datum: Datum, shown: &str) -> String {
    let what = match (l, datum) {
        (Language::Es, Datum::Repeat) => "repetición",
        (Language::Es, Datum::Date) => "fecha",
        (Language::Es, Datum::Time) => "hora",
        (Language::Es, Datum::Group) => "grupo",
        (Language::En, Datum::Repeat) => "repeat",
        (Language::En, Datum::Date) => "date",
        (Language::En, Datum::Time) => "time",
        (Language::En, Datum::Group) => "group",
    };
    match l {
        Language::Es => format!("Quitar {what}: {shown}"),
        Language::En => format!("Remove {what}: {shown}"),
    }
}

/// A date as the preview says it: "mañana, mié 2026-12-30".
pub fn quick_date(l: Language, date: Date, today: Date) -> String {
    if date == today {
        format!("{}, {}", self::today(l), date_short(l, date))
    } else if today.tomorrow().is_ok_and(|next| next == date) {
        format!("{}, {}", tomorrow(l).to_lowercase(), date_short(l, date))
    } else {
        date_short(l, date)
    }
}

/// The line of a repetition that was written with no date.
pub fn quick_starts(l: Language, date: Date) -> String {
    match l {
        Language::Es => format!("Empieza el {}", date_short(l, date)),
        Language::En => format!("Starts on {}", date_short(l, date)),
    }
}

pub fn quick_groups(l: Language) -> &'static str {
    pick(l, "Grupos", "Groups")
}

/// The subgroup's group, at the right of its name in the list.
pub fn quick_in_group(l: Language, group: &str) -> String {
    match l {
        Language::Es => format!("en {group}"),
        Language::En => format!("in {group}"),
    }
}

pub fn quick_group_hint(l: Language) -> &'static str {
    pick(
        l,
        "↑↓ para elegir, Enter para poner",
        "↑↓ to choose, Enter to insert",
    )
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn the_motion_option_is_written_in_both_languages() {
        for (es, en) in [
            (motion_label(Language::Es), motion_label(Language::En)),
            (
                motion_description(Language::Es),
                motion_description(Language::En),
            ),
            (motion_still(Language::Es), motion_still(Language::En)),
            (system_option(Language::Es), system_option(Language::En)),
        ] {
            assert!(!es.is_empty() && !en.is_empty());
        }
        assert_eq!(motion_label(Language::Es), "Movimiento");
        assert_eq!(motion_still(Language::Es), "Detenido");
        assert_eq!(motion_still(Language::En), "Still");
        assert_eq!(system_option(Language::Es), "Sistema");
    }

    #[test]
    fn the_recent_list_is_written_in_both_languages() {
        for l in Language::ALL {
            assert!(!recent_title(l).is_empty() && !recent_list(l).is_empty());
            let said = recent_open(l, "Mine", "/a/b", false, 1);
            assert!(said.contains("Mine") && said.contains("/a/b") && said.ends_with("Ctrl+2"));
            assert!(!said.contains(folder_missing(l)));
            assert!(recent_open(l, "Mine", "/a/b", true, 0).contains(folder_missing(l)));
            assert!(recent_forget(l, "Mine").contains("Mine"));
        }
        assert_ne!(
            recent_forget(Language::Es, "x"),
            recent_forget(Language::En, "x")
        );
        assert_eq!(recent_title(Language::Es), "Recientes");
        assert_ne!(recent_intro(Language::Es), recent_intro(Language::En));
        assert_eq!(recent_count(1), "1 workspace");
        assert_eq!(recent_count(4), "4 workspaces");
    }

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
        assert_eq!(weekday_name(Language::Es, Weekday::Wednesday), "Miércoles");
        assert_eq!(weekday_short(Language::En, Weekday::Wednesday), "Wed");
    }

    #[test]
    fn a_due_date_is_written_short_for_a_row_in_both_languages() {
        use open_productivity_core::dates::{Date, Time};
        let today = Date::constant(2026, 12, 31);
        let evening = Some(Time::constant(18, 0, 0, 0));
        for (date, time, es, en) in [
            (today, None, "hoy", "today"),
            (today, evening, "hoy · 18:00", "today · 6:00 PM"),
            (Date::constant(2027, 1, 1), None, "mañana", "tomorrow"),
            (
                Date::constant(2027, 1, 8),
                None,
                "vie 2027-01-08",
                "Fri 2027-01-08",
            ),
            (
                Date::constant(2026, 12, 30),
                evening,
                "mié 2026-12-30 · 18:00",
                "Wed 2026-12-30 · 6:00 PM",
            ),
        ] {
            assert_eq!(due_short(Language::Es, date, time, today), es);
            assert_eq!(due_short(Language::En, date, time, today), en);
        }
        assert_eq!(date_long(Language::Es, today), "jueves 2026-12-31");
        assert_eq!(date_long(Language::En, today), "Thursday 2026-12-31");
    }

    #[test]
    fn the_time_is_24_hours_in_spanish_and_12_in_english() {
        use open_productivity_core::dates::Time;
        for (hour, minute, es, en) in [
            (0, 0, "00:00", "12:00 AM"),
            (9, 5, "09:05", "9:05 AM"),
            (12, 0, "12:00", "12:00 PM"),
            (21, 30, "21:30", "9:30 PM"),
        ] {
            let time = Time::constant(hour, minute, 0, 0);
            assert_eq!(time_of_day(Language::Es, time), es);
            assert_eq!(time_of_day(Language::En, time), en);
        }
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
            Cause::FirstWeekdayNotSaved("denied".into()),
            Cause::GroupNotSaved("denied".into()),
            Cause::GroupNameTaken,
            Cause::DeviceUnavailable("denied".into()),
            Cause::DatabaseOtherWorkspace,
            Cause::WorkspaceUnavailable,
            Cause::StaleArrival,
            Cause::InvalidChoice,
            Cause::DamagedCopy,
            Cause::NotInWal,
            Cause::Loaded {
                device: "Laptop".into(),
                when: None,
            },
            Cause::CopyProblem {
                kind: ProblemKind::Damaged,
                file: "data/x.db".into(),
            },
            Cause::CopyProblem {
                kind: ProblemKind::NewerVersion,
                file: "data/x.db".into(),
            },
            Cause::CopyProblem {
                kind: ProblemKind::Unreadable,
                file: "data/x.db".into(),
            },
            Cause::CopyProblem {
                kind: ProblemKind::OtherWorkspace,
                file: "data/x.db".into(),
            },
            Cause::CopyProblems { count: 3 },
            Cause::PublishFailed,
            Cause::Repeats {
                title: "Sacar la basura".into(),
                next: Date::constant(2026, 12, 31),
            },
            Cause::Created {
                title: "Comprar pan".into(),
                place: Some("Hogar › Cocina".into()),
                due: None,
                today: Date::constant(2026, 12, 12),
                recurrence: None,
                first: Weekday::Monday,
            },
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

    #[test]
    fn a_rule_is_summarized_naturally_in_both_languages() {
        use open_productivity_core::recurrence::From as Count;
        let rule = |interval, every, from| Recurrence {
            interval,
            every,
            from,
        };
        let due = Count::Due;
        let done = Count::Done;
        let cases = [
            (rule(1, Every::Days, due), "Cada día", "Every day"),
            (rule(3, Every::Days, due), "Cada 3 días", "Every 3 days"),
            (
                rule(
                    1,
                    Every::Weeks(vec![Weekday::Thursday, Weekday::Monday]),
                    due,
                ),
                "Cada semana: lun y jue",
                "Every week: Mon and Thu",
            ),
            (
                rule(
                    2,
                    Every::Weeks(vec![Weekday::Friday, Weekday::Monday, Weekday::Wednesday]),
                    due,
                ),
                "Cada 2 semanas: lun, mié y vie",
                "Every 2 weeks: Mon, Wed and Fri",
            ),
            (
                rule(1, Every::Months { day: 28 }, due),
                "Cada mes, el 28",
                "Every month on the 28th",
            ),
            (
                rule(2, Every::Months { day: 1 }, due),
                "Cada 2 meses, el 1",
                "Every 2 months on the 1st",
            ),
            (
                rule(1, Every::Years { month: 12, day: 28 }, due),
                "Cada año, el 28 dic",
                "Every year on Dec 28",
            ),
            (
                rule(10, Every::Days, done),
                "Cada 10 días, desde que se completa",
                "10 days after it is completed",
            ),
            (
                rule(1, Every::Weeks(vec![]), done),
                "Cada semana, desde que se completa",
                "1 week after it is completed",
            ),
        ];
        for (rule, es, en) in &cases {
            assert_eq!(repeat_summary(Language::Es, rule, Weekday::Monday), *es);
            assert_eq!(repeat_summary(Language::En, rule, Weekday::Monday), *en);
        }
        // The days follow the week of the workspace.
        let week = rule(1, Every::Weeks(vec![Weekday::Monday, Weekday::Sunday]), due);
        assert_eq!(
            repeat_summary(Language::En, &week, Weekday::Sunday),
            "Every week: Sun and Mon"
        );
        assert_eq!(ordinal(22), "22nd");
        assert_eq!(ordinal(13), "13th");
        assert_eq!(ordinal(31), "31st");
    }

    #[test]
    fn the_notice_of_a_task_that_comes_back_cuts_a_long_title() {
        let long = Cause::Repeats {
            title: "x".repeat(200),
            next: Date::constant(2026, 12, 31),
        };
        for l in [Language::Es, Language::En] {
            let said = cause(l, &long);
            assert!(said.chars().count() < 100, "{said}");
            assert!(said.contains('…'), "{said}");
        }
        let short = Cause::Repeats {
            title: "Sacar la basura".into(),
            next: Date::constant(2026, 12, 31),
        };
        assert_eq!(
            cause(Language::Es, &short),
            "Completada. «Sacar la basura» vuelve el jue 2026-12-31."
        );
        assert_eq!(
            cause(Language::En, &short),
            "Completed. “Sacar la basura” comes back on Thu 2026-12-31."
        );
    }
}
