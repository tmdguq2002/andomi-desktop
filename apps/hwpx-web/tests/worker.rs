use serde_json::Value;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn worker(op: &str, input: &[u8]) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hwpx-web"))
        .env_clear()
        .args(["doc-worker", op, "0", "0"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn uploaded_documents() {
    let rules = andomi_docfmt::Rules::from_json(include_str!(
        "../../../crates/andomi-docfmt/rules/general.v1.json"
    ))
    .unwrap();
    let blank = andomi_hwpdoc::create(&[], &rules, None).unwrap().bytes;
    assert!(worker("check", &blank)["Ok"].is_object());
    assert!(worker("polish-targets", &blank)["Ok"].is_array());
    assert_eq!(worker("check", b"DOCUMENT_MARK")["Err"], "invalid_file");
    assert_eq!(
        worker("check", &vec![0; 20 * 1024 * 1024 + 1])["Err"],
        "too_large"
    );
}

#[test]
fn limits_apply_before_document_parsing() {
    use std::io::Cursor;
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for index in 0..2 {
        zip.start_file(format!("Contents/section{index}.xml"), options)
            .unwrap();
        zip.write_all(b"<section>").unwrap();
        zip.write_all(&b"<hp:p/>".repeat(50_001)).unwrap();
        zip.write_all(b"</section>").unwrap();
    }
    let file = zip.finish().unwrap().into_inner();
    for op in ["check", "paragraph", "polish-targets"] {
        assert_eq!(worker(op, &file)["Err"], "too_large");
    }
}
