//! Embeds everything under `assets/web`, deflated, and computes a content
//! hash, so the preview's files can be unpacked once per version into the
//! cache dir. Without the `mermaid` feature, Mermaid is left out.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/web");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mermaid = std::env::var_os("CARGO_FEATURE_MERMAID").is_some();
    println!("cargo:rerun-if-changed=assets/web");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    mermaid.hash(&mut hasher);
    let mut code = String::from("/// (path, deflated, bytes)\npub static FILES: &[(&str, bool, &[u8])] = &[\n");
    for (i, f) in files.iter().enumerate() {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if !mermaid && rel.starts_with("mermaid/") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", f.display());
        let data = std::fs::read(f).unwrap();
        rel.hash(&mut hasher);
        data.hash(&mut hasher);
        // Fonts and images are compressed already.
        let packed = !rel.ends_with(".woff2") && !rel.ends_with(".png");
        let bytes = if packed { miniz_oxide::deflate::compress_to_vec(&data, 9) } else { data };
        let blob = out_dir.join(format!("asset-{i}.bin"));
        std::fs::write(&blob, &bytes).unwrap();
        code.push_str(&format!("    ({rel:?}, {packed}, include_bytes!({:?})),\n", blob.display().to_string()));
    }
    code.push_str("];\n");
    code.push_str(&format!("pub const HASH: &str = \"{:016x}\";\n", hasher.finish()));
    std::fs::write(out_dir.join("assets_gen.rs"), code).unwrap();
}
