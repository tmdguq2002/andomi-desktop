use super::*;
use andomi_docfmt::{template, Rules};
use andomi_hwpdoc::skill::{
    chat,
    flow::{self, Style},
    stream::{self, Update},
};
use axum::response::{
    sse::{Event, KeepAlive},
    Sse,
};
use openai::Prompt;
use std::{convert::Infallible, sync::atomic::Ordering::SeqCst};
use tokio::{
    sync::{mpsc, Notify},
    task::spawn_blocking,
    time::timeout,
};
use tokio_stream::wrappers::UnboundedReceiverStream;

fn style(s: Option<&str>) -> Result<Style> {
    match s {
        Some("general") => Ok(Style::General),
        Some("auc") => Ok(Style::Auc),
        _ => Err("invalid_input"),
    }
}
// The work goes on after its request is gone, so the work holds the slot.
pub async fn blocking<T: Send + 'static>(
    permit: pool::Permit,
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    spawn_blocking(move || {
        let _permit = permit;
        f()
    })
    .await
    .map_err(|_| "invalid_file")?
}
async fn slot(app: &App, s: &Session) -> Result<pool::Permit> {
    timeout(Duration::from_secs(10), app.renders.acquire(s))
        .await
        .map_err(|_| "busy")
}
fn blank() -> Result<Vec<u8>> {
    let rules = Rules::from_json(include_str!(
        "../../../crates/andomi-docfmt/rules/general.v1.json"
    ))
    .expect("general rules");
    andomi_hwpdoc::create(&[], &rules, None)
        .map(|v| v.bytes)
        .map_err(|e| e.code())
}
fn warm(style: Style) -> Result<Vec<u8>> {
    let doc = json!({"type":"report","style":"a"});
    flow::preview_for(style, &V::Null, &doc, false).map(|v| v.0)
}
pub async fn handle(app: &App, r: Request) -> Result<Response> {
    let (r, body) = r.into_parts();
    let s = session::require(app, &r)?;
    let path = r.uri.path();
    let params: HashMap<_, _> =
        form_urlencoded::parse(r.uri.query().unwrap_or_default().as_bytes())
            .into_owned()
            .collect();
    let method = r.method.as_str();
    if method == "GET" {
        let response = match path {
            "/api/session" => Json(json!({
                "provider":s.provider.name(),"csrf":s.csrf,"account":s.account,"ai":*s.ai.lock().unwrap(),
                "consented":s.consent.load(SeqCst),"destination":s.provider.destination(&app.cfg),
                "formats":[
                    {"id":"general","name":"일반 형식","hint":"기관 이름 없는 보고서·계획서·회의록·안내문"},
                    {"id":"auc","name":"안양도시공사 형식","hint":"요지 · 공문서 · 보고서"}
                ]
            })).into_response(),
            "/api/doc/blank" => blocking(slot(app, &s).await?, blank).await?.into_response(),
            "/api/doc/warm" => {
                let format = style(params.get("format").map(String::as_str))?;
                blocking(slot(app, &s).await?, move || warm(format)).await?.into_response()
            }
            _ => {
                let id = path.strip_prefix("/api/ai/drafts/")
                    .and_then(|v| v.strip_suffix("/view")).ok_or("not_found")?;
                let after = params.get("after")
                    .and_then(|v| v.parse().ok()).ok_or("invalid_input")?;
                Json(view(app, &s, id, after).await?).into_response()
            }
        };
        return Ok(response);
    }
    if method != "POST" {
        return Err("not_found");
    }
    if let Some(op @ ("check" | "paragraph" | "polish-targets")) = path.strip_prefix("/api/doc/") {
        return Ok(Json(docwork::run(app, &s, op, &params, body).await?).into_response());
    }
    let bytes = timeout(
        Duration::from_secs(30),
        axum::body::to_bytes(body, 512 * 1024),
    )
    .await
    .map_err(|_| "connection")?
    .map_err(|_| "too_large")?;
    let v: V = if path == "/api/ai/cancel" && bytes.is_empty() {
        V::Null
    } else {
        serde_json::from_slice(&bytes).map_err(|_| "invalid_input")?
    };
    if v.get("provider").is_some() {
        return Err("invalid_input");
    }
    if path == "/api/ai/cancel" {
        s.cancel();
        return Ok(Json(json!({"ok":true})).into_response());
    }
    if path == "/api/ai/consent" {
        let agreed = v["agreed"].as_bool().ok_or("invalid_input")?;
        s.consent.store(agreed, SeqCst);
        if !agreed {
            s.cancel()
        }
        return Ok(Json(json!({"agreed":agreed,"provider":s.provider.name(),"recovery":false,"destination":s.provider.destination(&app.cfg)})).into_response());
    }
    if let Some(key) = s.key.lock().unwrap().as_ref() {
        if keys::contains(&v, key) {
            return Err("invalid_input");
        }
    }
    let task = Task::parse(path, v)?;
    start(app.clone(), s, task)
}
struct Task {
    kind: &'static str,
    id: String,
    style: Style,
    state: V,
    text: V,
    input: Vec<V>,
}
impl Task {
    fn parse(path: &str, mut v: V) -> Result<Self> {
        if !v.is_object() {
            return Err("invalid_input");
        }
        let state = v["state"].take();
        let text = v["text"].take();
        if path == "/api/ai/polish" {
            if v["template_id"] != "polish" {
                return Err("invalid_input");
            }
            let fields = serde_json::from_value(v["fields"].take()).map_err(|_| "invalid_input")?;
            let message = template::render("polish", &fields, v["selection"].as_str())
                .map_err(|e| e.code())?;
            chat::check(&json!(message))?;
            return Ok(Self {
                kind: "polish",
                id: String::new(),
                style: Style::General,
                state,
                text,
                input: vec![json!({"role":"user","content":message})],
            });
        }
        let style = style(v["format"].as_str())?;
        let id = v["id"].as_str().ok_or("invalid_input")?.to_owned();
        uuid::Uuid::parse_str(&id).map_err(|_| "invalid_input")?;
        let (kind, input) = match path {
            "/api/ai/chat" => ("chat", flow::chat(&state, &text)?),
            "/api/ai/draft" => ("draft", flow::draft(&state, &text, None)?),
            _ => return Err("not_found"),
        };
        Ok(Self {
            kind,
            id,
            style,
            state,
            text,
            input,
        })
    }
}
pub struct Job {
    pub stop: Notify,
    id: String,
    style: Style,
    state: V,
    live: Mutex<Option<(u64, V, bool)>>,
    // The last preview. Its lock lets one draft build only one at a time.
    built: Arc<tokio::sync::Mutex<Option<(u64, V)>>>,
}
async fn view(app: &App, s: &Session, id: &str, after: u64) -> Result<V> {
    let Some(job) = s.active.lock().unwrap().clone().filter(|j| j.id == id) else {
        return Ok(V::Null);
    };
    let latest = || job.live.lock().unwrap().as_ref().map(|v| v.0);
    if latest().is_none_or(|rev| rev <= after) {
        return Ok(V::Null);
    }
    // The editor asks again when nothing comes back.
    let wait = Duration::from_secs(10);
    let Ok(mut built) = timeout(wait, job.built.clone().lock_owned()).await else {
        return Ok(V::Null);
    };
    let ready = built
        .as_ref()
        .filter(|v| Some(v.0) == latest())
        .map(|v| v.1.clone());
    let result = if let Some(v) = ready {
        v
    } else {
        let Ok(permit) = slot(app, s).await else {
            return Ok(V::Null);
        };
        let Some((rev, doc, done)) = job.live.lock().unwrap().clone() else {
            return Ok(V::Null);
        };
        let source = job.clone();
        blocking(permit, move || {
            let (b, start) = flow::preview_for(source.style, &source.state, &doc, done)?;
            let v = json!({"rev":rev,"data":STANDARD.encode(b),"start":start});
            *built = Some((rev, v.clone()));
            Ok(v)
        })
        .await?
    };
    Ok(
        if s.active
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|j| Arc::ptr_eq(j, &job))
        {
            result
        } else {
            V::Null
        },
    )
}
pub struct Sender(mpsc::UnboundedSender<std::result::Result<Event, Infallible>>);
impl Sender {
    pub fn emit(&self, name: &str, data: V) {
        let _ = self
            .0
            .send(Ok(Event::default().event(name).data(data.to_string())));
    }
}
fn start(app: App, s: Arc<Session>, task: Task) -> Result<Response> {
    let job = Arc::new(Job {
        stop: Notify::new(),
        id: task.id.clone(),
        state: task.state.clone(),
        style: task.style,
        live: Mutex::new(None),
        built: Default::default(),
    });
    let permit;
    {
        let mut active = s.active.lock().unwrap();
        if s.ended.load(SeqCst) {
            return Err("signed_out");
        }
        if !s.consent.load(SeqCst) {
            return Err("consent_required");
        }
        match *s.ai.lock().unwrap() {
            "key_rejected" => return Err("invalid_key"),
            "not_configured" | "not_granted" => return Err("ai_not_ready"),
            "ready" => (),
            _ => return Err("gpt_plan"),
        }
        if active.is_some() {
            return Err("busy");
        }
        permit = app.ai.try_acquire(&s)?;
        *active = Some(job.clone());
    }
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let events = Sender(tx);
        let result = tokio::select! {
            biased;
            _ = events.0.closed() => Err("cancelled"),
            _ = job.stop.notified() => Err("cancelled"),
            _ = tokio::time::sleep(Duration::from_secs(900)) => Err("ai_timeout"),
            r = execute(&app, &s, &job, task, &events) => r,
        };
        if matches!(result, Err("invalid_key")) {
            s.key.lock().unwrap().take();
            *s.ai.lock().unwrap() = "key_rejected";
        }
        let mut active = s.active.lock().unwrap();
        if active.as_ref().is_some_and(|j| Arc::ptr_eq(j, &job)) {
            *active = None
        }
        drop(permit);
        match result {
            Ok(v) => events.emit("result", v),
            Err(e) => events.emit(
                "error",
                json!({"error":if e.starts_with("auc_json"){"auc_json"}else{e}}),
            ),
        }
    });
    Ok(Sse::new(UnboundedReceiverStream::new(rx))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response())
}
async fn execute(app: &App, s: &Session, job: &Job, task: Task, events: &Sender) -> Result<V> {
    let Task {
        kind,
        id,
        state,
        text,
        style,
        mut input,
    } = task;
    if kind == "polish" {
        let reply = openai::send(
            app,
            s,
            events,
            Prompt {
                input,
                instructions: "",
                chat: false,
            },
            |_| {},
        )
        .await?;
        let replacement = template::clean_response(&reply);
        if replacement.is_empty()
            || replacement.chars().any(char::is_control)
            || replacement.chars().count() > andomi_hwpdoc::MAX_TARGET_CHARS
        {
            return Err("invalid_response");
        }
        return Ok(json!({"replacement":replacement}));
    }
    let today = jiff::Timestamp::now()
        .in_tz("Asia/Seoul")
        .map_err(|_| "invalid_input")?
        .date();
    let day = ["월", "화", "수", "목", "금", "토", "일"]
        [today.weekday().to_monday_zero_offset() as usize];
    let instructions = &flow::instructions_for(style, &format!("{today}({day})"), "편집기");
    if kind == "chat" {
        let mut seq = stream::ChatEvents::default();
        let reply = openai::send(
            app,
            s,
            events,
            Prompt {
                input,
                instructions,
                chat: true,
            },
            |delta| {
                if let Some(v) = seq.push(&id, delta) {
                    events.emit("chat", v)
                }
            },
        )
        .await?;
        return flow::accept_for(style, &state, &text, &reply);
    }
    let mut seq = stream::Events::default();
    let mut publish = |update: Update<'_>| {
        seq.update(&id, update, |event, view| {
            if let Some((doc, done)) = view {
                if !text.is_null() {
                    return;
                }
                *job.live.lock().unwrap() =
                    Some((event["rev"].as_u64().unwrap(), doc.clone(), done));
            }
            events.emit("draft", event);
        })
    };
    publish(Update::Thinking);
    let mut retried = false;
    loop {
        let reply = openai::send(
            app,
            s,
            events,
            Prompt {
                input,
                instructions,
                chat: false,
            },
            |delta| publish(Update::Text(delta)),
        )
        .await?;
        publish(Update::Rendering);
        let (a, b) = (state.clone(), text.clone());
        let result = blocking(app.renders.acquire(s).await, move || {
            flow::finish_for(style, &a, &b, &reply, retried, |bytes| {
                STANDARD.encode(bytes)
            })
        })
        .await;
        match result {
            Err(e) if !retried && flow::retryable(e) => {
                retried = true;
                input = flow::draft(&state, &text, Some(e))?;
                publish(Update::Restart);
            }
            _ => return result,
        }
    }
}
