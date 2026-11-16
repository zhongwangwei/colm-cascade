//! 本机运行的落盘登记，供崩溃/强退之后的下一次启动清理孤儿进程（GUI 审查 B-12）。
//!
//! `top_level_sidecar` 让每个 colm-cli 自成进程组，窗口进程死了它们照跑：重开以后 `RunProcesses`
//! 是空的，界面既不当它在跑、也停不了它，再点一次开始就有两个进程写同一个 `runs/`。正常关窗由
//! `stop_everything` 收拾；这里只管"没来得及收拾"的那种。
//!
//! 每个运行一个 `<pid>.json`，开始时写、结束时删，不做读改写，并发运行之间不用加锁。只在真正的
//! 应用里打开（[`enable`]），单元测试里的 `RunProcesses` 不会碰用户目录。
//!
//! 启动时只停"仍活着、自成进程组、命令行里是 colm-cli"的进程：PID 会被复用，三条都对上才认。
//! 被否决：启动时把它们接回界面继续显示进度 —— stdout 管道已随旧窗口断了，进度和日志都接不回来，
//! 半截的输出也不能当结果用。
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static DIR: OnceLock<PathBuf> = OnceLock::new();
static OWNER: OnceLock<(String, std::fs::File)> = OnceLock::new();
static SWEPT: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(serde::Serialize, serde::Deserialize)]
struct Entry {
    key: String,
    pid: u32,
    /// 写登记时 colm-cli 的文件名，用来核对 PID 没被别的程序复用。
    program: String,
    #[serde(default)]
    operation_id: Option<String>,
    #[serde(default)]
    recorded_ms: Option<i64>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    study_run_id: Option<String>,
    #[serde(default)]
    study_startup_lock: Option<crate::sidecar::StudyLockSnapshot>,
}

/// 登记目录放在历史库旁边：跟着 `COLM_HISTORY_DB`/隔离 HOME 走，e2e 不会碰到真实用户的登记。
fn default_dir() -> Option<PathBuf> {
    colm_history::default_db_path()
        .ok()?
        .parent()
        .map(|parent| parent.join("live-runs"))
}

/// 应用启动时调用：打开登记，并先清掉上次没收拾的运行。
pub(crate) fn enable() {
    let Some(dir) = default_dir() else {
        return;
    };
    let owner = colm_history::Event::start("gui-owner").operation_id;
    let lock = std::fs::create_dir_all(&dir)
        .map_err(|error| error.to_string())
        .and_then(|()| {
            colm_case::file_lock::exclusive(&owner_lock_path(&dir, &owner))
                .map_err(|error| error.to_string())
        });
    let Ok(lock) = lock else {
        eprintln!("cannot register GUI ownership for crash recovery: {lock:?}");
        return;
    };
    let _ = OWNER.set((owner, lock));
    let ledger = colm_history::History::open_default().ok();
    let stopped = sweep(
        &dir,
        &program_name(),
        alive_colm_cli,
        ledger.as_ref(),
        finalize_interrupted_study,
    );
    if let Ok(mut swept) = SWEPT.lock() {
        *swept = stopped;
    }
    let _ = DIR.set(dir);
}

fn program_name() -> String {
    crate::sidecar::resolve_cli()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "colm-cli".into())
}

pub(crate) fn record(key: &str, pid: u32, study_run_id: Option<&str>) {
    let Some(dir) = DIR.get() else {
        return;
    };
    let Some((owner, _lock)) = OWNER.get() else {
        return;
    };
    let entry = Entry {
        key: key.to_owned(),
        pid,
        program: program_name(),
        operation_id: None,
        recorded_ms: Some(colm_history::now_ms()),
        owner: Some(owner.clone()),
        study_run_id: study_run_id.map(str::to_owned),
        study_startup_lock: None,
    };
    // 写不下只是少了崩溃后的清理，不能因此拒绝运行。
    let _ = std::fs::create_dir_all(dir).and_then(|()| {
        crate::config::write_export_text_atomic(
            &dir.join(format!("{pid}.json")),
            serde_json::to_string(&entry).unwrap_or_default(),
        )
        .map_err(std::io::Error::other)
    });
}

pub(crate) fn bind_operation(pid: u32, operation_id: &str) {
    let Some(dir) = DIR.get() else {
        return;
    };
    let path = dir.join(format!("{pid}.json"));
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let Ok(mut entry) = serde_json::from_slice::<Entry>(&bytes) else {
        return;
    };
    entry.operation_id = Some(operation_id.to_owned());
    if let Ok(text) = serde_json::to_string(&entry) {
        let _ = crate::config::write_export_text_atomic(&path, text);
    }
}
pub(crate) fn bind_study_lock(pid: u32, lock: &crate::sidecar::StudyLockSnapshot) {
    let Some(dir) = DIR.get() else {
        return;
    };
    persist_study_lock(dir, pid, lock);
}

fn persist_study_lock(dir: &Path, pid: u32, lock: &crate::sidecar::StudyLockSnapshot) {
    let path = dir.join(format!("{pid}.json"));
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let Ok(mut entry) = serde_json::from_slice::<Entry>(&bytes) else {
        return;
    };
    entry.study_startup_lock.get_or_insert_with(|| lock.clone());
    if let Ok(text) = serde_json::to_string(&entry) {
        let _ = crate::config::write_export_text_atomic(&path, text);
    }
}

fn settle_interrupted(ledger: &colm_history::History, entry: &Entry) -> Result<(), String> {
    if entry.key.starts_with("study:") {
        return Ok(());
    }
    let mut offset = 0;
    let mut candidates = Vec::new();
    loop {
        let page = ledger
            .query_audit(&colm_history::Query {
                case_path: Some(entry.key.clone()),
                limit: 200,
                offset,
                ..Default::default()
            })
            .map_err(|e| e.to_string())?;
        for operation in &page.items {
            let event = &operation.latest;
            if event.kind != "run"
                || event.host.is_some()
                || event.location.as_deref() == Some("remote")
                || colm_history::confirmed_status(&event.status)
            {
                continue;
            }
            let matches = if let Some(id) = &entry.operation_id {
                event.operation_id == *id
            } else {
                entry
                    .recorded_ms
                    .zip(operation.started_ms)
                    .is_some_and(|(recorded, started)| started <= recorded)
            };
            if !matches {
                continue;
            }
            candidates.push(event.clone());
        }
        offset += page.items.len() as u64;
        if offset >= page.total || page.items.is_empty() {
            break;
        }
    }
    if entry.operation_id.is_none() && candidates.len() > 1 {
        return Err("legacy live-run registration has ambiguous operation identity".into());
    }
    for event in candidates {
        let mut end = event.next(colm_history::EventPhase::Finished, "interrupted");
        end.detail["interruption_reason"] = serde_json::json!("application_exited");
        ledger
            .append_if_latest(&event.event_id, &end)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn clear(pid: u32) {
    if let Some(dir) = DIR.get() {
        let _ = std::fs::remove_file(dir.join(format!("{pid}.json")));
    }
}

fn owner_lock_path(dir: &Path, owner: &str) -> PathBuf {
    dir.join(format!("owner-{owner}.lock"))
}

fn finalize_interrupted_study(
    entry: &Entry,
    lock: Option<&crate::sidecar::StudyLockSnapshot>,
) -> Result<(), String> {
    finalize_interrupted_study_with(entry, lock, |study, outer_pid, run_id, lock| {
        crate::sidecar::finalize_study_cancel(study, outer_pid, run_id, lock)
    })
}

fn finalize_interrupted_study_with(
    entry: &Entry,
    lock: Option<&crate::sidecar::StudyLockSnapshot>,
    finalize: impl FnOnce(
        &str,
        u32,
        Option<&str>,
        Option<&crate::sidecar::StudyLockSnapshot>,
    ) -> Result<String, String>,
) -> Result<(), String> {
    if let Some(study) = entry.key.strip_prefix("study:") {
        // 冻结模型修订运行时，外层退出后锁文件里的内层调度器可能仍作为独立会话继续运行；
        // 先终止已通过身份核对的锁持有者，否则 CLI 收尾会因调度器仍在运行而持续拒绝。
        crate::sidecar::terminate_study_lock_owner(lock)?;
        finalize(study, entry.pid, entry.study_run_id.as_deref(), lock)?;
    }
    Ok(())
}

/// Only reclaim tasks after their GUI releases its owner lock; retain failed recovery records.
fn sweep(
    dir: &Path,
    program: &str,
    alive: impl Fn(u32) -> Option<String>,
    ledger: Option<&colm_history::History>,
    finalize_study: impl Fn(&Entry, Option<&crate::sidecar::StudyLockSnapshot>) -> Result<(), String>,
) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut stopped = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let entry = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Entry>(&bytes).ok());
        if let Some(mut entry) = entry {
            // Hold the same lock throughout recovery, also excluding simultaneous GUI startups.
            let _owner_lock = if let Some(owner) = &entry.owner {
                if owner.is_empty()
                    || !owner
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                {
                    continue;
                }
                match colm_case::file_lock::try_exclusive(&owner_lock_path(dir, owner)) {
                    Ok(Some(lock)) => Some(lock),
                    Ok(None) => continue,
                    Err(error) => {
                        eprintln!("cannot verify GUI owner for {}: {error}", entry.key);
                        continue;
                    }
                }
            } else {
                // Old registrations cannot prove that their GUI exited; leave live tasks alone.
                if alive(entry.pid).is_some_and(|command| {
                    command.contains(&entry.program) || command.contains(program)
                }) {
                    continue;
                }
                None
            };
            if entry.recorded_ms.is_none() {
                entry.recorded_ms = std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|time| time.as_millis().min(i64::MAX as u128) as i64);
            }
            let study_lock = if let Some(study) = entry.key.strip_prefix("study:") {
                match crate::sidecar::recovery_study_lock(
                    study,
                    entry.pid,
                    entry.study_run_id.as_deref(),
                    entry.study_startup_lock.as_ref(),
                ) {
                    Ok(lock) => lock,
                    Err(error) => {
                        eprintln!("cannot verify interrupted study {}: {error}", entry.key);
                        continue;
                    }
                }
            } else {
                None
            };
            let ours = alive(entry.pid).is_some_and(|command| {
                command.contains(&entry.program) || command.contains(program)
            });
            let terminated = !ours || crate::sidecar::terminate_process_tree(entry.pid).is_ok();
            if !terminated {
                continue;
            }
            if ours {
                stopped.push(entry.key.clone());
            }
            if let Some(ledger) = ledger {
                if settle_interrupted(ledger, &entry).is_err() {
                    continue;
                }
            }
            let inner_study_alive =
                !ours && crate::sidecar::study_lock_owner_alive(study_lock.as_ref());
            let finalized = finalize_study(&entry, study_lock.as_ref());
            if inner_study_alive && !crate::sidecar::study_lock_owner_alive(study_lock.as_ref()) {
                stopped.push(entry.key.clone());
            }
            if let Err(error) = finalized {
                eprintln!("cannot finish interrupted task {}: {error}", entry.key);
                continue;
            }
            let _ = std::fs::remove_file(&path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
    stopped
}

/// 这个 PID 仍是一个自成进程组的活进程时返回它的命令行。
#[cfg(unix)]
fn alive_colm_cli(pid: u32) -> Option<String> {
    if let Ok(output) = crate::sidecar::sidecar_command("ps")
        .args(["-p", &pid.to_string(), "-o", "pgid=,stat=,command="])
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            let line = text.lines().next()?.trim();
            let mut fields = line.splitn(3, char::is_whitespace);
            let group = fields.next()?;
            let stat = fields.next()?.trim();
            let command = fields.next().unwrap_or("").trim();
            return (group == pid.to_string() && !stat.starts_with('Z'))
                .then(|| command.to_owned());
        }
    }
    // 与 `process_group_alive` 相同：沙箱里 `ps` 可能不可执行。`pgrep -g` 只用于
    // 确认这个 PID 还是进程组 leader；`sweep` 仍会再核对命令行里有没有登记的程序名。
    let output = crate::sidecar::sidecar_command("pgrep")
        .args(["-fl", "-g", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    text.lines().next().map(str::to_owned)
}

#[cfg(windows)]
fn alive_colm_cli(pid: u32) -> Option<String> {
    let output = crate::sidecar::sidecar_command("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.contains(&format!("\"{pid}\"")).then_some(text)
}

#[cfg(not(any(unix, windows)))]
fn alive_colm_cli(_pid: u32) -> Option<String> {
    None
}

/// 这次启动时停掉的上次遗留运行；只交出一次，前端提示过就清空。
#[tauri::command]
pub fn live_runs_swept() -> Vec<String> {
    SWEPT
        .lock()
        .map(|mut swept| std::mem::take(&mut *swept))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "live_runs_tests.rs"]
mod live_runs_tests;
