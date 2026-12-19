use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let web_dist_index = manifest_dir.join("../web/dist/index.html");
    let profile = env::var("PROFILE").unwrap_or_default();

    println!("cargo:rerun-if-changed=../web/dist");
    println!("cargo:rerun-if-changed=migrations/0001_init.sql");

    if profile == "release" && !web_dist_index.exists() {
        panic!(
            "Release build requires built web assets at `{}`. Run `npm run build` first.",
            web_dist_index.display()
        );
    }
}
