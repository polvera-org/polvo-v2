use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "src/storage/sqlite/migration_name.rs"]
mod migration_name;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let web_dist_index = manifest_dir.join("../web/dist/index.html");
    let profile = env::var("PROFILE").unwrap_or_default();

    println!("cargo:rerun-if-changed=../web/dist");
    println!("cargo:rerun-if-changed=migrations/sqlite");
    println!("cargo:rerun-if-changed=../../extensions");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    embed_migrations(
        &manifest_dir.join("migrations/sqlite"),
        &out_dir.join("sqlite_migrations.rs"),
    );

    if profile == "release" && !web_dist_index.exists() {
        panic!(
            "Release build requires built web assets at `{}`. Run `npm run build` first.",
            web_dist_index.display()
        );
    }
}

/// Writes a Rust slice with every migration in `dir`, in filename order, so
/// that adding a migration only means adding a file.
fn embed_migrations(dir: &Path, out_file: &Path) {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(dir).expect("read the migrations folder") {
        let path = entry.expect("read the migrations folder").path();
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| panic!("migration file name is not UTF-8: {}", path.display()));
        // Files such as `.DS_Store` or editor swap files are not migrations.
        if file_name.starts_with('.') {
            continue;
        }
        match migration_name::parse_migration_file_name(file_name) {
            Ok(name) => files.push((name.to_string(), path)),
            Err(message) => panic!("{message}"),
        }
    }
    files.sort();

    let mut source = String::from("&[\n");
    for (name, path) in &files {
        let path = path.to_str().expect("migration path is UTF-8");
        writeln!(
            source,
            "    Migration {{ name: {name:?}, sql: include_str!({path:?}) }},"
        )
        .expect("write to a string");
    }
    source.push_str("]\n");
    fs::write(out_file, source).expect("write the embedded migration list");
}
