// SPDX-License-Identifier: GPL-3.0-or-later

//! What the illustrated empty lists say.

use super::pick;
use crate::design::scenes::Scene;
use open_productivity_core::Language;

/// What a screen reader says of the picture, short, and only once: it is not read again at
/// every frame.
pub fn scene_description(l: Language, scene: Scene) -> &'static str {
    match scene {
        Scene::How => pick(
            l,
            "Una tarea se anota, encuentra su día y se completa",
            "A task is written down, finds its day and is completed",
        ),
        Scene::Sunset => pick(
            l,
            "Python mira la puesta de sol desde un muelle",
            "Python watches the sunset from a pier",
        ),
        Scene::Summit => pick(
            l,
            "Python en la cumbre, junto a una bandera",
            "Python on the summit, next to a flag",
        ),
        Scene::Nap => pick(l, "Python duerme", "Python sleeps"),
    }
}

pub fn first_task_title(l: Language) -> &'static str {
    pick(
        l,
        "Tu primera tarea empieza aquí",
        "Your first task starts here",
    )
}

/// The three steps: how it is called, what it says, and a shorter saying for a narrow window.
pub fn first_step(l: Language, step: usize) -> (&'static str, &'static str, &'static str) {
    match step {
        0 => (
            pick(l, "Anota", "Write"),
            pick(
                l,
                "Escribe y pulsa Enter. También entiende «Comprar pan mañana 18:00 #cocina».",
                "Type and press Enter. It also understands “Buy bread tomorrow 18:00 #kitchen”.",
            ),
            pick(l, "Escribe y pulsa Enter.", "Type and press Enter."),
        ),
        1 => (
            pick(l, "Ordena", "Sort"),
            pick(
                l,
                "Dale un día, un grupo o una prioridad, y mírala en lista, semana o tablero.",
                "Give it a day, a group or a priority, and see it as a list, a week or a board.",
            ),
            pick(
                l,
                "Dale día, grupo o prioridad.",
                "Give it a day, group or priority.",
            ),
        ),
        _ => (
            pick(l, "Completa", "Complete"),
            pick(
                l,
                "Marca la casilla. Si te equivocas, Ctrl+Z la devuelve.",
                "Tick the box. If you slip, Ctrl+Z brings it back.",
            ),
            pick(l, "Marca la casilla.", "Tick the box."),
        ),
    }
}

pub fn first_task_button(l: Language) -> &'static str {
    pick(l, "Crear mi primera tarea", "Create my first task")
}

pub fn next_up(l: Language) -> &'static str {
    pick(l, "Lo próximo", "Up next")
}

pub fn done_today_title(l: Language) -> &'static str {
    pick(l, "Listo por hoy", "Done for today")
}

fn tasks_done(l: Language, count: usize) -> String {
    match (l, count) {
        (Language::Es, 1) => "1 tarea".into(),
        (Language::En, 1) => "1 task".into(),
        (Language::Es, _) => format!("{count} tareas"),
        (Language::En, _) => format!("{count} tasks"),
    }
}

/// "Completaste 4 tareas, y una venía atrasada. Lo demás puede esperar."
pub fn done_today_body(l: Language, done: usize, overdue: usize) -> String {
    let late = match (l, overdue) {
        (_, 0) => String::new(),
        (Language::Es, 1) => ", y una venía atrasada".into(),
        (Language::En, 1) => ", and one was overdue".into(),
        (Language::Es, n) => format!(", y {n} venían atrasadas"),
        (Language::En, n) => format!(", and {n} were overdue"),
    };
    match l {
        Language::Es => format!(
            "Completaste {}{late}. Lo demás puede esperar.",
            tasks_done(l, done)
        ),
        Language::En => format!(
            "You completed {}{late}. The rest can wait.",
            tasks_done(l, done)
        ),
    }
}

/// "Universidad está al día", or, for a list that is not a group, "Todo al día".
pub fn up_to_date_title(l: Language, group: Option<&str>) -> String {
    match (l, group) {
        (Language::Es, Some(name)) => format!("{name} está al día"),
        (Language::En, Some(name)) => format!("{name} is up to date"),
        (Language::Es, None) => "Todo al día".into(),
        (Language::En, None) => "All caught up".into(),
    }
}

/// "Completaste sus 3 tareas de hoy. No queda ninguna pendiente."
pub fn up_to_date_body(l: Language, done: usize, group: bool) -> String {
    match (l, group, done) {
        (Language::Es, true, 1) => {
            "Completaste su tarea de hoy. No queda ninguna pendiente.".into()
        }
        (Language::Es, true, n) => {
            format!("Completaste sus {n} tareas de hoy. No queda ninguna pendiente.")
        }
        (Language::Es, false, 1) => {
            "Completaste 1 tarea de hoy. No queda ninguna pendiente.".into()
        }
        (Language::Es, false, n) => {
            format!("Completaste {n} tareas de hoy. No queda ninguna pendiente.")
        }
        (Language::En, true, 1) => {
            "You completed its task of today. Nothing is left pending.".into()
        }
        (Language::En, true, n) => {
            format!("You completed its {n} tasks of today. Nothing is left pending.")
        }
        (Language::En, false, 1) => "You completed 1 task today. Nothing is left pending.".into(),
        (Language::En, false, n) => {
            format!("You completed {n} tasks today. Nothing is left pending.")
        }
    }
}
