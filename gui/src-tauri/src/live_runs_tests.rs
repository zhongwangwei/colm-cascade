use super::*;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "colm-live-runs-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, key: &str, pid: u32, program: &str) {
    let entry = Entry {
        key: key.into(),
        pid,
        program: program.into(),
        operation_id: None,
        recorded_ms: None,
        owner: Some("test-owner".into()),
        study_run_id: None,
        study_startup_lock: None,
    };
    std::fs::write(
        dir.join(format!("{pid}.json")),
        serde_json::to_vec(&entry).unwrap(),
    )
    .unwrap();
}

#[test]
fn records_of_dead_or_reused_pids_are_dropped_without_stopping_anything() {
    let dir = scratch("stale");
    write(&dir, "/p/dead", 11, "colm-cli");
    write(&dir, "/p/reused", 12, "colm-cli");
    std::fs::write(dir.join("junk.json"), "not json").unwrap();
    let stopped = sweep(
        &dir,
        "colm-cli",
        |pid| {
            // 12 号被一个不相干的程序复用了。
            (pid == 12).then(|| "/usr/bin/vim notes.txt".to_owned())
        },
        None,
        |_, _| Ok(()),
    );
    assert!(stopped.is_empty(), "{stopped:?}");
    assert!(!std::fs::read_dir(&dir).unwrap().any(|entry| entry
        .unwrap()
        .path()
        .extension()
        .is_some_and(|ext| ext == "json")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn a_run_left_by_a_crashed_window_is_stopped_on_the_next_start() {
    let dir = scratch("orphan");
    let mut command = std::process::Command::new("sleep");
    command.arg("30");
    let mut child = colm_kernel::run::top_level_sidecar(&mut command)
        .spawn()
        .unwrap();
    let pid = child.id();
    write(&dir, "/p/orphan", pid, "sleep");
    let stopped = sweep(&dir, "colm-cli", alive_colm_cli, None, |_, _| Ok(()));
    assert_eq!(stopped, vec!["/p/orphan".to_string()]);
    let status = child.wait().unwrap();
    assert!(!status.success(), "{status}");
    assert!(!std::fs::read_dir(&dir).unwrap().any(|entry| entry
        .unwrap()
        .path()
        .extension()
        .is_some_and(|ext| ext == "json")));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn interruption_settles_only_the_recorded_local_operation() {
    let dir = scratch("ledger");
    let ledger = colm_history::History::open(dir.join("history.sqlite3")).unwrap();
    let mut old = colm_history::Event::start("run");
    old.case_path = Some("/case/a".into());
    old.location = Some("local".into());
    ledger.append(&old).unwrap();
    let mut newer = colm_history::Event::start("run");
    newer.case_path = old.case_path.clone();
    ledger.append(&newer).unwrap();
    let entry = Entry {
        key: "/case/a".into(),
        pid: 42,
        program: "colm-cli".into(),
        operation_id: Some(old.operation_id.clone()),
        recorded_ms: Some(colm_history::now_ms()),
        owner: None,
        study_run_id: None,
        study_startup_lock: None,
    };
    settle_interrupted(&ledger, &entry).unwrap();
    let result = ledger.detail(&old.operation_id).unwrap().unwrap();
    assert_eq!(result.operation.latest.status, "interrupted");
    assert!(!result.operation.needs_reconciliation);
    assert_eq!(
        ledger
            .detail(&newer.operation_id)
            .unwrap()
            .unwrap()
            .operation
            .latest
            .status,
        "running"
    );
    settle_interrupted(&ledger, &entry).unwrap();
    assert_eq!(
        ledger
            .detail(&old.operation_id)
            .unwrap()
            .unwrap()
            .events
            .len(),
        2
    );
    drop(ledger);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_registration_does_not_guess_between_unfinished_operations() {
    let dir = scratch("ambiguous");
    let ledger = colm_history::History::open(dir.join("history.sqlite3")).unwrap();
    for _ in 0..2 {
        let mut event = colm_history::Event::start("run");
        event.case_path = Some("/case/a".into());
        ledger.append(&event).unwrap();
    }
    let entry = Entry {
        key: "/case/a".into(),
        pid: 42,
        program: "colm-cli".into(),
        operation_id: None,
        recorded_ms: Some(colm_history::now_ms()),
        owner: None,
        study_run_id: None,
        study_startup_lock: None,
    };
    assert!(settle_interrupted(&ledger, &entry).is_err());
    assert!(ledger
        .query(&Default::default())
        .unwrap()
        .items
        .iter()
        .all(|op| op.latest.status == "running"));
    drop(ledger);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn another_gui_cannot_reclaim_a_live_owners_tasks() {
    let dir = scratch("live-owner");
    let owner = colm_case::file_lock::exclusive(&owner_lock_path(&dir, "test-owner")).unwrap();
    write(&dir, "/p/live", 42, "colm-cli");
    let stopped = sweep(
        &dir,
        "colm-cli",
        |_| panic!("a live GUI's task must not even be probed"),
        None,
        |_, _| panic!("a live GUI's task must not be finalized"),
    );
    assert!(stopped.is_empty());
    assert!(dir.join("42.json").is_file());
    drop(owner);
    sweep(&dir, "colm-cli", |_| None, None, |_, _| Ok(()));
    assert!(!dir.join("42.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_live_registration_does_not_prove_its_gui_crashed() {
    let dir = scratch("legacy-live");
    let path = dir.join("42.json");
    std::fs::write(&path, r#"{"key":"/p/live","pid":42,"program":"colm-cli"}"#).unwrap();
    let stopped = sweep(
        &dir,
        "colm-cli",
        |_| Some("colm-cli run /p/live".into()),
        None,
        |_, _| panic!("legacy live task cannot safely be reclaimed"),
    );
    assert!(stopped.is_empty());
    assert!(path.is_file());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dead_outer_study_retains_run_identity_and_retries_failed_recovery() {
    let dir = scratch("study-retry");
    let path = dir.join("42.json");
    let entry = Entry {
        key: "study:/p/frozen-study".into(),
        pid: 42,
        program: "colm-cli".into(),
        operation_id: None,
        recorded_ms: Some(colm_history::now_ms()),
        owner: Some("test-owner".into()),
        study_run_id: Some("delegated-study-run".into()),
        study_startup_lock: None,
    };
    std::fs::write(&path, serde_json::to_vec(&entry).unwrap()).unwrap();
    let called = std::cell::Cell::new(false);
    sweep(
        &dir,
        "colm-cli",
        |_| None,
        None,
        |registered, _| {
            called.set(true);
            assert_eq!(
                registered.study_run_id.as_deref(),
                Some("delegated-study-run")
            );
            assert_eq!(registered.pid, 42);
            Err("inner scheduler has not exited yet".into())
        },
    );
    assert!(called.get(), "dead outer process still needs study cleanup");
    assert!(path.is_file(), "failed recovery must remain retryable");
    sweep(
        &dir,
        "colm-cli",
        |_| None,
        None,
        |registered, _| {
            assert_eq!(
                registered.study_run_id.as_deref(),
                Some("delegated-study-run")
            );
            Ok(())
        },
    );
    assert!(!path.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_study_recovery_persists_inner_identity_and_rejects_replaced_locks() {
    let dir = scratch("legacy-study-lock");
    let study_dir = dir.join("study");
    std::fs::create_dir(&study_dir).unwrap();
    let key = format!("study:{}", study_dir.display());
    write(&dir, &key, 42, "colm-cli");
    let original = serde_json::json!({
        "pid": 99,
        "executable": "colm-cli",
        "started_unix": 100,
        "run_id": null
    });
    let observed: crate::sidecar::StudyLockSnapshot =
        serde_json::from_value(original.clone()).unwrap();
    persist_study_lock(&dir, 42, &observed);
    let changed = serde_json::json!({
        "pid": 99,
        "executable": "colm-cli",
        "started_unix": 200,
        "run_id": null
    });
    // A later observation must not replace the first identity retained for crash recovery.
    persist_study_lock(&dir, 42, &serde_json::from_value(changed.clone()).unwrap());
    std::fs::write(study_dir.join("run.lock"), changed.to_string()).unwrap();
    sweep(
        &dir,
        "colm-cli",
        |_| panic!("a replacement study lock must be rejected before termination"),
        None,
        |_, _| panic!("a replacement study must not be finalized"),
    );
    assert!(dir.join("42.json").is_file());
    std::fs::write(study_dir.join("run.lock"), original.to_string()).unwrap();
    let called = std::cell::Cell::new(false);
    sweep(
        &dir,
        "colm-cli",
        |_| None,
        None,
        |entry, lock| {
            called.set(true);
            assert_eq!(entry.pid, 42);
            assert_eq!(lock, Some(&observed));
            assert_eq!(entry.study_startup_lock.as_ref(), Some(&observed));
            Ok(())
        },
    );
    assert!(called.get());
    assert!(!dir.join("42.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn dead_outer_study_stops_surviving_lock_owner_before_finalizing() {
    let dir = scratch("surviving-lock-owner");
    let study_dir = dir.join("study");
    std::fs::create_dir(&study_dir).unwrap();
    let mut cmd = std::process::Command::new("sleep");
    cmd.arg("30");
    let mut inner = colm_kernel::run::top_level_sidecar(&mut cmd)
        .spawn()
        .unwrap();
    let inner_pid = inner.id();
    let image = crate::sidecar::process_image_name(inner_pid)
        .expect("surviving lock owner has a visible image name");
    let lock_json = serde_json::json!({
        "pid": inner_pid,
        "executable": image,
        "started_unix": 100,
        "run_id": "delegated-study-run"
    });
    let expected_lock: crate::sidecar::StudyLockSnapshot =
        serde_json::from_value(lock_json.clone()).unwrap();
    std::fs::write(study_dir.join("run.lock"), lock_json.to_string()).unwrap();

    let key = format!("study:{}", study_dir.display());
    let entry = Entry {
        key: key.clone(),
        pid: 42,
        program: "colm-cli".into(),
        operation_id: None,
        recorded_ms: Some(colm_history::now_ms()),
        owner: Some("test-owner".into()),
        study_run_id: Some("delegated-study-run".into()),
        study_startup_lock: None,
    };
    let record_path = dir.join("42.json");
    std::fs::write(&record_path, serde_json::to_vec(&entry).unwrap()).unwrap();

    let finalized = std::cell::Cell::new(false);
    let stopped = sweep(
        &dir,
        "colm-cli",
        |_| None,
        None,
        |registered, lock| {
            finalize_interrupted_study_with(registered, lock, |study, outer_pid, run_id, lock| {
                finalized.set(true);
                assert!(
                    !crate::sidecar::process_alive(inner_pid),
                    "inner lock owner must be stopped before calling study-finalize-cancel"
                );
                assert_eq!(study, study_dir.to_string_lossy());
                assert_eq!(outer_pid, 42);
                assert_eq!(run_id, Some("delegated-study-run"));
                assert_eq!(lock, Some(&expected_lock));
                Ok("finalized".into())
            })
        },
    );
    assert!(finalized.get());
    assert_eq!(stopped, vec![key]);
    assert!(!record_path.exists());
    let status = inner.wait().unwrap();
    assert!(!status.success(), "{status}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn dead_outer_study_does_not_kill_reused_lock_pid() {
    let dir = scratch("reused-lock-owner");
    let study_dir = dir.join("study");
    std::fs::create_dir(&study_dir).unwrap();
    let mut cmd = std::process::Command::new("sleep");
    cmd.arg("30");
    let mut unrelated = colm_kernel::run::top_level_sidecar(&mut cmd)
        .spawn()
        .unwrap();
    let unrelated_pid = unrelated.id();
    let lock_json = serde_json::json!({
        "pid": unrelated_pid,
        "executable": "/usr/local/bin/colm-cli",
        "started_unix": 100,
        "run_id": "delegated-study-run"
    });
    std::fs::write(study_dir.join("run.lock"), lock_json.to_string()).unwrap();

    let key = format!("study:{}", study_dir.display());
    let entry = Entry {
        key,
        pid: 42,
        program: "colm-cli".into(),
        operation_id: None,
        recorded_ms: Some(colm_history::now_ms()),
        owner: Some("test-owner".into()),
        study_run_id: Some("delegated-study-run".into()),
        study_startup_lock: None,
    };
    let record_path = dir.join("42.json");
    std::fs::write(&record_path, serde_json::to_vec(&entry).unwrap()).unwrap();

    let stopped = sweep(
        &dir,
        "colm-cli",
        |_| None,
        None,
        |registered, lock| {
            finalize_interrupted_study_with(registered, lock, |_, _, _, _| {
                Err("refused by CLI: reused pid is not the recorded scheduler".into())
            })
        },
    );
    assert!(stopped.is_empty(), "{stopped:?}");
    assert!(crate::sidecar::process_alive(unrelated_pid));
    assert!(record_path.is_file());
    crate::sidecar::terminate_process_tree(unrelated_pid).unwrap();
    let _ = unrelated.wait();
    std::fs::remove_dir_all(dir).unwrap();
}
