//! Line-oriented local bridge for dev/real-model-qa.mjs.
use andomi_hwpdoc::{
    inspect,
    skill::{flow, stream::BlockStream},
};
use serde_json::{json, Value as V};
use std::io::BufRead;

fn run(q: V) -> Result<V, &'static str> {
    let state = &q["state"];
    let text = &q["text"];
    let code = q["code"].as_str();
    let reply = || q["reply"].as_str().ok_or("invalid_input");
    match q["op"].as_str().unwrap_or_default() {
        "instructions" => Ok(json!(flow::instructions(
            q["today"].as_str().ok_or("invalid_input")?
        ))),
        "chat" => flow::chat(state, text).map(V::Array),
        "chat_accept" => flow::accept(state, text, reply()?),
        "draft" => flow::draft(state, text, code).map(V::Array),
        "draft_view" => {
            let mut stream = BlockStream::default();
            stream.push(reply()?);
            let Some(doc) = stream.document() else {
                return Ok(V::Null);
            };
            let out = q["out"].as_str().ok_or("invalid_input")?;
            let (bytes, start) = flow::preview(state, doc, stream.done())?;
            std::fs::write(out, bytes).map_err(|_| "write")?;
            Ok(json!({"data":out,"start":start}))
        }
        "draft_accept" => {
            let out = q["out"].as_str().ok_or("invalid_input")?;
            let mut bytes = vec![];
            let mut result = flow::finish(state, text, reply()?, code.is_some(), |b| {
                bytes = b;
                out.into()
            })?;
            let summary =
                inspect(&bytes, &andomi_docfmt::load_rules(None).rules).map_err(|_| "inspect")?;
            std::fs::write(out, bytes).map_err(|_| "write")?;
            result["tables"] = json!(summary.tables);
            let mut stream = BlockStream::default();
            result["firstBlock"] = json!(q["deltas"].as_array().and_then(|a| a
                .iter()
                .position(|v| stream.push(v.as_str().unwrap_or_default()))));
            Ok(result)
        }
        _ => Err("invalid_input"),
    }
}
fn main() {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let result = serde_json::from_str(&line)
            .map_err(|_| "invalid_input")
            .and_then(run)
            .unwrap_or_else(|error| json!({"error":error,"retryable":flow::retryable(error)}));
        println!("{result}");
    }
}
