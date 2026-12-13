//! Where the upstream Path of Building Lua sources live.
//!
//! The app reads the fork's files directly and never edits them, so new
//! upstream data (tree versions, skills, items) is picked up by pulling the fork.

use std::path::PathBuf;

/// `POB_ENGINE_DIR` if set, otherwise the fork checked out next to this crate.
pub fn engine_dir() -> PathBuf {
    std::env::var_os("POB_ENGINE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../fork/PathOfBuilding-PoE2/src"
            ))
        })
}
