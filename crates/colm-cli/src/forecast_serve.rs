//! Built-in HTTP/1.1 + Server-Sent Events (SSE) server for standalone Web & IDE Vite workflows.
//!
//! Exposes `/api/forecast/*` endpoints backed by `colm-cli forecast-fetch`,
//! `colm_forecast` ZIP/GeoJSON/Shapefile parsing, and `forecast_store`, plus optional
//! static web asset hosting from `--web-dir` with strict path-jail, Origin, and bearer-token checks.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use colm_forecast::{extract_zip_boundary_files, find_primary_boundary_file, ForecastReport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::forecast_store;

const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
const MAX_CONCURRENT_CONNS: usize = 64;
static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct ServeConfig {
    pub bind_addr: String,
    pub web_dir: Option<PathBuf>,
    pub runs_dir: PathBuf,
    pub model_root: PathBuf,
    pub token: Option<String>,
    pub cors_origin: Option<String>,
    pub schedule_interval_min: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobEventItem {
    id: usize,
    event_type: String,
    payload: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobSnapshot {
    job_id: String,
    status: String,
    stage: u8,
    progress: u8,
    message: String,
    lines: Vec<String>,
    run_id: Option<String>,
    report: Option<ForecastReport>,
    error: Option<String>,
}

struct JobEntry {
    snapshot: JobSnapshot,
    events: Vec<JobEventItem>,
    child_pid: Option<u32>,
    cancelled: bool,
    terminal: bool,
}

struct JobHub {
    entry: Mutex<JobEntry>,
    cv: Condvar,
}

impl JobHub {
    fn push_event(&self, event_type: &str, payload: Value, mark_terminal: bool) {
        let mut guard = self.entry.lock().unwrap_or_else(|e| e.into_inner());
        self.push_event_locked(&mut guard, event_type, payload, mark_terminal);
    }

    fn push_event_locked(
        &self,
        guard: &mut JobEntry,
        event_type: &str,
        payload: Value,
        mark_terminal: bool,
    ) {
        if guard.terminal {
            return;
        }
        let id = guard.events.len() + 1;
        guard.events.push(JobEventItem {
            id,
            event_type: event_type.to_string(),
            payload,
        });
        if mark_terminal {
            guard.terminal = true;
        }
        self.cv.notify_all();
    }
}

struct AppState {
    runs_dir: PathBuf,
    model_root: PathBuf,
    web_dir: Option<PathBuf>,
    token: Option<String>,
    cors_origin: Option<String>,
    jobs: Mutex<HashMap<String, Arc<JobHub>>>,
    active_conns: Mutex<usize>,
    active_cv: Condvar,
    scheduler_wake: (Mutex<()>, Condvar),
}

impl AppState {
    fn active_job_count(&self) -> usize {
        let guard = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .values()
            .filter(|hub| !hub.entry.lock().unwrap_or_else(|e| e.into_inner()).terminal)
            .count()
    }
}

pub struct ServerHandle {
    pub local_addr: std::net::SocketAddr,
    shutdown: Arc<AtomicBool>,
    state: Arc<AppState>,
    handle: Option<std::thread::JoinHandle<()>>,
    scheduler_handle: Option<std::thread::JoinHandle<()>>,
}

impl ServerHandle {
    fn shutdown_and_join(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.state.scheduler_wake.1.notify_all();
        let _ = TcpStream::connect(self.local_addr);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.scheduler_handle.take() {
            let _ = h.join();
        }
    }

    #[cfg(test)]
    pub fn stop(&mut self) {
        self.shutdown_and_join();
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown_and_join();
    }
}

pub fn run_serve(cfg: ServeConfig) -> Result<()> {
    let mut server = start_server(cfg, true)?;
    if let Some(handle) = server.handle.take() {
        let _ = handle.join();
    }
    server.shutdown.store(true, Ordering::SeqCst);
    server.state.scheduler_wake.1.notify_all();
    if let Some(h) = server.scheduler_handle.take() {
        let _ = h.join();
    }
    Ok(())
}

pub fn start_server(cfg: ServeConfig, announce: bool) -> Result<ServerHandle> {
    fs::create_dir_all(&cfg.runs_dir).with_context(|| {
        format!(
            "Failed to create forecast runs directory {}",
            cfg.runs_dir.display()
        )
    })?;
    if let Some(interval_min) = cfg.schedule_interval_min {
        forecast_store::seed_default_interval_if_missing(&cfg.runs_dir, interval_min)?;
    }
    let web_dir = match cfg.web_dir {
        Some(ref dir) => {
            let canon = fs::canonicalize(dir)
                .with_context(|| format!("--web-dir does not exist: {}", dir.display()))?;
            if !canon.is_dir() {
                bail!("--web-dir is not a directory: {}", canon.display());
            }
            Some(canon)
        }
        None => None,
    };

    let listener = TcpListener::bind(&cfg.bind_addr)
        .with_context(|| format!("Failed to bind HTTP server on {}", cfg.bind_addr))?;
    let local_addr = listener.local_addr()?;

    let state = Arc::new(AppState {
        runs_dir: fs::canonicalize(&cfg.runs_dir).unwrap_or(cfg.runs_dir),
        model_root: cfg.model_root,
        web_dir: web_dir.clone(),
        token: cfg.token.filter(|s| !s.is_empty()),
        cors_origin: cfg.cors_origin.filter(|s| !s.is_empty()),
        jobs: Mutex::new(HashMap::new()),
        active_conns: Mutex::new(0),
        active_cv: Condvar::new(),
        scheduler_wake: (Mutex::new(()), Condvar::new()),
    });

    if announce {
        eprintln!(
            "[colm-cli forecast-serve] Listening on http://{local_addr}/ (runs={}, web={})",
            state.runs_dir.display(),
            web_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "<api-only>".to_string())
        );
        if state.token.is_some() {
            eprintln!(
                "[colm-cli forecast-serve] Bearer authentication enabled for /api/forecast/*"
            );
        }
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_flag = Arc::clone(&shutdown);
    let accept_state = Arc::clone(&state);

    let handle = std::thread::Builder::new()
        .name("colm-forecast-httpd".into())
        .spawn(move || {
            for stream_res in listener.incoming() {
                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream_res else {
                    continue;
                };
                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }
                {
                    let mut count = accept_state
                        .active_conns
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    while *count >= MAX_CONCURRENT_CONNS && !shutdown_flag.load(Ordering::SeqCst) {
                        count = accept_state
                            .active_cv
                            .wait(count)
                            .unwrap_or_else(|e| e.into_inner());
                    }
                    if shutdown_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    *count += 1;
                }
                let conn_state = Arc::clone(&accept_state);
                let _ = std::thread::Builder::new()
                    .name("colm-forecast-conn".into())
                    .spawn(move || {
                        let _ = handle_connection(stream, &conn_state);
                        let mut count = conn_state
                            .active_conns
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        *count = count.saturating_sub(1);
                        conn_state.active_cv.notify_one();
                    });
            }
        })?;

    let sched_shutdown = Arc::clone(&shutdown);
    let sched_state = Arc::clone(&state);
    let scheduler_handle = std::thread::Builder::new()
        .name("colm-forecast-scheduler".into())
        .spawn(move || {
            let (lock, cv) = &sched_state.scheduler_wake;
            loop {
                {
                    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if sched_shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    let _ = cv.wait_timeout(guard, Duration::from_secs(15));
                }
                if sched_shutdown.load(Ordering::SeqCst) {
                    break;
                }
                let sched = forecast_store::load_schedule(&sched_state.runs_dir);
                if !sched.enabled || sched.job.is_none() || sched_state.active_job_count() > 0 {
                    continue;
                }
                let due = sched
                    .next_run_epoch_s
                    .is_some_and(|epoch| forecast_store::now_epoch_s() >= epoch);
                if due {
                    if let Err(err) = trigger_scheduled_run_now(Arc::clone(&sched_state)) {
                        let _ =
                            forecast_store::update_schedule_runtime(&sched_state.runs_dir, |s| {
                                s.last_status = Some("error".to_string());
                                s.last_error = Some(err.to_string());
                                let next =
                                    forecast_store::now_epoch_s() + (s.interval_min as i64) * 60;
                                s.next_run_epoch_s = Some(next);
                                s.next_run_at_iso = Some(forecast_store::epoch_to_iso_utc(next));
                            });
                    }
                }
            }
        })?;

    Ok(ServerHandle {
        local_addr,
        shutdown,
        state,
        handle: Some(handle),
        scheduler_handle: Some(scheduler_handle),
    })
}

struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_http_request(stream: &TcpStream) -> Result<Option<HttpRequest>> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    let n = reader.read_line(&mut request_line)?;
    if n == 0 {
        return Ok(None);
    }
    let request_line = request_line.trim_end_matches(['\r', '\n']);
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let raw_target = parts.next().unwrap_or("/");
    if method.is_empty() {
        return Ok(None);
    }

    let mut headers = HashMap::new();
    let mut header_bytes = request_line.len();
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            break;
        }
        header_bytes += read;
        if header_bytes > 64 * 1024 {
            bail!("HTTP header section too large");
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_len: usize = headers
        .get("content-length")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    if content_len > MAX_BODY_BYTES {
        bail!("Request body exceeds {MAX_BODY_BYTES} byte limit");
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body)?;
    }

    let (raw_path, raw_query) = raw_target
        .split_once('?')
        .map_or((raw_target, ""), |(p, q)| (p, q));
    let mut query = HashMap::new();
    for pair in raw_query.split('&').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = pair.split_once('=') {
            query.insert(percent_decode(k), percent_decode(v));
        } else {
            query.insert(percent_decode(pair), String::new());
        }
    }

    Ok(Some(HttpRequest {
        method,
        path: percent_decode(raw_path),
        query,
        headers,
        body,
    }))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (&x, &y)| acc | (x ^ y))
        == 0
}

fn cors_allow_origin(req: &HttpRequest, state: &AppState) -> Option<String> {
    let origin = req.headers.get("origin")?;
    if let Some(ref cfg) = state.cors_origin {
        if origin == cfg {
            return Some(origin.clone());
        }
    }
    let host_part = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or(origin);
    let hostname = host_part.split(':').next().unwrap_or("");
    let req_host = req
        .headers
        .get("host")
        .and_then(|h| h.split(':').next())
        .unwrap_or("");
    if matches!(hostname, "127.0.0.1" | "localhost" | "[::1]")
        || (!req_host.is_empty() && hostname == req_host)
    {
        return Some(origin.clone());
    }
    None
}

fn is_origin_allowed(req: &HttpRequest, state: &AppState) -> bool {
    if !req.headers.contains_key("origin") {
        return true;
    }
    cors_allow_origin(req, state).is_some()
}

fn is_authorized(req: &HttpRequest, state: &AppState) -> bool {
    let Some(ref secret) = state.token else {
        return true;
    };
    if let Some(auth) = req.headers.get("authorization") {
        if let Some(token) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            return constant_time_eq(token.trim().as_bytes(), secret.as_bytes());
        }
    }
    if let Some(token) = req.query.get("token") {
        return constant_time_eq(token.trim().as_bytes(), secret.as_bytes());
    }
    false
}

fn write_http_response(
    stream: &mut TcpStream,
    status_code: u16,
    status_text: &str,
    content_type: &str,
    cors_origin: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> Result<()> {
    let mut header = format!(
        "HTTP/1.1 {status_code} {status_text}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         X-Content-Type-Options: nosniff\r\n",
        body.len()
    );
    if let Some(origin) = cors_origin {
        header.push_str(&format!(
            "Access-Control-Allow-Origin: {origin}\r\n\
             Vary: Origin\r\n\
             Access-Control-Allow-Methods: GET, POST, PUT, DELETE, OPTIONS\r\n\
             Access-Control-Allow-Headers: Content-Type, Authorization, X-File-Name\r\n"
        ));
    }
    for (k, v) in extra_headers {
        header.push_str(&format!("{k}: {v}\r\n"));
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}

fn write_json(
    stream: &mut TcpStream,
    status_code: u16,
    status_text: &str,
    cors_origin: Option<&str>,
    value: &Value,
) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    write_http_response(
        stream,
        status_code,
        status_text,
        "application/json; charset=utf-8",
        cors_origin,
        &[("Cache-Control", "no-store")],
        &bytes,
    )
}

fn write_error(
    stream: &mut TcpStream,
    status_code: u16,
    status_text: &str,
    cors_origin: Option<&str>,
    message: &str,
) -> Result<()> {
    write_json(
        stream,
        status_code,
        status_text,
        cors_origin,
        &json!({ "error": message }),
    )
}

fn handle_connection(mut stream: TcpStream, state: &Arc<AppState>) -> Result<()> {
    let req = match read_http_request(&stream) {
        Ok(Some(r)) => r,
        Ok(None) => return Ok(()),
        Err(err) => {
            let _ = write_error(&mut stream, 400, "Bad Request", None, &err.to_string());
            return Ok(());
        }
    };

    let cors = cors_allow_origin(&req, state);
    let cors_ref = cors.as_deref();

    if req.method == "OPTIONS" {
        return write_http_response(
            &mut stream,
            204,
            "No Content",
            "text/plain",
            cors_ref,
            &[],
            &[],
        );
    }

    if req.path.starts_with("/api/forecast") {
        if matches!(req.method.as_str(), "POST" | "DELETE" | "PUT")
            && !is_origin_allowed(&req, state)
        {
            return write_error(
                &mut stream,
                403,
                "Forbidden",
                cors_ref,
                "Origin not allowed",
            );
        }
        if !is_authorized(&req, state) {
            return write_error(
                &mut stream,
                401,
                "Unauthorized",
                cors_ref,
                "Missing or invalid bearer token",
            );
        }
        return route_api(req, stream, state, cors_ref);
    }

    if req.method != "GET" && req.method != "HEAD" {
        return write_error(
            &mut stream,
            405,
            "Method Not Allowed",
            cors_ref,
            "Method not allowed",
        );
    }

    serve_static(
        &req.path,
        req.method == "HEAD",
        &mut stream,
        state,
        cors_ref,
    )
}

fn route_api(
    req: HttpRequest,
    mut stream: TcpStream,
    state: &Arc<AppState>,
    cors: Option<&str>,
) -> Result<()> {
    let subpath = req.path.trim_end_matches('/');
    match (req.method.as_str(), subpath) {
        ("GET", "/api/forecast/status") => {
            let sched_state = forecast_store::get_schedule_state(&state.runs_dir);
            return write_json(
                &mut stream,
                200,
                "OK",
                cors,
                &json!({
                            "ok": true,
                            "runtime": "web",
                            "version": env!("CARGO_PKG_VERSION"),
                            "authRequired": state.token.is_some(),
                            "runsDir": state.runs_dir.display().to_string(),
                            "hasWebDir": state.web_dir.is_some(),
                            "activeJobs": state.active_job_count(),
                            "scheduleEnabled": sched_state.schedule.enabled,
                            "nextRunAtIso": sched_state.schedule.next_run_at_iso,
                            "lastScheduledRunId": sched_state.schedule.last_run_id,
                            "unreadAlertCount": sched_state.unread_alert_count,
                "rawdataAvailable": colm_forecast::resolve_rawdata_dir(None).is_some(),
                "rawdataDir": colm_forecast::resolve_rawdata_dir(None).map(|p| p.display().to_string()),
                        }),
            );
        }
        ("GET", "/api/forecast/models") => {
            let items = match colm_model::Registry::open(&state.model_root) {
                Ok(reg) => reg.list().unwrap_or_default(),
                Err(_) => Vec::new(),
            };
            let list: Vec<Value> = items.into_iter().map(|m| json!(m)).collect();
            return write_json(&mut stream, 200, "OK", cors, &Value::Array(list));
        }
        ("POST", "/api/forecast/jobs") => {
            let parsed: StartForecastJobRequest = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(err) => {
                    return write_error(
                        &mut stream,
                        400,
                        "Bad Request",
                        cors,
                        &format!("Invalid forecast job JSON: {err}"),
                    );
                }
            };
            match start_forecast_job(parsed, Arc::clone(state)) {
                Ok(job_id) => {
                    return write_json(
                        &mut stream,
                        202,
                        "Accepted",
                        cors,
                        &json!({ "jobId": job_id }),
                    );
                }
                Err(err) => {
                    return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string());
                }
            }
        }
        ("GET", "/api/forecast/runs") => match forecast_store::list_runs(&state.runs_dir) {
            Ok(runs) => return write_json(&mut stream, 200, "OK", cors, &json!(runs)),
            Err(err) => {
                return write_error(
                    &mut stream,
                    500,
                    "Internal Server Error",
                    cors,
                    &err.to_string(),
                );
            }
        },
        ("POST", "/api/forecast/runs") => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct SaveReq {
                id: Option<String>,
                saved_at_iso: Option<String>,
                #[serde(default)]
                params: Value,
                report: ForecastReport,
            }
            let body: SaveReq = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(err) => {
                    return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string());
                }
            };
            match forecast_store::save_run(
                &state.runs_dir,
                body.id.as_deref(),
                body.saved_at_iso,
                body.params,
                body.report,
            ) {
                Ok(rec) => {
                    let _ = forecast_store::evaluate_and_record_alert(
                        &state.runs_dir,
                        &rec.summary,
                        &rec.report,
                    );
                    return write_json(&mut stream, 201, "Created", cors, &json!(rec));
                }
                Err(err) => {
                    return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string())
                }
            }
        }
        ("GET", "/api/forecast/schedule") => {
            let payload = forecast_store::get_schedule_state(&state.runs_dir);
            return write_json(&mut stream, 200, "OK", cors, &json!(payload));
        }
        ("PUT", "/api/forecast/schedule") => {
            let incoming: forecast_store::ForecastScheduleConfig =
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(err) => {
                        return write_error(
                            &mut stream,
                            400,
                            "Bad Request",
                            cors,
                            &format!("Invalid schedule JSON: {err}"),
                        );
                    }
                };
            match forecast_store::save_schedule_user_update(&state.runs_dir, incoming) {
                Ok(_) => {
                    state.scheduler_wake.1.notify_all();
                    let payload = forecast_store::get_schedule_state(&state.runs_dir);
                    return write_json(&mut stream, 200, "OK", cors, &json!(payload));
                }
                Err(err) => {
                    return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string());
                }
            }
        }
        ("POST", "/api/forecast/schedule/trigger") => {
            match trigger_scheduled_run_now(Arc::clone(state)) {
                Ok(job_id) => {
                    return write_json(
                        &mut stream,
                        202,
                        "Accepted",
                        cors,
                        &json!({ "jobId": job_id }),
                    );
                }
                Err(err) => {
                    let status = if err.to_string().contains("already running") {
                        (409, "Conflict")
                    } else {
                        (400, "Bad Request")
                    };
                    return write_error(&mut stream, status.0, status.1, cors, &err.to_string());
                }
            }
        }
        ("POST", "/api/forecast/alerts/ack") => {
            #[derive(Deserialize, Default)]
            struct AckReq {
                #[serde(default)]
                ids: Option<Vec<String>>,
            }
            let body: AckReq = if req.body.is_empty() {
                AckReq::default()
            } else {
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(err) => {
                        return write_error(
                            &mut stream,
                            400,
                            "Bad Request",
                            cors,
                            &err.to_string(),
                        );
                    }
                }
            };
            match forecast_store::acknowledge_alerts(&state.runs_dir, body.ids.as_deref()) {
                Ok(_) => {
                    let payload = forecast_store::get_schedule_state(&state.runs_dir);
                    return write_json(&mut stream, 200, "OK", cors, &json!(payload));
                }
                Err(err) => {
                    return write_error(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        cors,
                        &err.to_string(),
                    );
                }
            }
        }
        ("GET", "/api/forecast/exposures") => {
            let items = forecast_store::list_exposures(&state.runs_dir);
            return write_json(&mut stream, 200, "OK", cors, &json!(items));
        }
        ("PUT", "/api/forecast/exposures") => {
            let incoming: Vec<forecast_store::ForecastExposurePin> =
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(err) => {
                        return write_error(
                            &mut stream,
                            400,
                            "Bad Request",
                            cors,
                            &format!("Invalid exposures JSON: {err}"),
                        );
                    }
                };
            match forecast_store::save_exposures(&state.runs_dir, incoming) {
                Ok(saved) => return write_json(&mut stream, 200, "OK", cors, &json!(saved)),
                Err(err) => {
                    return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string());
                }
            }
        }
        ("GET", "/api/forecast/observations") => {
            let items = forecast_store::list_observations(&state.runs_dir);
            return write_json(&mut stream, 200, "OK", cors, &json!(items));
        }
        ("PUT", "/api/forecast/observations") => {
            let incoming: forecast_store::ForecastObservationRecord =
                match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(err) => {
                        return write_error(
                            &mut stream,
                            400,
                            "Bad Request",
                            cors,
                            &format!("Invalid observation JSON: {err}"),
                        );
                    }
                };
            match forecast_store::save_observation(&state.runs_dir, incoming) {
                Ok(saved) => return write_json(&mut stream, 200, "OK", cors, &json!(saved)),
                Err(err) => {
                    return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string());
                }
            }
        }
        ("POST", "/api/forecast/watershed") => match handle_watershed_upload(&req) {
            Ok(val) => return write_json(&mut stream, 200, "OK", cors, &val),
            Err(err) => {
                return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string())
            }
        },
        _ => {}
    }

    if let Some(rest) = subpath.strip_prefix("/api/forecast/jobs/") {
        if let Some(job_id) = rest.strip_suffix("/events") {
            if req.method == "GET" {
                return stream_job_sse(job_id, &req, stream, state, cors);
            }
        } else if let Some(job_id) = rest.strip_suffix("/cancel") {
            if req.method == "POST" {
                match cancel_forecast_job(job_id, state) {
                    Ok(cancelled) => {
                        return write_json(
                            &mut stream,
                            200,
                            "OK",
                            cors,
                            &json!({ "cancelled": cancelled }),
                        );
                    }
                    Err(err) => {
                        return write_error(&mut stream, 404, "Not Found", cors, &err.to_string())
                    }
                }
            }
        } else if !rest.contains('/') && req.method == "GET" {
            let hub = state
                .jobs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(rest)
                .cloned();
            return match hub {
                Some(h) => {
                    let snap = h
                        .entry
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .snapshot
                        .clone();
                    write_json(&mut stream, 200, "OK", cors, &json!(snap))
                }
                None => write_error(
                    &mut stream,
                    404,
                    "Not Found",
                    cors,
                    "Unknown forecast job id",
                ),
            };
        }
    }

    if let Some(rest) = subpath.strip_prefix("/api/forecast/observations/") {
        if !rest.contains('/') && req.method == "DELETE" {
            match forecast_store::delete_observation(&state.runs_dir, rest) {
                Ok(deleted) => {
                    return write_json(
                        &mut stream,
                        200,
                        "OK",
                        cors,
                        &json!({ "deleted": deleted }),
                    );
                }
                Err(err) => {
                    return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string());
                }
            }
        }
    }

    if let Some(rest) = subpath.strip_prefix("/api/forecast/runs/") {
        if let Some((run_id, kind)) = rest.split_once("/download/") {
            if req.method == "GET" {
                return handle_run_download(run_id, kind, &mut stream, state, cors);
            }
        } else if !rest.contains('/') {
            match req.method.as_str() {
                "GET" => match forecast_store::get_run(&state.runs_dir, rest) {
                    Ok(rec) => return write_json(&mut stream, 200, "OK", cors, &json!(rec)),
                    Err(err) => {
                        return write_error(&mut stream, 404, "Not Found", cors, &err.to_string())
                    }
                },
                "DELETE" => match forecast_store::delete_run(&state.runs_dir, rest) {
                    Ok(deleted) => {
                        return write_json(
                            &mut stream,
                            200,
                            "OK",
                            cors,
                            &json!({ "deleted": deleted }),
                        );
                    }
                    Err(err) => {
                        return write_error(&mut stream, 400, "Bad Request", cors, &err.to_string())
                    }
                },
                _ => {}
            }
        }
    }

    write_error(&mut stream, 404, "Not Found", cors, "API route not found")
}

fn default_hydro_coupled() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StartForecastJobRequest {
    site_name: String,
    lat: f64,
    lon: f64,
    source_id: String,
    source_label: String,
    past_days: u32,
    forecast_days: u32,
    #[serde(default)]
    run_colm: bool,
    #[serde(default = "default_hydro_coupled")]
    hydro_coupled: bool,
    #[serde(default = "default_spatial_mode")]
    spatial_mode: String,
    bbox: Option<[f64; 4]>,
    grid_step_deg: Option<f64>,
    polygon: Option<Vec<[f64; 2]>>,
    landtype: Option<i32>,
    #[serde(default)]
    rawdata_path: Option<String>,
    init_mode: Option<String>,
    #[serde(default)]
    restart_path: Option<String>,
    physics_json: Option<String>,
    #[serde(default)]
    model_id: Option<String>,
    #[serde(default)]
    model_revision: Option<u64>,
    #[serde(default)]
    overlay_json: Option<String>,
    #[serde(default)]
    runtime_path: Option<String>,
    #[serde(default)]
    precip_multiplier: Option<f64>,
    #[serde(default)]
    sat_offset_pct: Option<f64>,
    #[serde(default)]
    storm_shift_hours: Option<i32>,
}

impl From<&forecast_store::ForecastScheduleJobSpec> for StartForecastJobRequest {
    fn from(spec: &forecast_store::ForecastScheduleJobSpec) -> Self {
        Self {
            site_name: spec.site_name.clone(),
            lat: spec.lat,
            lon: spec.lon,
            source_id: spec.source_id.clone(),
            source_label: spec.source_label.clone(),
            past_days: spec.past_days,
            forecast_days: spec.forecast_days,
            run_colm: spec.run_colm,
            hydro_coupled: spec.hydro_coupled,
            spatial_mode: spec.spatial_mode.clone(),
            bbox: spec.bbox,
            grid_step_deg: spec.grid_step_deg,
            polygon: spec.polygon.clone(),
            landtype: spec.landtype,
            rawdata_path: spec.rawdata_path.clone(),
            init_mode: spec.init_mode.clone(),
            restart_path: None,
            physics_json: spec.physics_json.clone(),
            model_id: spec.model_id.clone(),
            model_revision: spec.model_revision,
            overlay_json: spec.overlay_json.clone(),
            runtime_path: spec.runtime_path.clone(),
            precip_multiplier: None,
            sat_offset_pct: None,
            storm_shift_hours: None,
        }
    }
}

fn default_spatial_mode() -> String {
    "point".to_string()
}

fn slugify_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "Site".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn trigger_scheduled_run_now(state: Arc<AppState>) -> Result<String> {
    let sched = forecast_store::load_schedule(&state.runs_dir);
    let Some(job_spec) = sched.job.as_ref() else {
        bail!("Scheduled forecast job configuration is not set yet");
    };
    if state.active_job_count() > 0 {
        bail!("A forecast job is already running");
    }
    let job_id = start_forecast_job_with_kind(
        StartForecastJobRequest::from(job_spec),
        Arc::clone(&state),
        true,
    )?;
    let _ = forecast_store::update_schedule_runtime(&state.runs_dir, |s| {
        s.last_status = Some("running".to_string());
        s.last_job_id = Some(job_id.clone());
        s.last_error = None;
        if s.enabled {
            let next = forecast_store::now_epoch_s() + (s.interval_min as i64) * 60;
            s.next_run_epoch_s = Some(next);
            s.next_run_at_iso = Some(forecast_store::epoch_to_iso_utc(next));
        }
    });
    Ok(job_id)
}

fn start_forecast_job(req: StartForecastJobRequest, state: Arc<AppState>) -> Result<String> {
    start_forecast_job_with_kind(req, state, false)
}

fn start_forecast_job_with_kind(
    req: StartForecastJobRequest,
    state: Arc<AppState>,
    is_scheduled: bool,
) -> Result<String> {
    if !req.lat.is_finite() || !(-90.0..=90.0).contains(&req.lat) {
        bail!("Invalid latitude");
    }
    if !req.lon.is_finite() || !(-180.0..=180.0).contains(&req.lon) {
        bail!("Invalid longitude");
    }
    let _ = colm_forecast::SpatialDomainKind::parse(&req.spatial_mode)?;
    if req.past_days > 15 || req.forecast_days == 0 || req.forecast_days > 16 {
        bail!("Invalid horizon: pastDays must be 0..=15 and forecastDays 1..=16");
    }

    let job_seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let prefix = if is_scheduled { "job_sched" } else { "job" };
    let job_id = format!("{prefix}_{nanos}_{job_seq}");

    let run_work_dir = state.runs_dir.join("jobs").join(&job_id);
    fs::create_dir_all(&run_work_dir)?;

    let slug = slugify_filename(&req.site_name);
    let domain_kind = colm_forecast::SpatialDomainKind::parse(&req.spatial_mode)?;
    let nc_name = if domain_kind == colm_forecast::SpatialDomainKind::Point {
        colm_forecast::build_forcing_filename(
            &slug,
            req.lat,
            req.lon,
            &req.source_id,
            req.past_days,
            req.forecast_days,
            None,
        )
    } else {
        let bbox = match (req.bbox, req.polygon.as_ref()) {
            (Some([s, w, n, e]), _) => colm_forecast::BoundingBox::validated(s, w, n, e)?,
            (None, Some(poly)) => colm_forecast::BoundingBox::from_polygon(poly)?,
            (None, None) => {
                bail!("Regional/watershed forecast mode requires bbox or watershed polygon")
            }
        };
        let step_deg = req.grid_step_deg.unwrap_or(0.25);
        colm_forecast::build_regional_forcing_filename(
            &slug,
            domain_kind,
            &bbox,
            step_deg,
            &req.source_id,
            req.past_days,
            req.forecast_days,
            None,
        )
    };
    let nc_path = run_work_dir.join(nc_name);

    let snapshot = JobSnapshot {
        job_id: job_id.clone(),
        status: "running".to_string(),
        stage: 0,
        progress: 2,
        message: "Queued forecast simulation...".to_string(),
        lines: Vec::new(),
        run_id: None,
        report: None,
        error: None,
    };
    let hub = Arc::new(JobHub {
        entry: Mutex::new(JobEntry {
            snapshot,
            events: Vec::new(),
            child_pid: None,
            cancelled: false,
            terminal: false,
        }),
        cv: Condvar::new(),
    });
    hub.push_event(
        "stage",
        json!({ "stage": 0, "progress": 2, "message": "Queued forecast simulation..." }),
        false,
    );

    state
        .jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(job_id.clone(), Arc::clone(&hub));

    let exe = std::env::current_exe().context("Cannot locate current colm-cli executable")?;
    let mut cmd = Command::new(exe);
    colm_kernel::run::no_console(&mut cmd);
    cmd.arg("forecast-fetch")
        .arg(&nc_path)
        .arg("--site")
        .arg(req.site_name.trim())
        .arg("--lat")
        .arg(format!("{:.4}", req.lat))
        .arg("--lon")
        .arg(format!("{:.4}", req.lon))
        .arg("--past-days")
        .arg(req.past_days.to_string())
        .arg("--forecast-days")
        .arg(req.forecast_days.to_string())
        .arg("--source-id")
        .arg(&req.source_id)
        .arg("--source-label")
        .arg(&req.source_label)
        .arg("--spatial-mode")
        .arg(&req.spatial_mode)
        .arg("--progress-stderr")
        .arg("1")
        .arg("--json")
        .arg("1");

    if req.run_colm {
        cmd.arg("--run-model")
            .arg("1")
            .arg("--case-dir")
            .arg(run_work_dir.join("colm_case"));
        if let Some(lt) = req.landtype {
            cmd.arg("--landtype").arg(lt.to_string());
        }
        if let Some(raw) = req
            .rawdata_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cmd.arg("--rawdata").arg(raw);
        }
        if let Some(ref init_mode) = req.init_mode {
            if !init_mode.trim().is_empty() {
                cmd.arg("--init-mode").arg(init_mode.trim());
            }
        }
        let init_trimmed = req.init_mode.as_deref().map(str::trim).unwrap_or("");
        let explicit_rst = req
            .restart_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(rst) = explicit_rst {
            cmd.arg("--restart-path").arg(rst);
        } else if init_trimmed == "warm_restart" {
            cmd.arg("--restart-path").arg(&state.runs_dir);
        }
        if let Some(ref phys) = req.physics_json {
            if !phys.trim().is_empty() {
                cmd.arg("--physics-json").arg(phys.trim());
            }
        }
        if state.model_root.is_dir() {
            cmd.arg("--model-root").arg(&state.model_root);
        }
        if let Some(mid) = req
            .model_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cmd.arg("--model-id").arg(mid);
        }
        if let Some(mrev) = req.model_revision.filter(|&r| r > 0) {
            cmd.arg("--model-revision").arg(mrev.to_string());
        }
        if let Some(ov) = req
            .overlay_json
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cmd.arg("--overlay-json").arg(ov);
        }
        if let Some(rt) = req
            .runtime_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cmd.arg("--runtime").arg(rt);
        }
    }
    cmd.arg("--hydro-coupled")
        .arg(if req.hydro_coupled { "1" } else { "0" });
    if let Some(mult) = req.precip_multiplier.filter(|v| v.is_finite()) {
        cmd.arg("--precip-multiplier").arg(format!("{mult:.3}"));
    }
    if let Some(sat) = req.sat_offset_pct.filter(|v| v.is_finite()) {
        cmd.arg("--sat-offset-pct").arg(format!("{sat:.2}"));
    }
    if let Some(shift) = req.storm_shift_hours {
        cmd.arg("--storm-shift-hours").arg(shift.to_string());
    }
    if let Some([s, w, n, e]) = req.bbox {
        cmd.arg("--bbox")
            .arg(format!("{s:.4},{w:.4},{n:.4},{e:.4}"));
    }
    if let Some(step) = req.grid_step_deg {
        cmd.arg("--grid-step").arg(format!("{step:.4}"));
    }
    if let Some(ref poly) = req.polygon {
        if !poly.is_empty() {
            cmd.arg("--polygon-json").arg(serde_json::to_string(poly)?);
        }
    }

    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = {
        let mut guard = hub.entry.lock().unwrap_or_else(|e| e.into_inner());
        if guard.cancelled {
            return Ok(job_id);
        }
        let child = colm_kernel::run::top_level_sidecar(&mut cmd)
            .spawn()
            .context("Failed spawning colm-cli forecast-fetch")?;
        guard.child_pid = Some(child.id());
        child
    };

    let worker_job_id = job_id.clone();
    let worker_work_dir = run_work_dir.clone();
    let params_json = serde_json::to_value(&req).unwrap_or(Value::Null);
    std::thread::Builder::new()
        .name("colm-forecast-job".into())
        .spawn(move || {
            execute_child_job(
                worker_job_id,
                &mut child,
                &hub,
                &state.runs_dir,
                &worker_work_dir,
                params_json,
            );
        })?;

    Ok(job_id)
}

fn execute_child_job(
    job_id: String,
    child: &mut Child,
    hub: &Arc<JobHub>,
    runs_dir: &Path,
    run_work_dir: &Path,
    params_json: Value,
) {
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let stdout_thread = std::thread::spawn(move || -> Vec<u8> {
        let mut buf = Vec::new();
        if let Some(mut out) = stdout {
            let _ = out.read_to_end(&mut buf);
        }
        buf
    });

    if let Some(err_stream) = stderr {
        let reader = BufReader::new(err_stream);
        for line_res in reader.lines() {
            let Ok(line) = line_res else {
                break;
            };
            if let Some(rest) = line.strip_prefix("@@FORECAST_STAGE:") {
                let mut parts = rest.splitn(3, ':');
                let stage = parts.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(1);
                let progress = parts
                    .next()
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(50);
                let msg = parts.next().unwrap_or("").trim().to_string();
                {
                    let mut guard = hub.entry.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.terminal {
                        continue;
                    }
                    guard.snapshot.stage = stage;
                    guard.snapshot.progress = progress;
                    if !msg.is_empty() {
                        guard.snapshot.message = msg.clone();
                    }
                }
                hub.push_event(
                    "stage",
                    json!({ "stage": stage, "progress": progress, "message": msg }),
                    false,
                );
            } else {
                let clean = line
                    .strip_prefix("@@FORECAST_LOG:")
                    .unwrap_or(&line)
                    .trim()
                    .to_string();
                if !clean.is_empty() {
                    {
                        let mut guard = hub.entry.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.terminal {
                            continue;
                        }
                        if guard.snapshot.lines.len() >= 120 {
                            guard.snapshot.lines.remove(0);
                        }
                        guard.snapshot.lines.push(clean.clone());
                    }
                    hub.push_event("log", json!({ "line": clean }), false);
                }
            }
        }
    }

    let status = child.wait();
    let stdout_bytes = stdout_thread.join().unwrap_or_default();

    finish_child_job(
        job_id,
        status,
        &stdout_bytes,
        hub,
        runs_dir,
        run_work_dir,
        params_json,
    );
}

fn finish_child_job(
    job_id: String,
    status: std::io::Result<std::process::ExitStatus>,
    stdout_bytes: &[u8],
    hub: &JobHub,
    runs_dir: &Path,
    run_work_dir: &Path,
    params_json: Value,
) {
    let mut guard = hub.entry.lock().unwrap_or_else(|e| e.into_inner());
    if guard.terminal {
        return;
    }

    match status {
        Ok(exit) if exit.success() => {
            let raw_str = String::from_utf8_lossy(stdout_bytes);
            match serde_json::from_str::<ForecastReport>(raw_str.trim()) {
                Ok(report) => {
                    let saved = forecast_store::save_run(
                        runs_dir,
                        Some(&job_id),
                        None,
                        params_json,
                        report.clone(),
                    )
                    .and_then(|rec| {
                        if job_id.starts_with("job_sched_") {
                            let sched = forecast_store::load_schedule(runs_dir);
                            forecast_store::prune_scheduled_runs(runs_dir, sched.retention_runs)?;
                        }
                        Ok(rec)
                    });
                    let rec = match saved {
                        Ok(rec) => rec,
                        Err(err) => {
                            let msg = format!("Failed to save forecast result: {err:#}");
                            if job_id.starts_with("job_sched_") {
                                let _ = forecast_store::update_schedule_runtime(runs_dir, |s| {
                                    s.last_status = Some("error".to_string());
                                    s.last_error = Some(msg.clone());
                                });
                            }
                            guard.snapshot.status = "error".to_string();
                            guard.snapshot.error = Some(msg.clone());
                            hub.push_event_locked(
                                &mut guard,
                                "error",
                                json!({ "error": msg }),
                                true,
                            );
                            return;
                        }
                    };
                    let case_scratch = run_work_dir.join("colm_case");
                    if case_scratch.is_dir() {
                        let _ = std::fs::remove_dir_all(&case_scratch);
                    }
                    let _ =
                        forecast_store::evaluate_and_record_alert(runs_dir, &rec.summary, &report);
                    if job_id.starts_with("job_sched_") {
                        let _ = forecast_store::update_schedule_runtime(runs_dir, |s| {
                            s.last_status = Some("ok".to_string());
                            s.last_error = None;
                            s.last_run_at_iso = Some(rec.summary.saved_at_iso.clone());
                            s.last_run_epoch_s = Some(forecast_store::now_epoch_s());
                            s.last_run_id = Some(rec.summary.id.clone());
                        });
                    }
                    let run_id = Some(rec.summary.id);
                    {
                        guard.snapshot.status = "done".to_string();
                        guard.snapshot.stage = 4;
                        guard.snapshot.progress = 100;
                        guard.snapshot.message = "Forecast analysis completed".to_string();
                        guard.snapshot.run_id = run_id.clone();
                        guard.snapshot.report = Some(report.clone());
                    }
                    hub.push_event_locked(
                        &mut guard,
                        "done",
                        json!({
                            "jobId": job_id,
                            "runId": run_id,
                            "report": report,
                        }),
                        true,
                    );
                }
                Err(err) => {
                    let msg = format!("Failed to parse forecast JSON output: {err}");
                    if job_id.starts_with("job_sched_") {
                        let _ = forecast_store::update_schedule_runtime(runs_dir, |s| {
                            s.last_status = Some("error".to_string());
                            s.last_error = Some(msg.clone());
                        });
                    }
                    {
                        guard.snapshot.status = "error".to_string();
                        guard.snapshot.error = Some(msg.clone());
                    }
                    hub.push_event_locked(&mut guard, "error", json!({ "error": msg }), true);
                }
            }
        }
        Ok(exit) => {
            let err_tail = {
                guard
                    .snapshot
                    .lines
                    .iter()
                    .rev()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join(" | ")
            };
            let msg = if err_tail.is_empty() {
                format!("colm-cli forecast-fetch exited with status {exit}")
            } else {
                err_tail
            };
            if job_id.starts_with("job_sched_") {
                let _ = forecast_store::update_schedule_runtime(runs_dir, |s| {
                    s.last_status = Some("error".to_string());
                    s.last_error = Some(msg.clone());
                });
            }
            {
                guard.snapshot.status = "error".to_string();
                guard.snapshot.error = Some(msg.clone());
            }
            hub.push_event_locked(&mut guard, "error", json!({ "error": msg }), true);
        }
        Err(err) => {
            let msg = format!("Failed waiting on forecast process: {err}");
            if job_id.starts_with("job_sched_") {
                let _ = forecast_store::update_schedule_runtime(runs_dir, |s| {
                    s.last_status = Some("error".to_string());
                    s.last_error = Some(msg.clone());
                });
            }
            {
                guard.snapshot.status = "error".to_string();
                guard.snapshot.error = Some(msg.clone());
            }
            hub.push_event_locked(&mut guard, "error", json!({ "error": msg }), true);
        }
    }
}

fn cancel_forecast_job(job_id: &str, state: &AppState) -> Result<bool> {
    let hub = state
        .jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(job_id)
        .cloned()
        .with_context(|| format!("Forecast job '{job_id}' not found"))?;
    cancel_job(&hub, job_id, terminate_pid)
}

fn cancel_job(
    hub: &JobHub,
    job_id: &str,
    terminate: impl FnOnce(u32) -> Result<()>,
) -> Result<bool> {
    // Completion and cancellation share this lock through persistence and the terminal event.
    let mut guard = hub.entry.lock().unwrap_or_else(|e| e.into_inner());
    if guard.terminal {
        return Ok(false);
    }
    if let Some(pid) = guard.child_pid {
        terminate(pid)?;
    }
    guard.cancelled = true;
    guard.snapshot.status = "cancelled".to_string();
    guard.snapshot.message = "Cancelled by user".to_string();
    hub.push_event_locked(&mut guard, "cancelled", json!({ "jobId": job_id }), true);
    Ok(true)
}

#[cfg(unix)]
fn forecast_process_group_alive(pid: u32) -> Result<bool> {
    let output = Command::new("ps")
        .args(["-A", "-o", "pgid=,stat="])
        .output()?;
    if !output.status.success() {
        bail!("Cannot inspect forecast process group {pid}");
    }
    let group = pid.to_string();
    Ok(String::from_utf8_lossy(&output.stdout).lines().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next() == Some(group.as_str())
            && fields.next().is_some_and(|state| !state.starts_with('Z'))
    }))
}

fn terminate_pid(pid: u32) -> Result<()> {
    #[cfg(unix)]
    {
        let group = format!("-{pid}");
        for signal in ["-TERM", "-KILL"] {
            let status = Command::new("kill")
                .args([signal, "--", &group])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            if !status.success() && forecast_process_group_alive(pid)? {
                bail!("Cannot send {signal} to forecast process group {pid}");
            }
            for _ in 0..20 {
                if !forecast_process_group_alive(pid)? {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        bail!("Forecast process group {pid} did not stop");
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        colm_kernel::run::no_console(&mut cmd);
        let status = cmd.args(["/PID", &pid.to_string(), "/T", "/F"]).status()?;
        if !status.success() {
            bail!("Cannot stop forecast process tree {pid}: {status}");
        }
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    bail!("Forecast process cancellation is unsupported on this platform: {pid}")
}

fn stream_job_sse(
    job_id: &str,
    req: &HttpRequest,
    mut stream: TcpStream,
    state: &AppState,
    cors: Option<&str>,
) -> Result<()> {
    let hub = {
        state
            .jobs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(job_id)
            .cloned()
    };
    let Some(hub) = hub else {
        return write_error(
            &mut stream,
            404,
            "Not Found",
            cors,
            "Unknown forecast job id",
        );
    };

    let last_id = req
        .headers
        .get("last-event-id")
        .or_else(|| req.query.get("lastEventId"))
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);

    let mut head = String::from(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache\r\n\
         Connection: close\r\n\
         X-Accel-Buffering: no\r\n",
    );
    if let Some(origin) = cors {
        head.push_str(&format!("Access-Control-Allow-Origin: {origin}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()?;

    let mut sent_idx = last_id;
    loop {
        let (pending, is_done) = {
            let mut guard = hub.entry.lock().unwrap_or_else(|e| e.into_inner());
            if sent_idx >= guard.events.len() && !guard.terminal {
                let (next_guard, wait_res) = hub
                    .cv
                    .wait_timeout(guard, Duration::from_secs(15))
                    .unwrap_or_else(|e| e.into_inner());
                guard = next_guard;
                if wait_res.timed_out() && sent_idx >= guard.events.len() && !guard.terminal {
                    drop(guard);
                    if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                        break;
                    }
                    continue;
                }
            }
            let slice = if sent_idx < guard.events.len() {
                guard.events[sent_idx..].to_vec()
            } else {
                Vec::new()
            };
            sent_idx = guard.events.len();
            (slice, guard.terminal)
        };

        for ev in pending {
            let payload_str = serde_json::to_string(&ev.payload)?;
            let frame = format!(
                "id: {}\nevent: {}\ndata: {}\n\n",
                ev.id, ev.event_type, payload_str
            );
            if stream.write_all(frame.as_bytes()).is_err() {
                return Ok(());
            }
        }
        if stream.flush().is_err() {
            return Ok(());
        }
        if is_done {
            break;
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WatershedUploadJson {
    file_name: String,
    content_base64: String,
    max_vertices: Option<usize>,
}

fn handle_watershed_upload(req: &HttpRequest) -> Result<Value> {
    let content_type = req
        .headers
        .get("content-type")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let (file_name, raw_bytes, max_vertices) = if content_type.contains("application/json") {
        let parsed: WatershedUploadJson =
            serde_json::from_slice(&req.body).context("Invalid watershed upload JSON")?;
        let decoded = decode_base64(&parsed.content_base64)?;
        (
            parsed.file_name,
            decoded,
            parsed.max_vertices.unwrap_or(160).clamp(3, 512),
        )
    } else {
        let name = req
            .headers
            .get("x-file-name")
            .cloned()
            .or_else(|| req.query.get("fileName").cloned())
            .unwrap_or_else(|| "boundary.geojson".to_string());
        let max_v = req
            .query
            .get("maxVertices")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(160)
            .clamp(3, 512);
        (name, req.body.clone(), max_v)
    };

    if raw_bytes.is_empty() {
        bail!("Uploaded watershed file is empty");
    }

    let safe_name = Path::new(&file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("boundary.geojson")
        .to_string();

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = JOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "colm_watershed_upload_{}_{nanos}_{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&tmp_dir)?;

    let result = (|| -> Result<Value> {
        let is_zip = safe_name.to_ascii_lowercase().ends_with(".zip");
        let target_path = if is_zip {
            let extracted = extract_zip_boundary_files(&raw_bytes, &tmp_dir)?;
            find_primary_boundary_file(&extracted)
                .context("No primary boundary file in ZIP")?
                .to_path_buf()
        } else {
            let p = tmp_dir.join(&safe_name);
            fs::write(&p, &raw_bytes)?;
            p
        };
        let (polygon, bbox, source_format) =
            crate::parse_forecast_boundary_file(&target_path, max_vertices)?;
        Ok(json!({
            "polygon": polygon,
            "bbox": [bbox.south, bbox.west, bbox.north, bbox.east],
            "vertex_count": polygon.len(),
            "source_format": source_format,
            "file_name": safe_name,
        }))
    })();

    let _ = fs::remove_dir_all(&tmp_dir);
    result
}

fn decode_base64(input: &str) -> Result<Vec<u8>> {
    let cleaned: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if (cleaned.len() & 3) != 0 {
        bail!("Invalid base64 payload length");
    }
    let val = |b: u8| -> Result<u8> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => bail!("Invalid base64 character"),
        }
    };
    let mut out = Vec::with_capacity(cleaned.len() / 4 * 3);
    for chunk in cleaned.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let c = if chunk[2] == b'=' { 0 } else { val(chunk[2])? };
        let d = if chunk[3] == b'=' { 0 } else { val(chunk[3])? };
        let triple = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
        out.push(((triple >> 16) & 0xff) as u8);
        if chunk[2] != b'=' {
            out.push(((triple >> 8) & 0xff) as u8);
        }
        if chunk[3] != b'=' {
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

fn handle_run_download(
    run_id: &str,
    kind: &str,
    stream: &mut TcpStream,
    state: &AppState,
    cors: Option<&str>,
) -> Result<()> {
    let rec = match forecast_store::get_run(&state.runs_dir, run_id) {
        Ok(r) => r,
        Err(err) => return write_error(stream, 404, "Not Found", cors, &err.to_string()),
    };
    match kind {
        "report" => {
            let bytes = serde_json::to_vec_pretty(&rec.report)?;
            let disp = format!("attachment; filename=\"forecast-{}.json\"", rec.summary.id);
            write_http_response(
                stream,
                200,
                "OK",
                "application/json; charset=utf-8",
                cors,
                &[("Content-Disposition", &disp)],
                &bytes,
            )
        }
        "forcing" => {
            let nc_raw = rec.report.forcing_nc_path.trim();
            if nc_raw.is_empty() {
                return write_error(stream, 404, "Not Found", cors, "No forcing file recorded");
            }
            let Ok(canon_file) = fs::canonicalize(nc_raw) else {
                return write_error(
                    stream,
                    404,
                    "Not Found",
                    cors,
                    "Forcing NetCDF file not found",
                );
            };
            if !canon_file.starts_with(&state.runs_dir) {
                return write_error(
                    stream,
                    403,
                    "Forbidden",
                    cors,
                    "Forcing file resides outside runs directory",
                );
            }
            let bytes = fs::read(&canon_file)?;
            let fname = canon_file
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("forcing.nc");
            let disp = format!("attachment; filename=\"{fname}\"");
            write_http_response(
                stream,
                200,
                "OK",
                "application/x-netcdf",
                cors,
                &[("Content-Disposition", &disp)],
                &bytes,
            )
        }
        _ => write_error(stream, 404, "Not Found", cors, "Unknown download kind"),
    }
}

fn serve_static(
    raw_path: &str,
    head_only: bool,
    stream: &mut TcpStream,
    state: &AppState,
    cors: Option<&str>,
) -> Result<()> {
    let Some(ref web_root) = state.web_dir else {
        return write_http_response(
            stream,
            200,
            "OK",
            "text/plain; charset=utf-8",
            cors,
            &[],
            b"CoLM Forecast Web API Server running (pass --web-dir <dir> to serve GUI static bundle).",
        );
    };

    let rel_str = raw_path.trim_start_matches('/');
    let mut rel_path = PathBuf::new();
    for comp in Path::new(rel_str).components() {
        match comp {
            Component::Normal(p) => rel_path.push(p),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return write_error(stream, 403, "Forbidden", cors, "Path traversal denied");
            }
        }
    }

    let candidate = if rel_str.is_empty() {
        web_root.join("index.html")
    } else {
        web_root.join(&rel_path)
    };

    let resolved = match fs::canonicalize(&candidate) {
        Ok(c) if c.starts_with(web_root) && c.is_file() => c,
        _ => {
            if candidate.extension().is_some() {
                return write_error(stream, 404, "Not Found", cors, "Static asset not found");
            }
            let fallback = web_root.join("index.html");
            match fs::canonicalize(&fallback) {
                Ok(c) if c.starts_with(web_root) && c.is_file() => c,
                _ => return write_error(stream, 404, "Not Found", cors, "index.html not found"),
            }
        }
    };

    let content_type = mime_for_path(&resolved);
    let body = if head_only {
        Vec::new()
    } else {
        fs::read(&resolved)?
    };
    write_http_response(stream, 200, "OK", content_type, cors, &[], &body)
}

fn mime_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use colm_forecast::HourlyData;

    fn pending_hub() -> Arc<JobHub> {
        Arc::new(JobHub {
            entry: Mutex::new(JobEntry {
                snapshot: JobSnapshot {
                    job_id: "cancel_race".into(),
                    status: "running".into(),
                    stage: 1,
                    progress: 10,
                    message: String::new(),
                    lines: vec![],
                    run_id: None,
                    report: None,
                    error: None,
                },
                events: vec![],
                child_pid: Some(42),
                cancelled: false,
                terminal: false,
            }),
            cv: Condvar::new(),
        })
    }

    fn successful_exit() -> std::process::ExitStatus {
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        std::process::ExitStatus::from_raw(0)
    }

    #[test]
    fn failed_cancellation_leaves_worker_able_to_finish() {
        let hub = pending_hub();
        let dir = temp_dir("failed_cancel");
        assert!(cancel_job(&hub, "cancel_race", |_| bail!("signal failed")).is_err());
        {
            let guard = hub.entry.lock().unwrap();
            assert!(!guard.cancelled && !guard.terminal);
            assert_eq!(guard.snapshot.status, "running");
            assert!(guard.events.is_empty());
        }
        finish_child_job(
            "cancel_race".into(),
            Ok(successful_exit()),
            &serde_json::to_vec(&sample_report("Cancel test")).unwrap(),
            &hub,
            &dir,
            &dir.join("work"),
            Value::Null,
        );
        let guard = hub.entry.lock().unwrap();
        assert!(guard.terminal);
        assert_eq!(guard.snapshot.status, "done");
        assert_eq!(guard.events.len(), 1);
        assert!(forecast_store::get_run(&dir, "cancel_race").is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn persistence_failure_reports_error_and_preserves_scratch() {
        let hub = pending_hub();
        let dir = temp_dir("failed_persist");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".store"), b"block store directory").unwrap();
        let work = dir.join("work");
        fs::create_dir_all(work.join("colm_case")).unwrap();
        let scratch = work.join("colm_case/state.nc");
        fs::write(&scratch, b"recoverable model state").unwrap();
        finish_child_job(
            "cancel_race".into(),
            Ok(successful_exit()),
            &serde_json::to_vec(&sample_report("Save test")).unwrap(),
            &hub,
            &dir,
            &work,
            Value::Null,
        );
        let guard = hub.entry.lock().unwrap();
        assert!(guard.terminal);
        assert_eq!(guard.snapshot.status, "error");
        assert!(guard
            .snapshot
            .error
            .as_ref()
            .unwrap()
            .contains("Failed to save"));
        assert_eq!(guard.events.len(), 1);
        assert!(guard.snapshot.run_id.is_none());
        assert_eq!(fs::read(scratch).unwrap(), b"recoverable model state");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cancellation_wins_without_persisting_a_late_result() {
        let hub = pending_hub();
        let dir = temp_dir("cancel_wins");
        let payload = serde_json::to_vec(&sample_report("Cancel test")).unwrap();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let cancel_hub = &hub;
            let cancel = scope.spawn(move || {
                cancel_job(cancel_hub, "cancel_race", |_| {
                    entered_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Ok(())
                })
            });
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let finish = scope.spawn(|| {
                finish_child_job(
                    "cancel_race".into(),
                    Ok(successful_exit()),
                    &payload,
                    &hub,
                    &dir,
                    &dir.join("work"),
                    Value::Null,
                )
            });
            release_tx.send(()).unwrap();
            assert!(cancel.join().unwrap().unwrap());
            finish.join().unwrap();
        });
        let guard = hub.entry.lock().unwrap();
        assert_eq!(guard.snapshot.status, "cancelled");
        assert!(guard.terminal && guard.cancelled);
        assert_eq!(guard.events.len(), 1);
        assert_eq!(guard.events[0].event_type, "cancelled");
        assert!(!dir.exists(), "cancelled result reached the store");
    }

    #[test]
    fn completion_owns_persistence_and_terminal_event_before_late_cancel() {
        let hub = pending_hub();
        let dir = temp_dir("finish_wins");
        fs::create_dir_all(dir.join(".store")).unwrap();
        let store_lock = colm_case::file_lock::exclusive(&dir.join(".store/.store.lock")).unwrap();
        let payload = serde_json::to_vec(&sample_report("Cancel test")).unwrap();
        std::thread::scope(|scope| {
            let finish = scope.spawn(|| {
                finish_child_job(
                    "cancel_race".into(),
                    Ok(successful_exit()),
                    &payload,
                    &hub,
                    &dir,
                    &dir.join("work"),
                    Value::Null,
                )
            });
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while hub.entry.try_lock().is_ok() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "completion did not claim job lock"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            let cancel = scope.spawn(|| {
                cancel_job(&hub, "cancel_race", |_| {
                    panic!("completed job must not be signalled")
                })
            });
            drop(store_lock);
            finish.join().unwrap();
            assert!(!cancel.join().unwrap().unwrap());
        });
        let guard = hub.entry.lock().unwrap();
        assert_eq!(guard.snapshot.status, "done");
        assert!(guard.terminal && !guard.cancelled);
        assert_eq!(guard.events.len(), 1);
        assert_eq!(guard.events[0].event_type, "done");
        assert!(forecast_store::get_run(&dir, "cancel_race").is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_stops_term_resistant_descendants_without_stopping_other_jobs() {
        fn spawn_group() -> Child {
            let mut command = Command::new("sh");
            command
                .args(["-c", "trap '' TERM; sleep 30 & echo ready; wait"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let mut child = colm_kernel::run::top_level_sidecar(&mut command)
                .spawn()
                .unwrap();
            let mut ready = String::new();
            BufReader::new(child.stdout.take().unwrap())
                .read_line(&mut ready)
                .unwrap();
            assert_eq!(ready.trim(), "ready");
            child
        }
        let mut target = spawn_group();
        let mut unrelated = spawn_group();
        let result = terminate_pid(target.id());
        let target_alive = forecast_process_group_alive(target.id()).unwrap();
        let unrelated_alive = forecast_process_group_alive(unrelated.id()).unwrap();
        // Always clean up our fixtures, including when a regression leaves descendants alive.
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", target.id())])
            .stderr(Stdio::null())
            .status();
        terminate_pid(unrelated.id()).unwrap();
        target.wait().unwrap();
        unrelated.wait().unwrap();
        result.unwrap();
        assert!(
            !target_alive,
            "cancelled model descendants are still running"
        );
        assert!(unrelated_alive, "cancellation reached an unrelated job");
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "colm_forecast_serve_{label}_{}_{nanos}",
            std::process::id()
        ))
    }

    fn http_raw(
        addr: std::net::SocketAddr,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> (u16, String) {
        let mut sock = TcpStream::connect(addr).unwrap();
        let _ = sock.set_read_timeout(Some(Duration::from_secs(5)));
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
        sock.write_all(req.as_bytes()).unwrap();
        sock.write_all(body).unwrap();
        sock.flush().unwrap();

        let mut resp = Vec::new();
        sock.read_to_end(&mut resp).unwrap();
        let text = String::from_utf8_lossy(&resp).into_owned();
        let status_code = text
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let body_part = text
            .split_once("\r\n\r\n")
            .map(|(_, b)| b.to_string())
            .unwrap_or_default();
        (status_code, body_part)
    }

    fn sample_report(site: &str) -> ForecastReport {
        let hourly = HourlyData {
            time: vec![
                "2026-11-12T00:00".to_string(),
                "2026-11-12T01:00".to_string(),
            ],
            temperature_2m: vec![Some(10.0), Some(11.0)],
            dew_point_2m: vec![Some(7.0), Some(8.0)],
            surface_pressure: vec![Some(1008.0), Some(1007.0)],
            precipitation: vec![Some(2.0), Some(8.0)],
            wind_speed_10m: vec![Some(3.0), Some(4.0)],
            shortwave_radiation: vec![Some(120.0), Some(180.0)],
            cloud_cover: vec![Some(60.0), Some(80.0)],
            elevation_m: Some(260.0),
            ..Default::default()
        };
        colm_forecast::build_forecast_report(
            &hourly,
            site,
            "ecmwf_ifs025",
            "ECMWF IFS 0.25",
            31.1,
            103.6,
            0,
            1,
            "",
        )
        .unwrap()
    }

    #[test]
    fn enforces_auth_static_jail_runs_crud_and_watershed_upload() {
        let web_dir = temp_dir("web");
        let runs_dir = temp_dir("runs");
        let model_root = temp_dir("models");
        fs::create_dir_all(&web_dir).unwrap();
        fs::write(web_dir.join("index.html"), "<html>CoLM Forecast</html>").unwrap();

        let mut srv = start_server(
            ServeConfig {
                bind_addr: "127.0.0.1:0".to_string(),
                web_dir: Some(web_dir.clone()),
                runs_dir: runs_dir.clone(),
                model_root: model_root.clone(),
                token: Some("secret-xyz".to_string()),
                cors_origin: None,
                schedule_interval_min: None,
            },
            false,
        )
        .unwrap();

        // 1. Static asset & traversal defense
        let (st, html) = http_raw(srv.local_addr, "GET", "/", &[], b"");
        assert_eq!(st, 200);
        assert!(html.contains("CoLM Forecast"));
        let (st_trav, _) = http_raw(srv.local_addr, "GET", "/../secret.txt", &[], b"");
        assert!(st_trav == 403 || st_trav == 404, "unexpected {st_trav}");

        // 2. Auth enforcement
        let (st_unauth, _) = http_raw(srv.local_addr, "GET", "/api/forecast/status", &[], b"");
        assert_eq!(st_unauth, 401);
        let (st_auth, status_body) = http_raw(
            srv.local_addr,
            "GET",
            "/api/forecast/status",
            &[("Authorization", "Bearer secret-xyz")],
            b"",
        );
        assert_eq!(st_auth, 200);
        assert!(status_body.contains("\"ok\":true"));

        // 3. Runs save -> list -> get -> download -> delete
        let save_payload = serde_json::to_vec(&json!({
            "id": "demo_run_1",
            "params": { "siteName": "Beichuan" },
            "report": sample_report("Beichuan"),
        }))
        .unwrap();
        let (st_save, _) = http_raw(
            srv.local_addr,
            "POST",
            "/api/forecast/runs",
            &[
                ("Authorization", "Bearer secret-xyz"),
                ("Content-Type", "application/json"),
            ],
            &save_payload,
        );
        assert_eq!(st_save, 201);

        let (st_list, list_body) = http_raw(
            srv.local_addr,
            "GET",
            "/api/forecast/runs",
            &[("Authorization", "Bearer secret-xyz")],
            b"",
        );
        assert_eq!(st_list, 200);
        assert!(list_body.contains("demo_run_1"));

        let (st_dl, dl_body) = http_raw(
            srv.local_addr,
            "GET",
            "/api/forecast/runs/demo_run_1/download/report?token=secret-xyz",
            &[],
            b"",
        );
        assert_eq!(st_dl, 200);
        assert!(dl_body.contains("Beichuan"));

        let (st_del, _) = http_raw(
            srv.local_addr,
            "DELETE",
            "/api/forecast/runs/demo_run_1",
            &[("Authorization", "Bearer secret-xyz")],
            b"",
        );
        assert_eq!(st_del, 200);

        // 4. Watershed GeoJSON upload (raw binary + X-File-Name)
        let gj = br#"{"type":"Polygon","coordinates":[[[104.0,33.0],[105.0,33.0],[105.0,34.0],[104.0,34.0],[104.0,33.0]]]}"#;
        let (st_ws, ws_body) = http_raw(
            srv.local_addr,
            "POST",
            "/api/forecast/watershed",
            &[
                ("Authorization", "Bearer secret-xyz"),
                ("X-File-Name", "basin.geojson"),
            ],
            gj,
        );
        assert_eq!(st_ws, 200, "ws_body={ws_body}");
        assert!(ws_body.contains("\"vertex_count\":4"));

        // 5. Exposures GET -> PUT -> GET round-trip
        let (st_exp0, body_exp0) = http_raw(
            srv.local_addr,
            "GET",
            "/api/forecast/exposures",
            &[("Authorization", "Bearer secret-xyz")],
            b"",
        );
        assert_eq!(st_exp0, 200);
        assert_eq!(body_exp0.trim(), "[]");

        let exp_payload = serde_json::to_vec(&json!([{
            "id": "exp_demo_1",
            "name": "北川下游跨河大桥",
            "category": "bridge",
            "lat": 31.82,
            "lon": 104.46,
            "population": 350,
            "warnDischargeM3s": 180.0,
            "warnFos": 1.28,
            "warnPrecipMmH": 16.0
        }]))
        .unwrap();
        let (st_exp_put, body_exp_put) = http_raw(
            srv.local_addr,
            "PUT",
            "/api/forecast/exposures",
            &[
                ("Authorization", "Bearer secret-xyz"),
                ("Content-Type", "application/json"),
            ],
            &exp_payload,
        );
        assert_eq!(st_exp_put, 200, "body_exp_put={body_exp_put}");
        assert!(body_exp_put.contains("exp_demo_1"));

        let (st_exp1, body_exp1) = http_raw(
            srv.local_addr,
            "GET",
            "/api/forecast/exposures",
            &[("Authorization", "Bearer secret-xyz")],
            b"",
        );
        assert_eq!(st_exp1, 200);
        assert!(body_exp1.contains("北川下游跨河大桥"));

        srv.stop();
        let _ = fs::remove_dir_all(&web_dir);
        let _ = fs::remove_dir_all(&runs_dir);
        let _ = fs::remove_dir_all(&model_root);
    }

    #[test]
    fn schedule_endpoints_persist_and_deliver_alert_webhook() {
        let runs_dir = temp_dir("sched_runs");
        let model_root = temp_dir("sched_models");

        // Spin up a local mock webhook receiver with nonblocking timeout
        let hook_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let hook_addr = hook_listener.local_addr().unwrap();
        hook_listener.set_nonblocking(true).unwrap();
        let hook_thread = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut sock = loop {
                match hook_listener.accept() {
                    Ok((s, _)) => break s,
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "Timed out waiting for webhook delivery"
                        );
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    Err(err) => panic!("Webhook listener accept error: {err}"),
                }
            };
            let _ = sock.set_nonblocking(false);
            let _ = sock.set_read_timeout(Some(Duration::from_secs(3)));
            let mut buf = [0u8; 8192];
            let n = sock.read(&mut buf).unwrap();
            let body = String::from_utf8_lossy(&buf[..n]).to_string();
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            body
        });

        let mut srv = start_server(
            ServeConfig {
                bind_addr: "127.0.0.1:0".to_string(),
                web_dir: None,
                runs_dir: runs_dir.clone(),
                model_root: model_root.clone(),
                token: None,
                cors_origin: None,
                schedule_interval_min: Some(120),
            },
            false,
        )
        .unwrap();

        let (st_get, body_get) =
            http_raw(srv.local_addr, "GET", "/api/forecast/schedule", &[], b"");
        assert_eq!(st_get, 200);
        assert!(body_get.contains("\"intervalMin\":120"));

        let put_payload = serde_json::to_vec(&json!({
            "enabled": true,
            "intervalMin": 30,
            "retentionRuns": 5,
            "alertMinLevel": "watch",
            "webhookUrl": format!("http://{hook_addr}/webhook"),
            "job": {
                "siteName": "Wenchuan",
                "lat": 31.1,
                "lon": 103.6,
                "sourceId": "ecmwf_ifs025",
                "sourceLabel": "ECMWF IFS 0.25",
                "pastDays": 2,
                "forecastDays": 7,
                "runColm": false,
                "hydroCoupled": false,
                "spatialMode": "point"
            }
        }))
        .unwrap();
        let (st_put, body_put) = http_raw(
            srv.local_addr,
            "PUT",
            "/api/forecast/schedule",
            &[("Content-Type", "application/json")],
            &put_payload,
        );
        assert_eq!(st_put, 200, "body_put={body_put}");
        assert!(body_put.contains("\"enabled\":true"));
        assert!(body_put.contains("\"nextRunEpochS\":"));

        // Save a high-rainfall run that exceeds "watch" and fires the webhook
        let heavy_hourly = HourlyData {
            time: vec![
                "2026-11-12T00:00".to_string(),
                "2026-11-12T01:00".to_string(),
                "2026-11-12T02:00".to_string(),
            ],
            temperature_2m: vec![Some(12.0), Some(11.5), Some(11.0)],
            dew_point_2m: vec![Some(10.0), Some(10.0), Some(10.0)],
            surface_pressure: vec![Some(1002.0), Some(1000.0), Some(999.0)],
            precipitation: vec![Some(15.0), Some(38.0), Some(28.0)],
            wind_speed_10m: vec![Some(5.0), Some(7.0), Some(6.0)],
            shortwave_radiation: vec![Some(80.0), Some(60.0), Some(40.0)],
            cloud_cover: vec![Some(90.0), Some(100.0), Some(95.0)],
            elevation_m: Some(260.0),
            ..Default::default()
        };
        let high_risk_report = colm_forecast::build_forecast_report(
            &heavy_hourly,
            "Wenchuan",
            "ecmwf_ifs025",
            "ECMWF IFS 0.25",
            31.1,
            103.6,
            0,
            2,
            "",
        )
        .unwrap();
        let run_payload = serde_json::to_vec(&json!({
            "id": "job_sched_mock_1",
            "params": { "siteName": "Wenchuan" },
            "report": high_risk_report,
        }))
        .unwrap();
        let (st_save, _) = http_raw(
            srv.local_addr,
            "POST",
            "/api/forecast/runs",
            &[("Content-Type", "application/json")],
            &run_payload,
        );
        assert_eq!(st_save, 201);

        let hook_req = hook_thread.join().unwrap();
        assert!(hook_req.contains("colm_forecast_alert"));
        assert!(hook_req.contains("job_sched_mock_1"));

        let (st_status, body_status) =
            http_raw(srv.local_addr, "GET", "/api/forecast/status", &[], b"");
        assert_eq!(st_status, 200);
        assert!(body_status.contains("\"unreadAlertCount\":1"));

        let (st_ack, body_ack) = http_raw(
            srv.local_addr,
            "POST",
            "/api/forecast/alerts/ack",
            &[("Content-Type", "application/json")],
            b"{}",
        );
        assert_eq!(st_ack, 200);
        assert!(body_ack.contains("\"unreadAlertCount\":0"));

        srv.stop();
        let _ = fs::remove_dir_all(&runs_dir);
        let _ = fs::remove_dir_all(&model_root);
    }
}
