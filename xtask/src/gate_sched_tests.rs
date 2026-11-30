use std::{
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use super::{Plan, run, slug};
use crate::{
    fixture::Repo,
    gate::{Outcome, Palette},
    gate_exec::{Cmd, commands},
};

const PLAIN: Palette = Palette {
    bold: "",
    red: "",
    green: "",
    yellow: "",
    reset: "",
};

fn outcome<'a>(steps: &'a [(String, Outcome)], label: &str) -> &'a Outcome {
    &steps.iter().find(|(l, _)| l == label).expect(label).1
}

#[test]
fn after_a_failure_the_rest_is_not_run_unless_asked_to_keep_going() {
    // A program that does not exist fails to start on every host. The second step waits behind the
    // first's lock, so it has not started when the first fails.
    let repo = Repo::new(&[]);
    let missing = || commands(vec![Cmd::new("mailcal-no-such-program")]);
    let mut stopping = Plan::default();
    stopping.add("first", &[], Some("dir"), missing());
    stopping.add("second", &[], Some("dir"), missing());
    let (steps, timings) = run(repo.root(), stopping, false, &PLAIN);
    assert!(matches!(outcome(&steps, "first"), Outcome::Fail));
    assert!(matches!(outcome(&steps, "second"), Outcome::Skip(_)));
    assert!(timings.contains_key("first"));

    let mut going = Plan::default();
    going.add("first", &[], Some("dir"), missing());
    going.add("second", &[], Some("dir"), missing());
    let (steps, _) = run(repo.root(), going, true, &PLAIN);
    assert!(matches!(outcome(&steps, "first"), Outcome::Fail));
    assert!(matches!(outcome(&steps, "second"), Outcome::Fail));
}

/// The helper below, by the name libtest filters on.
const HELPER: &str = "gate_sched::tests::helper_process";

/// Not a test: the process the next test runs as a step. Told to, it starts another of itself,
/// which writes a count to a file every 20 ms, so the test can tell whether a process under the
/// step's own is still alive.
#[test]
#[ignore = "a process the stopped-step test starts"]
fn helper_process() {
    let Some(beat) = std::env::var_os("MAILCAL_GATE_TEST_BEAT") else {
        return;
    };
    if let Some(pid_file) = std::env::var_os("MAILCAL_GATE_TEST_DETACH") {
        #[allow(clippy::zombie_processes)] // It outlives this one on purpose.
        let grandchild = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", HELPER, "--ignored"])
            .env_remove("MAILCAL_GATE_TEST_DETACH")
            .spawn()
            .unwrap();
        std::fs::write(pid_file, grandchild.id().to_string()).unwrap();
        return;
    }
    if std::env::var_os("MAILCAL_GATE_TEST_PARENT").is_some() {
        let _ = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", HELPER, "--ignored"])
            .env_remove("MAILCAL_GATE_TEST_PARENT")
            .spawn();
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    for n in 0..3000 {
        let _ = std::fs::write(&beat, n.to_string());
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_step_the_gate_stops_says_why_and_takes_what_it_started_with_it() {
    let repo = Repo::new(&[]);
    let beat = repo.root().join("beat");
    let mut plan = Plan::default();
    let to_beat = beat.clone();
    plan.add("long", &[], None, move |ctx| {
        let mut helper = Command::new(std::env::current_exe().unwrap());
        helper
            .args(["--exact", HELPER, "--ignored"])
            .env("MAILCAL_GATE_TEST_BEAT", &to_beat)
            .env("MAILCAL_GATE_TEST_PARENT", "1");
        if ctx.run(&mut helper) {
            Outcome::Pass
        } else {
            Outcome::Fail
        }
    });
    let beating = beat.clone();
    plan.add("fails", &[], None, move |_| {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !beating.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        Outcome::Fail
    });
    let (steps, _) = run(repo.root(), plan, false, &PLAIN);
    assert!(matches!(outcome(&steps, "fails"), Outcome::Fail));
    match outcome(&steps, "long") {
        Outcome::Skip(why) => assert_eq!(why, "stopped: \"fails\" failed"),
        other => panic!("{other:?}"),
    }
    let log = std::fs::read_to_string(repo.root().join("target/gate/00-long.log")).unwrap();
    assert!(log.contains("stopped: \"fails\" failed"), "{log}");
    assert!(beat.exists(), "the process under the step never started");
    let count = || std::fs::read_to_string(&beat).unwrap_or_default();
    let before = count();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(count(), before, "the process under the step still runs");
}

#[test]
fn a_job_runs_only_after_what_it_waits_for_has_passed() {
    let repo = Repo::new(&[]);
    let mut plan = Plan::default();
    let passes = plan.add("passes", &[], None, |_| Outcome::Pass);
    let fails = plan.add("fails", &[], None, |_| Outcome::Fail);
    plan.add("after the pass", &[passes], None, |_| Outcome::Pass);
    plan.add("after the failure", &[passes, fails], None, |_| {
        Outcome::Pass
    });
    let (steps, _) = run(repo.root(), plan, true, &PLAIN);
    assert!(matches!(outcome(&steps, "after the pass"), Outcome::Pass));
    match outcome(&steps, "after the failure") {
        Outcome::Skip(why) => assert!(why.contains("\"fails\""), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_jobs_holding_one_build_directory_never_run_together() {
    let repo = Repo::new(&[]);
    let inside = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let mut plan = Plan::default();
    for n in 0..4 {
        let (inside, most) = (Arc::clone(&inside), Arc::clone(&most));
        plan.add(format!("job {n}"), &[], Some("target/debug"), move |_| {
            let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(30));
            inside.fetch_sub(1, Ordering::SeqCst);
            Outcome::Pass
        });
    }
    let (steps, _) = run(repo.root(), plan, false, &PLAIN);
    assert!(steps.iter().all(|(_, o)| matches!(o, Outcome::Pass)));
    assert_eq!(most.load(Ordering::SeqCst), 1);
}

#[test]
fn jobs_without_a_shared_directory_overlap() {
    let repo = Repo::new(&[]);
    let inside = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let mut plan = Plan::default();
    for n in 0..3 {
        let (inside, most) = (Arc::clone(&inside), Arc::clone(&most));
        plan.add(format!("job {n}"), &[], None, move |_| {
            let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(200));
            inside.fetch_sub(1, Ordering::SeqCst);
            Outcome::Pass
        });
    }
    run(repo.root(), plan, false, &PLAIN);
    assert!(most.load(Ordering::SeqCst) > 1);
}

#[test]
fn what_a_command_prints_lands_in_its_jobs_log() {
    let repo = Repo::new(&[]);
    let mut plan = Plan::default();
    plan.add(
        "says hello",
        &[],
        None,
        commands(vec![Cmd::new("cargo").args(["--version"])]),
    );
    let (steps, _) = run(repo.root(), plan, false, &PLAIN);
    assert!(matches!(outcome(&steps, "says hello"), Outcome::Pass));
    let log = std::fs::read_to_string(repo.root().join("target/gate/00-says-hello.log")).unwrap();
    assert!(log.contains("$ cargo --version"), "{log}");
    assert!(log.contains("cargo "), "{log}");
}

#[test]
fn a_label_becomes_a_file_name() {
    assert_eq!(slug("tests (run)"), "tests-run");
    assert_eq!(
        slug("windows (regenerate C# bindings + l10n)"),
        "windows-regenerate-c-bindings-l10n"
    );
}

/// The gate as a process whose stdout is a pipe, running one step that leaves a process behind.
/// Not a test: the next one starts it.
#[test]
#[ignore = "a process the pipe-end test starts"]
fn gate_with_a_step_that_leaves_a_process_behind() {
    let Some(dir) = std::env::var_os("MAILCAL_GATE_TEST_DIR") else {
        return;
    };
    crate::own_stdio::keep_private();
    let dir = std::path::PathBuf::from(dir);
    let mut plan = Plan::default();
    plan.add("leaves one", &[], None, move |ctx| {
        let mut helper = Command::new(std::env::current_exe().unwrap());
        helper
            .args(["--exact", HELPER, "--ignored"])
            .env("MAILCAL_GATE_TEST_BEAT", dir.join("beat"))
            .env("MAILCAL_GATE_TEST_DETACH", dir.join("pid"));
        if ctx.run(&mut helper) {
            Outcome::Pass
        } else {
            Outcome::Fail
        }
    });
    let repo = Repo::new(&[]);
    run(repo.root(), plan, false, &PLAIN);
}

fn end_process(pid: &str) {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("taskkill", &["/F", "/PID"])
    } else {
        ("kill", &["-9"])
    };
    let _ = Command::new(program).args(args).arg(pid).output();
}

#[test]
fn a_process_a_step_leaves_behind_does_not_hold_the_gates_stdout_open() {
    let repo = Repo::new(&[]);
    let dir = repo.root().to_path_buf();
    let mut gate = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "gate_sched::tests::gate_with_a_step_that_leaves_a_process_behind",
            "--ignored",
        ])
        .env("MAILCAL_GATE_TEST_DIR", &dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut out = gate.stdout.take().unwrap();
    let (sent, eof) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = std::io::Read::read_to_end(&mut out, &mut Vec::new());
        let _ = sent.send(());
    });
    let status = gate.wait().unwrap();
    let closed = eof.recv_timeout(Duration::from_secs(5)).is_ok();
    if let Ok(pid) = std::fs::read_to_string(dir.join("pid")) {
        end_process(pid.trim());
    }
    assert!(status.success(), "{status}");
    assert!(
        closed,
        "the gate's stdout stayed open after the gate exited"
    );
}
