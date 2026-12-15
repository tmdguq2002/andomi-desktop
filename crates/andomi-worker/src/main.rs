//! andomi-worker skeleton. The NDJSON loop, `--selftest` and cancellation are BE-10.

fn banner() -> String {
    format!(
        "andomi-worker {} ({}, processors: {})",
        env!("CARGO_PKG_VERSION"),
        andomi_processors::protocol(),
        andomi_processors::registered_helper_ids().len()
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("{}", banner());
        return;
    }
    eprintln!("{}: protocol loop not implemented yet (BE-10)", banner());
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    #[test]
    fn banner_names_protocol() {
        assert!(super::banner().contains("andomi.worker/1"));
    }
}
