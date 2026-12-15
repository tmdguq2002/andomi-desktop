//! Writes the generated files, or with `--check` fails if they are out of date.

use std::process::ExitCode;

fn main() -> ExitCode {
    let check = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--check") => true,
        Some(other) => {
            eprintln!("unknown argument {other}; usage: andomi-api-codegen [--check]");
            return ExitCode::FAILURE;
        }
    };

    let mut stale = false;
    for (path, expected) in andomi_api::codegen::outputs() {
        if check {
            // Git may check files out with CRLF on Windows.
            let current = std::fs::read_to_string(&path).map(|text| text.replace("\r\n", "\n"));
            if current.ok().as_deref() != Some(expected.as_str()) {
                eprintln!("out of date: {}", path.display());
                stale = true;
            }
        } else {
            std::fs::create_dir_all(path.parent().expect("has a parent")).expect("create folder");
            std::fs::write(&path, expected).expect("write generated file");
            println!("wrote {}", path.display());
        }
    }
    if stale {
        eprintln!("run: cargo run -p andomi-api --features codegen --bin andomi-api-codegen");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
