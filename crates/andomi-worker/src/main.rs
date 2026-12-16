//! Stdio transport for andomi.worker/1. Never echo input lines or processor errors to logs.
mod output;
mod protocol;

use andomi_api::WORKER_PROTOCOL;
use std::{env, io, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "-V" || args[0] == "--version") {
        println!(
            "andomi-worker {} ({})",
            env!("CARGO_PKG_VERSION"),
            WORKER_PROTOCOL
        );
        return ExitCode::SUCCESS;
    }
    if args.first().is_some_and(|a| a == "--selftest") && args.len() <= 2 {
        if protocol::selftest().is_err() || output::selftest().is_err() {
            eprintln!("worker selftest failed");
            return ExitCode::FAILURE;
        }
        if args.len() == 2 {
            eprintln!("fixture selftest unavailable: processors not connected");
            return ExitCode::FAILURE;
        }
        println!("PASS: worker protocol and temporary output only");
        return ExitCode::SUCCESS;
    }
    let mut protocol = false;
    for pair in args.chunks(2) {
        match pair {
            [name, v] if name == "--protocol" && v == WORKER_PROTOCOL && !protocol => {
                protocol = true
            }
            [name, v] if name == "--models" && !v.is_empty() => (),
            [name, v] if name == "--log-level" && !v.is_empty() => (),
            _ => return ExitCode::from(2),
        }
    }
    if !protocol {
        return ExitCode::from(2);
    }
    match protocol::serve(io::stdin().lock(), io::stdout(), protocol::unavailable) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
