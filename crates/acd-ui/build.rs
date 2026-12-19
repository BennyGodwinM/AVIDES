//! Lists every `examples/*.toml` at build time so the start screen offers new examples automatically.
use std::path::PathBuf;

// Embed the AVIDES icon in acd-ui.exe so Explorer, shortcuts, the taskbar and Alt-Tab show it.
fn embed_icon() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icons/acd.ico");
        res.set("ProductName", "AVIDES");
        res.set("FileDescription", "AVIDES");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the Windows icon: {e}");
        }
    }
    println!("cargo:rerun-if-changed=../../assets/icons/acd.ico");
}

fn list_examples() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../examples");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "toml"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut out = String::from("pub const ALL: &[(&str, &str)] = &[\n");
    for f in files {
        let abs = f.clone();
        let stem = f.file_stem().unwrap().to_string_lossy().into_owned();
        out.push_str(&format!(
            "    ({stem:?}, include_str!({:?})),\n",
            abs.display().to_string()
        ));
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("examples_gen.rs");
    std::fs::write(dest, out).unwrap();
}

/// Lists the user-guide pages the assistant can search (docs/{getting-started,reference,workflow,theory}/*.md)
/// as `(key, include_str)` pairs, so a new page is searchable without touching code.
fn list_guide_pages() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../docs");
    let mut out = String::from("pub const PAGES: &[(&str, &str)] = &[\n");
    for dir in ["getting-started", "reference", "workflow", "theory"] {
        println!("cargo:rerun-if-changed={}", root.join(dir).display());
        let mut files: Vec<_> = std::fs::read_dir(root.join(dir))
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        files.sort();
        for f in files {
            if f.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let stem = f.file_stem().unwrap().to_string_lossy().to_string();
            let abs = f.canonicalize().unwrap();
            out.push_str(&format!(
                "    (\"{dir}/{stem}\", include_str!(r#\"{}\"#)),\n",
                abs.display()
            ));
        }
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("guide_pages.rs");
    std::fs::write(dest, out).unwrap();
}

fn main() {
    embed_icon();
    list_examples();
    list_guide_pages();
}
