//! A best-effort preview only. Decode complete values at canonical paths.
//! The final parser sees the original bytes, independently of this scanner.
use super::{privacy, V};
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
    rev: u64,
    minimum: usize,
    scanner: BlockStream,
}
impl Events {
    pub fn update(
        &mut self,
        id: &str,
        update: Update<'_>,
        mut emit: impl FnMut(V, Option<(&V, bool)>),
    ) {
        let mut send = |mut event: V, doc: Option<(&V, bool)>| {
            event["id"] = json!(id);
            event["seq"] = json!(self.seq);
            self.seq += 1;
            emit(event, doc)
        };
        match update {
            Update::Thinking => send(json!({"kind":"stage","stage":"thinking"}), None),
            Update::Rendering => send(json!({"kind":"stage","stage":"rendering"}), None),
            Update::Restart => {
                self.writing = false;
                self.scanner = BlockStream::default();
                send(json!({"kind":"restart"}), None)
            }
            Update::Text(delta) => {
                for c in delta.chars() {
                    if !self.scanner.push(c.encode_utf8(&mut [0; 4]))
                        || self.scanner.blocks < self.minimum
                    {
                        continue;
                    }
                    if !self.writing {
                        self.writing = true;
                        send(json!({"kind":"stage","stage":"writing"}), None);
                    }
                    self.minimum = self.scanner.blocks;
                    self.rev += 1;
                    send(
                        json!({"kind":"rev","rev":self.rev}),
                        Some((&self.scanner.doc, self.scanner.done)),
                    );
                }
            }
        }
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
    doc: V,
    blocks: usize,
    done: bool,
    ready: bool,
}
impl BlockStream {
    pub fn document(&self) -> Option<&V> {
        self.ready.then_some(&self.doc)
    }
    pub fn done(&self) -> bool {
        self.done
    }
    pub fn push(&mut self, delta: &str) -> bool {
        let mut changed = false;
        for c in delta.chars() {
            if self.stopped {
                break;
            }
            if self.stack.is_empty() && c != '{' {
                continue;
            }
            if self.buf.len() >= super::MAX_JSON_BYTES {
                self.stopped = true;
                break;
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
                        changed |= self.complete(start)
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
                            changed |= self.complete(f.start)
                        }
                    }
                }
                _ => (),
            }
        }
        changed
    }
    fn complete(&mut self, start: usize) -> bool {
        if self.stack.len() > 4 {
            return false;
        }
        let path: Vec<_> = self.stack.iter().map(|f| &f.key).collect();
        let key = path[0].as_str().unwrap_or_default();
        let section = key == "sections" && path.len() > 2 && path[1].is_u64();
        let block = matches!(key, "blocks" | "body") && path.len() == 2 && path[1].is_u64()
            || section && path.len() == 4 && path[2] == "blocks" && path[3].is_u64();
        let heading = section && path.len() == 3 && path[2] == "title";
        if !block
            && !heading
            && (path.len() != 1
                || !matches!(
                    key,
                    "type"
                        | "label"
                        | "mode"
                        | "style"
                        | "title"
                        | "subtitle"
                        | "dept"
                        | "purpose"
                        | "summary"
                        | "receiver"
                        | "receivers"
                        | "via"
                        | "sender"
                        | "attachments"
                        | "approvers"
                        | "cooperators"
                        | "date"
                        | "disclosure"
                        | "doc_no"
                        | "body"
                        | "sections"
                        | "blocks"
                ))
        {
            return false;
        }
        // Only decode values at renderable paths. The closing body bracket
        // unlocks the footer even if its last item arrived in another delta.
        if matches!(key, "sections" | "blocks") && !block && !heading && self.doc.get(key).is_some()
        {
            return false;
        }
        let Ok(v) = serde_json::from_str::<V>(&self.buf[start..]) else {
            self.stopped = true;
            return false;
        };
        if block
            && ![
                "circle", "square", "num", "dash", "bullet", "note", "agenda", "table", "photo",
                "text", "box",
            ]
            .iter()
            .any(|k| v.get(k).is_some())
        {
            self.stopped = true;
            return false;
        }
        if privacy::json(&v) {
            self.stopped = true;
            return false;
        }
        if section {
            let i = path[1].as_u64().unwrap() as usize;
            if self.doc[key].is_null() {
                self.doc[key] = json!([])
            }
            let Some(secs) = self.doc[key].as_array_mut() else {
                return false;
            };
            if i > secs.len() {
                return false;
            }
            if i == secs.len() {
                secs.push(json!({"title":"","blocks":[]}))
            }
            if !secs[i].is_object() {
                return false;
            }
            if heading {
                secs[i]["title"] = v
            } else if let Some(items) = secs[i]["blocks"].as_array_mut() {
                items.push(v)
            } else {
                return false;
            }
        } else if block {
            if self.doc[key].is_null() {
                self.doc[key] = json!([])
            }
            let Some(items) = self.doc[key].as_array_mut() else {
                return false;
            };
            items.push(v);
        } else {
            if key == "body" {
                self.done = true
            }
            self.doc[key] = v;
        }
        self.blocks += usize::from(block);
        self.ready = matches!(
            self.doc["type"].as_str(),
            Some("report" | "yoji" | "gongmun")
        ) && self.doc.as_object().unwrap().len() > 1;
        self.ready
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
            let tail: String = self.pending[i..]
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(8)
                .collect();
            let markers = ["[[작성]]", "[[JSON]]", "[[선택"];
            if markers.iter().any(|s| tail.starts_with(s)) {
                self.hidden = true;
                end = i;
                break;
            }
            if markers.iter().any(|s| s.starts_with(&tail)) {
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
