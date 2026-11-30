//! Generates `$OUT_DIR/bundled_bots.rs` from `.gbot` files inside `../bots/`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let bots_dir = manifest_dir.join("../bots");
    println!("cargo:rerun-if-changed={}", bots_dir.display());

    let mut entries: Vec<(String, String, String, PathBuf)> = Vec::new();
    if bots_dir.is_dir() {
        collect_gbots(&bots_dir, &bots_dir, &mut entries);
    }
    entries.sort_by(|a, b| a.2.to_lowercase().cmp(&b.2.to_lowercase()));

    let mut out = String::from(
        "pub struct BundledBot {\n\
         \x20   pub name: &'static str,\n\
         \x20   pub file_name: &'static str,\n\
         \x20   pub rel_path: &'static str,\n\
         \x20   pub json: &'static str,\n\
         }\n\n\
         pub const BUNDLED_BOTS: &[BundledBot] = &[\n",
    );

    for (_category, name, rel_path, abs_path) in entries {
        let file_name = abs_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bot.gbot");
        let abs_literal = abs_path.to_string_lossy().replace('\\', "/");
        out.push_str(&format!(
            "    BundledBot {{\n\
             \x20       name: {name:?},\n\
             \x20       file_name: {file_name:?},\n\
             \x20       rel_path: {rel_path:?},\n\
             \x20       json: include_str!({abs_literal:?}),\n\
             \x20   }},\n"
        ));
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("bundled_bots.rs"), out).expect("write bundled_bots.rs");
}

fn collect_gbots(root: &Path, dir: &Path, out: &mut Vec<(String, String, String, PathBuf)>) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = read_dir.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_dir() {
            collect_gbots(root, &path, out);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gbot"))
        {
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let category = rel
                .parent()
                .and_then(|p| {
                    let s = p.to_string_lossy().replace('\\', "/");
                    if s.is_empty() {
                        None
                    } else {
                        Some(s.replace('/', " / "))
                    }
                })
                .unwrap_or_else(|| "General".to_string());
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("bot")
                .to_string();
            out.push((category, name, rel_str, path));
        }
    }
}
