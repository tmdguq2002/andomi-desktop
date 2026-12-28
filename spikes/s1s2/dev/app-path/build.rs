//! Copies the app's Rust sources and makes only the substitutions listed here.
//! APP_SRC selects the version under test (default: the working tree).
use std::{fs, path::Path};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
        let (path, out) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            copy(&path, &out);
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let Ok(mut text) = fs::read_to_string(&path) else {
            continue;
        };
        let name = entry.file_name().into_string().unwrap();
        if name.ends_with(".rs") {
            // Commands are called as plain functions.
            text = text.replace("#[tauri::command]\n", "");
        }
        let mut must = |old: &str, new: &str| {
            assert!(text.contains(old), "{name}: {old}");
            text = text.replace(old, new);
        };
        match name.as_str() {
            "trial_ai.rs" | "siwc.rs" => {
                // Run the Windows storage code against shim/windows*.
                must("#[cfg(windows)]", "#[cfg(all())]");
                must("not(windows)", "any()");
                // The fake server is an HTTP proxy, so it still sees the real host names.
                must("https://", "http://");
                must(".https_only(true)", ".https_only(false)");
                if name == "trial_ai.rs" {
                    // ShellExecuteW comes from main.rs.
                    must("#[link(name = \"shell32\")]", "");
                }
            }
            // Serves the editor bundle; needs the real webview.
            "docs_helper.rs" => must("pub mod studio;\n", ""),
            _ => (),
        }
        fs::write(out, text).unwrap();
    }
}
fn main() {
    println!("cargo:rerun-if-env-changed=APP_SRC");
    println!("cargo:rustc-check-cfg=cfg(after)");
    let src = std::env::var("APP_SRC").unwrap_or_else(|_| "../../src-tauri/src".into());
    let out = std::env::var("OUT_DIR").unwrap();
    let to = Path::new(&out).join("app");
    let _ = fs::remove_dir_all(&to);
    copy(Path::new(&src), &to);
    // `#[path]` modules look for their children beside themselves.
    for (dir, file) in [("account", "siwc.rs"), ("docs_helper", "file.rs")] {
        fs::copy(to.join(dir).join(file), to.join(file)).unwrap();
    }
    if fs::read_to_string(to.join("trial_ai.rs"))
        .unwrap()
        .contains("provider: Option<Provider>")
    {
        println!("cargo:rustc-cfg=after");
    }
    let mods: String = [
        "account",
        "ai_http",
        "assist",
        "docs_helper",
        "logger",
        "logic",
        "prefs",
        "trial_ai",
    ]
    .iter()
    .map(|m| {
        format!(
            "#[path = \"{}/{m}.rs\"]\n#[allow(dead_code)]\nmod {m};\n",
            to.display()
        )
    })
    .collect();
    fs::write(Path::new(&out).join("mods.rs"), mods).unwrap();
}
