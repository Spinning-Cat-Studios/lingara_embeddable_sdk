//! The `knowledge_dir` property into the absolute directory K1 reads a
//! dialogue's `knowledge` file from (ADR 18.12.26h §8).
//!
//! An exported game's `res://` lives inside its `.pck`, and SQLite can only
//! open a file on disk, so a `res://` folder is copied, `*.sqlite` only, to
//! `user://lingara/knowledge/` at `start()` and that copy is what K1 reads. A
//! `user://` path is globalized; anything else is passed through, and K1
//! refuses it as `config` unless it is absolute. Empty is no directory, and
//! a dialogue with `knowledge` says `no_directory`.
//!
//! `directory` holds no Godot type, so `cargo test` drives it over a fake
//! `Files`; `GodotFiles` is the one Godot implementation.

use godot::classes::{DirAccess, ProjectSettings};
use godot::global::{Error, push_warning};
use godot::meta::ToGodot;
use godot::obj::Singleton;

/// Where a `res://` folder's databases are copied to.
pub const COPY_DIR: &str = "user://lingara/knowledge";

/// The file operations the copy needs.
pub trait Files {
    /// The file names (not paths) directly in `dir`; `None` when it cannot be opened.
    fn list(&self, dir: &str) -> Option<Vec<String>>;
    fn make_dir(&self, dir: &str) -> bool;
    fn copy(&self, from: &str, to: &str) -> bool;
    /// `ProjectSettings.globalize_path`.
    fn globalize(&self, path: &str) -> String;
}

/// The absolute directory K1 is given ("" for none), and every problem the
/// copy met. A failed copy still names the copy's directory, so a dialogue
/// says `missing` rather than nothing.
#[derive(Debug, Default, PartialEq)]
pub struct Resolved {
    pub dir: String,
    pub problems: Vec<String>,
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

/// The property, resolved: `res://` copied then globalized, `user://`
/// globalized, anything else as written.
pub fn directory(files: &dyn Files, property: &str) -> Resolved {
    let property = property.trim();
    if property.is_empty() {
        return Resolved::default();
    }
    if property.starts_with("user://") {
        return Resolved { dir: files.globalize(property), problems: Vec::new() };
    }
    if !property.starts_with("res://") {
        return Resolved { dir: property.to_owned(), problems: Vec::new() };
    }
    Resolved { dir: files.globalize(COPY_DIR), problems: copy_databases(files, property) }
}

/// Copies each `*.sqlite` directly in `from` to `COPY_DIR`, overwriting an
/// older copy, so a game update's file replaces the last one.
fn copy_databases(files: &dyn Files, from: &str) -> Vec<String> {
    let Some(names) = files.list(from) else {
        return vec![format!("knowledge_dir {from} cannot be opened")];
    };
    if !files.make_dir(COPY_DIR) {
        return vec![format!("{COPY_DIR} cannot be created")];
    }
    names
        .iter()
        .filter(|name| name.ends_with(".sqlite"))
        .filter(|name| !files.copy(&join(from, name), &join(COPY_DIR, name)))
        .map(|name| format!("{} cannot be copied to {COPY_DIR}", join(from, name)))
        .collect()
}

/// The engine's file system.
pub struct GodotFiles;

impl Files for GodotFiles {
    fn list(&self, dir: &str) -> Option<Vec<String>> {
        let dir = DirAccess::open(dir)?;
        Some(dir.get_files().as_slice().iter().map(|name| name.to_string()).collect())
    }

    fn make_dir(&self, dir: &str) -> bool {
        DirAccess::make_dir_recursive_absolute(dir) == Error::OK
    }

    fn copy(&self, from: &str, to: &str) -> bool {
        DirAccess::copy_absolute(from, to) == Error::OK
    }

    fn globalize(&self, path: &str) -> String {
        ProjectSettings::singleton().globalize_path(path).to_string()
    }
}

/// `start()`'s directory, each problem a warning in the editor's output.
pub fn resolve(property: &str) -> String {
    let resolved = directory(&GodotFiles, property);
    for problem in &resolved.problems {
        push_warning(&[format!("LingaraEmbed: {problem}").to_variant()]);
    }
    resolved.dir
}
