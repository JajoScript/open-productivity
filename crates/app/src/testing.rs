// SPDX-License-Identifier: GPL-3.0-or-later

//! Two or more computers on one workspace folder, for the tests of the state and of the
//! screens: each has its own data folder, preferences and identity.

use std::path::{Path, PathBuf};

use open_productivity_core::{Device, Weekday, this_device};

use crate::state::{Dirs, Session};

pub struct Machine {
    pub dirs: Dirs,
    pub device: Device,
}

/// A computer named `name`, whose folders are inside `base`.
pub fn machine(base: &Path, name: &str) -> Machine {
    let dirs = Dirs {
        data: base.join(format!("data-{name}")),
        config: base.join(format!("config-{name}")),
    };
    let device = Device {
        name: name.to_string(),
        ..this_device(&dirs.data).unwrap()
    };
    Machine { dirs, device }
}

/// The application started on `machine`, with nothing open.
pub fn session_on(machine: &Machine) -> Session {
    Session::with_device(
        machine.dirs.clone(),
        Some("es".into()),
        Ok(machine.device.clone()),
    )
}

pub fn open_on(machine: &Machine, root: &Path) -> Session {
    let mut session = session_on(machine);
    session.open(root);
    session
}

/// What the application does after a change, once the wait is over.
pub fn publish(session: &mut Session) {
    let job = session.take_publish_job().expect("something to publish");
    job.run().unwrap();
}

/// Both computers changed the workspace after "a" published it.
pub fn diverged(base: &Path) -> (Machine, Machine, PathBuf) {
    let (a, b) = (machine(base, "a"), machine(base, "b"));
    let root = base.join("ws").join("Shared");
    let mut at_a = session_on(&a);
    at_a.create(&root);
    at_a.set_first_weekday(Weekday::Tuesday);
    publish(&mut at_a);
    let mut at_b = open_on(&b, &root);
    at_b.set_first_weekday(Weekday::Thursday);
    at_a.set_first_weekday(Weekday::Wednesday);
    publish(&mut at_a);
    publish(&mut at_b);
    (a, b, root)
}

/// Computers named `names`, all of which changed the workspace separately. `a` published
/// first and the others recovered it before anyone changed it again, so none contains
/// another: a computer that never had the workspace is asked about all of them.
pub fn many_diverged(base: &Path, names: &[&str]) -> (Vec<Machine>, PathBuf) {
    let root = base.join("ws").join("Shared");
    let machines: Vec<Machine> = names.iter().map(|n| machine(base, n)).collect();
    let mut first = session_on(&machines[0]);
    first.create(&root);
    first.set_first_weekday(Weekday::Tuesday);
    publish(&mut first);
    let mut others: Vec<Session> = machines[1..]
        .iter()
        .map(|machine| open_on(machine, &root))
        .collect();
    for (i, session) in others.iter_mut().enumerate() {
        session.set_first_weekday(Weekday::ALL[(i + 2) % 7]);
        publish(session);
    }
    first.set_first_weekday(Weekday::Sunday);
    publish(&mut first);
    (machines, root)
}
