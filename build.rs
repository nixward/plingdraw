//! Finds the files that some tests compare with, which cannot be in the repository.
//!
//! Tests that need them are ignored where they are missing, so that they do not seem to pass.

use std::env;
use std::path::{Path, PathBuf};

/// The disc of RISC OS in RPCEmu, if it is not in the usual place.
const VARIABLE: &str = "PLINGDRAW_HOSTFS";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed={VARIABLE}");
    println!("cargo:rustc-check-cfg=cfg(has_risc_os, has_draw_image)");

    let hostfs = env::var_os(VARIABLE).map(PathBuf::from).unwrap_or_else(|| {
        let home = env::var_os("HOME").unwrap_or_default();
        Path::new(&home).join("RPCEmu/machines/New Machine/hostfs")
    });
    println!("cargo:rustc-env={VARIABLE}={}", hostfs.display());
    let parts = [
        "!Boot/RO350Hook/Apps/!Draw",
        "Documents/UserGuide/DrawTutor",
    ];
    if parts.map(|part| watched(&hostfs.join(part))) == [true; 2] {
        println!("cargo:rustc-cfg=has_risc_os");
    }
    // A copy of `!Draw` from the memory of RPCEmu: see `docs/re-draw-binary.md`.
    if watched(Path::new("artifacts/draw_unsqueezed_8000.bin")) {
        println!("cargo:rustc-cfg=has_draw_image");
    }
}

/// Whether there is such a file. Cargo runs this again if it changes.
///
/// A missing one is not watched, as Cargo would then build everything each time. Touch this
/// file after adding it.
fn watched(path: &Path) -> bool {
    let exists = path.exists();
    if exists {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    exists
}
