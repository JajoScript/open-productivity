// SPDX-License-Identifier: GPL-3.0-or-later

//! Opening a workspace and the choice among conflicting versions.

use super::{group_device, pick, stamp};
use crate::state::clock::Stamp;
use open_productivity_core::Language;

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
