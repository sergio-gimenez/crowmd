//! Where a note's pictures go: pasted and dropped images are kept in an
//! `assets` folder next to the note, and linked by a relative path.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

pub const FOLDER: &str = "assets";

const EXTENSIONS: [&str; 10] = ["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "bmp", "tif", "tiff"];

pub fn is_image(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Links `src` from a note in `dir`, copying it to the assets folder unless
/// it is already somewhere under `dir`. Returns the Markdown.
pub fn add_file(dir: &Path, src: &Path) -> io::Result<String> {
    let alt = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if let Ok(inside) = src.strip_prefix(dir) {
        if inside.components().all(|c| matches!(c, Component::Normal(_))) {
            return Ok(markdown(&alt, inside));
        }
    }
    let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
    let stored = store(dir, &name, &fs::read(src)?)?;
    Ok(markdown(&alt, &stored))
}

/// Saves a pasted picture as `name` in the assets folder. Returns the Markdown.
pub fn add_bytes(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<String> {
    Ok(markdown("", &store(dir, name, bytes)?))
}

/// Writes `assets/name`, or `assets/name-2` and so on when that name holds
/// something else: a file already there is never overwritten.
fn store(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let folder = dir.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let as_path = Path::new(name);
    let stem = as_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
    let ext = as_path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut n = 1;
    loop {
        let file = if n == 1 { format!("{stem}{ext}") } else { format!("{stem}-{n}{ext}") };
        let path = folder.join(&file);
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(bytes) {
                    let _ = fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(Path::new(FOLDER).join(file));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read(&path).is_ok_and(|old| old == bytes) {
                    return Ok(Path::new(FOLDER).join(file));
                }
                n += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

fn markdown(alt: &str, path: &Path) -> String {
    let mut text = String::new();
    for c in alt.chars() {
        if matches!(c, '[' | ']' | '\\' | '*' | '_' | '`' | '$' | '<') {
            text.push('\\');
        }
        text.push(if c.is_control() { ' ' } else { c });
    }
    let mut url = String::new();
    for c in path.to_string_lossy().chars() {
        if c.is_whitespace() || c.is_control() || matches!(c, '%' | '(' | ')' | '<' | '>' | '#' | '?' | '\\' | '"') {
            let mut b = [0; 4];
            for byte in c.encode_utf8(&mut b).bytes() {
                url.push_str(&format!("%{byte:02X}"));
            }
        } else {
            url.push(c);
        }
    }
    format!("![{text}]({url})")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("lucent-images-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(d.join("note")).unwrap();
            Dir(d)
        }
        fn note(&self) -> PathBuf {
            self.0.join("note")
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn knows_images() {
        assert!(is_image(Path::new("a/b.PNG")));
        assert!(is_image(Path::new("b.jpeg")));
        assert!(!is_image(Path::new("note.md")));
        assert!(!is_image(Path::new("png")));
    }

    #[test]
    fn never_overwrites_and_reuses_the_same_picture() {
        let d = Dir::new("names");
        assert_eq!(add_bytes(&d.note(), "p.png", b"one").unwrap(), "![](assets/p.png)");
        assert_eq!(add_bytes(&d.note(), "p.png", b"two").unwrap(), "![](assets/p-2.png)");
        assert_eq!(add_bytes(&d.note(), "p.png", b"one").unwrap(), "![](assets/p.png)");
        assert_eq!(fs::read(d.note().join("assets/p.png")).unwrap(), b"one");
        assert_eq!(fs::read(d.note().join("assets/p-2.png")).unwrap(), b"two");
    }

    #[test]
    fn copies_only_what_is_outside_the_folder() {
        let d = Dir::new("copy");
        let out = d.0.join("My photo (1).png");
        fs::write(&out, b"x").unwrap();
        assert_eq!(add_file(&d.note(), &out).unwrap(), "![My photo (1)](assets/My%20photo%20%281%29.png)");
        assert_eq!(fs::read(d.note().join("assets/My photo (1).png")).unwrap(), b"x");
        let inside = d.note().join("figs");
        fs::create_dir_all(&inside).unwrap();
        fs::write(inside.join("a.png"), b"y").unwrap();
        assert_eq!(add_file(&d.note(), &inside.join("a.png")).unwrap(), "![a](figs/a.png)");
        assert!(!d.note().join("assets/a.png").exists());
        assert!(add_file(&d.note(), &d.0.join("missing.png")).is_err());
    }

    #[test]
    fn escapes_links() {
        assert_eq!(markdown("a[b]_c", Path::new("assets/100%é #1.png")), "![a\\[b\\]\\_c](assets/100%25é%20%231.png)");
    }
}
