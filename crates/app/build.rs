// SPDX-License-Identifier: GPL-3.0-or-later

//! Embeds the icon in the Windows executable as resource 1, which is the one the window
//! and the taskbar look for.

fn main() {
    println!("cargo:rerun-if-changed=assets/logos/open-productivity.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = dir.join("assets/logos/open-productivity.ico");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc = out.join("icon.rc");
    // The resource compiler wants forward slashes inside the quotes.
    let line = format!(
        "1 ICON \"{}\"\n",
        ico.display().to_string().replace('\\', "/")
    );
    std::fs::write(&rc, line).unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
