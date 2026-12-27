//! A best-effort preview only. Decode complete values at canonical paths.
//! The final parser sees the original bytes, independently of this scanner.
use super::{parts, privacy, V};
use serde_json::json;

pub enum Update<'a> {
    Thinking,
    Text(&'a str),
    Rendering,
    Restart,
}

/// Shared by IPC and the Studio replay fixtures, including retries.
#[derive(Default)]
pub struct Events {
    seq: u64,
    writing: bool,
    scanner: BlockStream,
}
impl Events {
    pub fn update(&mut self, id: &str, update: Update<'_>) -> Vec<V> {
        let mut events = match update {
            Update::Thinking => vec![json!({"kind":"stage","stage":"thinking"})],
            Update::Rendering => vec![json!({"kind":"stage","stage":"rendering"})],
            Update::Restart => {
                self.writing = false;
                self.scanner = BlockStream::default();
                vec![json!({"kind":"restart"})]
            }
            Update::Text(delta) => {
                let mut blocks = self.scanner.push(delta);
                if !self.writing && !blocks.is_empty() {
                    self.writing = true;
                    blocks.insert(0, json!({"kind":"stage","stage":"writing"}));
                }
                blocks
            }
        };
        for event in &mut events {
            event["id"] = json!(id);
            event["seq"] = json!(self.seq);
            self.seq += 1;
        }
        events
    }
}
struct Frame {
    start: usize,
    key: V,
}
#[derive(Default)]
pub struct BlockStream {
    buf: String,
    stack: Vec<Frame>,
    quoted: Option<usize>,
    escaped: bool,
    stopped: bool,
}
impl BlockStream {
    pub fn push(&mut self, delta: &str) -> Vec<V> {
        let mut events = vec![];
        for c in delta.chars() {
            if self.stopped {
                break;
            }
            if self.stack.is_empty() && c != '{' {
                continue;
            }
            let pos = self.buf.len();
            self.buf.push(c);
            if let Some(start) = self.quoted {
                if self.escaped {
                    self.escaped = false
                } else if c == '\\' {
                    self.escaped = true
                } else if c == '"' {
                    self.quoted = None;
                    if let Some(top) = self.stack.last_mut().filter(|f| f.key.is_null()) {
                        top.key = serde_json::from_str(&self.buf[start..]).unwrap_or_default()
                    } else {
                        self.complete(start, &mut events)
                    }
                }
                continue;
            }
            match c {
                '"' => self.quoted = Some(pos),
                '{' | '[' => {
                    if self.stack.len() >= 128 {
                        self.stopped = true;
                        break;
                    }
                    self.stack.push(Frame {
                        start: pos,
                        key: if c == '[' { json!(0) } else { V::Null },
                    })
                }
                ',' => {
                    if let Some(f) = self.stack.last_mut() {
                        f.key = f.key.as_u64().map_or(V::Null, |i| json!(i + 1))
                    }
                }
                '}' | ']' => {
                    if let Some(f) = self.stack.pop() {
                        if self.stack.is_empty() {
                            self.stopped = true
                        } else {
                            self.complete(f.start, &mut events)
                        }
                    }
                }
                _ => (),
            }
        }
        events
    }
    fn complete(&mut self, start: usize, out: &mut Vec<V>) {
        if self.stack.len() > 4 {
            return;
        }
        let path: Vec<_> = self.stack.iter().map(|f| f.key.clone()).collect();
        let role = match path.as_slice() {
            [key]
                if matches!(
                    key.as_str(),
                    Some("title" | "subtitle" | "purpose" | "summary" | "receiver")
                ) =>
            {
                key.as_str().unwrap()
            }
            [k, i, t] if k == "sections" && i.is_number() && t == "title" => "heading",
            [k, i] if k == "attachments" && i.is_number() => "attachment",
            [k, i] if k == "blocks" && i.is_number() => "",
            [k, i, b, j] if k == "sections" && i.is_number() && b == "blocks" && j.is_number() => {
                ""
            }
            [k, i] if k == "body" && i.is_number() => "body",
            _ => return,
        };
        let Ok(v) = serde_json::from_str::<V>(&self.buf[start..]) else {
            self.stopped = true;
            return;
        };
        if role == "body" && v.get("box").is_none() {
            self.body(v, path, out);
            return;
        }
        if privacy::json(&v) {
            self.stopped = true;
            return;
        }
        let mut event = json!({"kind":"block","path":path});
        let (role, value) = match role {
            "" => {
                let Some(key) = [
                    "num", "circle", "square", "agenda", "dash", "bullet", "note", "table",
                ]
                .into_iter()
                .find(|k| v.get(k).is_some()) else {
                    return;
                };
                if key == "table" {
                    let t = &v[key];
                    if t["header"].is_array() && t["rows"].is_array() {
                        out.push(json!({"kind":"block","path":path,"role":"table","header":t["header"],"rows":t["rows"]}))
                    }
                    return;
                }
                (key, &v[key])
            }
            "body" => {
                let b = &v["box"];
                let mut runs = vec![];
                for item in
                    std::iter::once(&b["title"]).chain(b["items"].as_array().into_iter().flatten())
                {
                    if !runs.is_empty() {
                        runs.push(("\n", false))
                    }
                    runs.extend(parts(item).unwrap_or_default())
                }
                out.push(json!({"kind":"block","path":path,"role":"box","runs":runs}));
                return;
            }
            _ => (role, &v),
        };
        if let Ok(mut runs) = parts(value) {
            if let Some(when) = v["when"].as_str() {
                runs.extend([(" ", false), (when, false)])
            }
            event["role"] = json!(role);
            event["runs"] = json!(runs);
            out.push(event)
        }
    }

    // Subitems close before their parent. Visit the completed tree in reading
    // order so a private parent also suppresses all following subitems.
    fn body(&mut self, mut v: V, mut path: Vec<V>, out: &mut Vec<V>) {
        let Some(object) = v.as_object_mut() else {
            return;
        };
        let children = object.remove("sub");
        if privacy::json(&v) {
            self.stopped = true;
            return;
        }
        if let Ok(runs) = parts(&v["text"]) {
            out.push(json!({"kind":"block","role":"text","path":path,"level":path.len()/2-1,"runs":runs}));
        }
        if path.len() >= 12 {
            return;
        }
        if let Some(V::Array(children)) = children {
            path.push(json!("sub"));
            for (i, item) in children.into_iter().enumerate() {
                path.push(json!(i));
                self.body(item, path.clone(), out);
                if self.stopped {
                    return;
                }
                path.pop();
            }
        }
    }
}

#[derive(Default)]
pub struct ChatEvents {
    seq: u64,
    pending: String,
    hidden: bool,
}
impl ChatEvents {
    pub fn push(&mut self, id: &str, delta: &str) -> Option<V> {
        if self.hidden {
            return None;
        }
        self.pending.push_str(delta);
        if self.seq == 0 {
            let head = self.pending.trim_start();
            if head.starts_with('{') || head.starts_with("```") {
                self.hidden = true;
                return None;
            }
            if "```".starts_with(head) {
                return None;
            }
        }
        // Keep a possible marker prefix across arbitrary UTF-8 delta boundaries.
        let mut end = self.pending.len();
        for (i, _) in self.pending.match_indices('[') {
            let tail = &self.pending[i..];
            let markers = ["[[작성]]", "[[JSON]]"];
            if markers.iter().any(|s| tail.starts_with(s)) {
                self.hidden = true;
                end = i;
                break;
            }
            if markers.iter().any(|s| s.starts_with(tail)) {
                end = i;
                break;
            }
        }
        let out: String = self.pending.drain(..end).collect();
        if out.is_empty() {
            return None;
        }
        let event = json!({"id":id,"seq":self.seq,"kind":"text","text":out});
        self.seq += 1;
        Some(event)
    }
}
