#[path = "build/compile.rs"]
mod compile;
#[path = "build/models.rs"]
mod models;

use std::path::PathBuf;

fn main() {
    for p in ["../data/ecus", "../data/vehicles", "../data/shared", "migrations", "build"] {
        println!("cargo:rerun-if-changed={p}");
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("opensdx.sqlite");
    compile::compile(
        "../data".as_ref(),
        "migrations/001_initial.sql".as_ref(),
        &out,
    )
    .expect("compiling data/ into opensdx.sqlite");

    // Tauri watches this bundled resource, so only touch it when the content
    // changed; otherwise every build would invalidate itself and rerun this script.
    let dest = PathBuf::from("opensdx.sqlite");
    let new = std::fs::read(&out).unwrap();
    if std::fs::read(&dest).map_or(true, |old| old != new) {
        std::fs::write(&dest, new).unwrap();
    }

    tauri_build::build()
}
