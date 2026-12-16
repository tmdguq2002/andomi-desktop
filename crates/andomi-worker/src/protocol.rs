use andomi_api::*;
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

const MAX_LINE: usize = 4 * 1024 * 1024;

fn error(code: ErrorCode, message: &str) -> JobError {
    JobError {
        code,
        message: message.into(),
        retryable: false,
        detail: None,
        hint: None,
        input_path: None,
    }
}

pub fn unavailable(_: &RunParams, _: &AtomicBool) -> Result<RunResult, JobError> {
    Err(error(
        ErrorCode::DependencyMissing,
        "이 버전에서는 이 기능을 아직 사용할 수 없어요",
    ))
}

struct Active {
    job: JobId,
    cancel: Arc<AtomicBool>,
}

struct State<W> {
    out: W,
    active: Option<Active>,
}

impl<W: Write> State<W> {
    fn reply(&mut self, id: String, result: Result<Value, JobError>) -> io::Result<()> {
        let msg = match result {
            Ok(result) => WorkerMessage::Result(WorkerResultResponse {
                v: VersionOne,
                id,
                result,
            }),
            Err(error) => WorkerMessage::Error(WorkerErrorResponse {
                v: VersionOne,
                id,
                error,
            }),
        };
        serde_json::to_writer(&mut self.out, &msg)?;
        self.out.write_all(b"\n")?;
        self.out.flush()
    }
}

fn invalid() -> JobError {
    error(ErrorCode::OptionInvalid, "작업 요청 형식을 확인해 주세요")
}

pub fn serve<R: BufRead, W: Write + Send>(
    mut input: R,
    out: W,
    process: fn(&RunParams, &AtomicBool) -> Result<RunResult, JobError>,
) -> io::Result<()> {
    let state = Mutex::new(State { out, active: None });
    let state = &state;
    std::thread::scope(|scope| {
        let mut line = Vec::new();
        loop {
            line.clear();
            if input
                .by_ref()
                .take((MAX_LINE + 1) as u64)
                .read_until(b'\n', &mut line)?
                == 0
            {
                break;
            }
            if line.len() > MAX_LINE {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            let mut guard = state.lock().unwrap();
            let cmd = match serde_json::from_slice::<WorkerCommand>(&line) {
                Ok(cmd) => cmd,
                Err(_) => {
                    if let Ok(Value::Object(mut obj)) = serde_json::from_slice::<Value>(&line) {
                        if let Some(Value::String(id)) = obj.remove("id") {
                            guard.reply(id, Err(invalid()))?;
                        }
                    }
                    continue;
                }
            };
            let Some(id) = cmd.id else {
                match cmd.call {
                    WorkerCall::Cancel(p) => {
                        if let Some(active) = &guard.active {
                            if active.job == p.job_id {
                                active.cancel.store(true, Ordering::Release);
                            }
                        }
                    }
                    WorkerCall::Shutdown => {
                        if let Some(active) = &guard.active {
                            active.cancel.store(true, Ordering::Release);
                        }
                        break;
                    }
                    _ => (),
                }
                continue;
            };
            match cmd.call {
                WorkerCall::Hello(_) => guard.reply(
                    id,
                    Ok(json!(HelloResult {
                        worker_version: env!("CARGO_PKG_VERSION").into(),
                        protocol: WorkerProtocol::V1
                    })),
                )?,
                WorkerCall::Ping => guard.reply(id, Ok(json!({"pong":true})))?,
                WorkerCall::Capabilities => guard.reply(
                    id,
                    Ok(json!(CapabilitiesResult {
                        processors: vec![],
                        models: vec![]
                    })),
                )?,
                WorkerCall::Cancel(_) | WorkerCall::Shutdown => guard.reply(id, Err(invalid()))?,
                WorkerCall::Run(params) => {
                    if guard.active.is_some() {
                        guard.reply(
                            id,
                            Err(error(ErrorCode::InputTooMany, "진행 중인 작업이 있어요")),
                        )?;
                        continue;
                    }
                    let cancel = Arc::new(AtomicBool::new(false));
                    guard.active = Some(Active {
                        job: params.job_id.clone(),
                        cancel: cancel.clone(),
                    });
                    scope.spawn(move || {
                        let result = process(&params, &cancel);
                        let mut guard = state.lock().unwrap();
                        guard.active = None;
                        let result = if cancel.load(Ordering::Acquire) && result.is_err() {
                            Err(error(ErrorCode::Cancelled, "작업을 취소했어요"))
                        } else {
                            result.map(|r| json!(r))
                        };
                        if guard.reply(id, result).is_err() {
                            std::process::exit(1);
                        }
                    });
                }
            }
        }
        Ok(())
    })
}

pub fn selftest() -> io::Result<()> {
    let mut reply = Vec::new();
    serve(
        &b"{\"v\":1,\"id\":\"test\",\"method\":\"ping\"}\n"[..],
        &mut reply,
        unavailable,
    )?;
    if serde_json::from_slice::<Value>(&reply)? != json!({"v":1,"id":"test","result":{"pong":true}})
        || andomi_processors::protocol() != WORKER_PROTOCOL
    {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const JOB: &str = "00000000000000000000000000";
    fn request() -> Value {
        json!({"v":1,"id":"run","method":"run","params":{
            "jobId":JOB,"helperId":"pdf-split","inputs":[],"options":{},
            "output":{"dir":"C:\\sensitive","onConflict":"rename","suffix":null},
            "limits":{"timeoutMs":300000,"maxMemoryMb":1500}
        }})
    }
    fn exchange(
        lines: &[Value],
        process: fn(&RunParams, &AtomicBool) -> Result<RunResult, JobError>,
    ) -> Vec<Value> {
        let mut input = String::new();
        for line in lines {
            input.push_str(&line.to_string());
            input.push('\n');
        }
        let mut out = Vec::new();
        serve(input.as_bytes(), &mut out, process).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(!out.contains("sensitive"));
        out.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn control_contract() {
        let lines = exchange(
            &[
                json!({"v":1,"id":"a","method":"hello","params":{"coreVersion":"0.1.0"}}),
                json!({"v":1,"id":"b","method":"capabilities"}),
                json!({"v":1,"method":"cancel","params":{"jobId":JOB}}),
                json!({"v":1,"method":"shutdown"}),
                json!({"v":1,"method":"ping","id":"ignored"}),
            ],
            unavailable,
        );
        assert_eq!(
            lines,
            [
                json!({"v":1,"id":"a","result":{"protocol":"andomi.worker/1","workerVersion":env!("CARGO_PKG_VERSION")}}),
                json!({"v":1,"id":"b","result":{"processors":[],"models":[]}})
            ]
        );
    }
    #[test]
    fn bad_requests_and_missing_processor() {
        let lines = exchange(
            &[
                json!({"v":2,"id":"bad","method":"hello"}),
                json!({"v":1,"id":"bad2","method":"shutdown"}),
                request(),
            ],
            unavailable,
        );
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0]["error"]["code"], "OPTION_INVALID");
        assert_eq!(lines[1]["error"]["code"], "OPTION_INVALID");
        assert_eq!(lines[2]["id"], "run");
        assert_eq!(lines[2]["error"]["code"], "DEPENDENCY_MISSING");
    }
    fn wait_for_cancel(params: &RunParams, cancel: &AtomicBool) -> Result<RunResult, JobError> {
        let start = Instant::now();
        while !cancel.load(Ordering::Acquire) {
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::sleep(Duration::from_millis(1));
        }
        unavailable(params, cancel)
    }
    #[test]
    fn cancel_does_not_block_ping() {
        let mut other = request();
        other["id"] = json!("other");
        let lines = exchange(
            &[
                request(),
                other,
                json!({"v":1,"method":"ping","id":"p"}),
                json!({"v":1,"method":"cancel","params":{"jobId":JOB}}),
            ],
            wait_for_cancel,
        );
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0]["id"], "other");
        assert_eq!(lines[0]["error"]["code"], "INPUT_TOO_MANY");
        assert_eq!(lines[1], json!({"v":1,"id":"p","result":{"pong":true}}));
        assert_eq!(lines[2]["id"], "run");
        assert_eq!(lines[2]["error"]["code"], "CANCELLED");
    }
}
