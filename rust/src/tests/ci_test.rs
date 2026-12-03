//! ci_test.go.

use strip_protocol::{CIJob, CILoad, QueuedPR};

use super::at;
use crate::ci::*;
use crate::icons::OFFLINE_ICON;

const MIN: i64 = 60;

fn ci_at(now: i64, waited: i64) -> CILoad {
    let job = |id: i64, status: &str, seen: i64| CIJob {
        id,
        status: status.into(),
        seen,
        ..CIJob::default()
    };
    CILoad {
        observed: now,
        jobs: vec![
            job(1, "running", 0),
            job(2, "running", 0),
            job(3, "running", 0),
            job(4, "running", 0),
            job(5, "waiting", now - waited),
            job(6, "waiting", now - MIN),
        ],
        queue: vec![
            QueuedPR {
                repo: "o/a".into(),
                number: 1,
                ..QueuedPR::default()
            },
            QueuedPR {
                repo: "o/b".into(),
                number: 2,
                ..QueuedPR::default()
            },
            QueuedPR {
                repo: "o/b".into(),
                number: 3,
                ..QueuedPR::default()
            },
        ],
        ..CILoad::default()
    }
}

#[test]
fn the_ci_line_says_what_runs_waits_and_is_queued() {
    let now = 100000;
    let got = ci_line(Some(&ci_at(now, 2 * MIN)), &at(now), false);
    let want = format!(
        "#[range=user|ci]{CI_ICON} {CI_RUNNING_ICON} 4 · {CI_WAITING_ICON} 2 · {CI_QUEUED_ICON} 3#[norange]"
    );
    assert_eq!(got, want);
}

#[test]
fn a_long_wait_turns_the_waiting_count_amber_with_its_age() {
    let now = 100000;
    let got = ci_line(
        Some(&ci_at(now, LONG_WAIT.0 / 1_000_000_000)),
        &at(now),
        false,
    );
    assert!(
        !got.contains(CI_LONG_COLOUR),
        "a wait of exactly LONG_WAIT is already amber: {got}"
    );
    let got = ci_line(Some(&ci_at(now, 25 * MIN)), &at(now), false);
    assert!(
        got.contains(&format!(
            "#[fg={CI_LONG_COLOUR}]{CI_WAITING_ICON} 2 {CI_OLDEST_ICON} 25m#[fg=default]"
        )),
        "a 25-minute wait: {got}"
    );
    let got = ci_line(Some(&ci_at(now, 95 * MIN)), &at(now), false);
    assert!(
        got.contains(&format!("{CI_OLDEST_ICON} 1h 35m")),
        "a wait over an hour: {got}"
    );
}

#[test]
fn nothing_running_waiting_or_queued_shows_nothing() {
    let now = 100000;
    assert_eq!(
        ci_line(
            Some(&CILoad {
                observed: now,
                ..CILoad::default()
            }),
            &at(now),
            false
        ),
        ""
    );
    assert_eq!(ci_line(None, &at(now), false), "");
}

#[test]
fn a_failing_read_draws_what_was_known_dim_with_its_age() {
    let now = 100000;
    let mut l = ci_at(now - 12 * MIN, 25 * MIN);
    l.failed = now - 11 * MIN;
    l.error = "Forgejo isn't answering".into();
    let got = ci_line(Some(&l), &at(now), false);
    let want = format!(
        "#[range=user|ci]#[fg={CI_DIM_COLOUR}]{CI_ICON} {CI_RUNNING_ICON} 4 · {CI_WAITING_ICON} 2 · {CI_QUEUED_ICON} 3 · {CI_READ_FAIL_ICON} 12m"
    );
    assert!(got.starts_with(&want), "a failing read: {got}");
    assert!(
        !got.contains(CI_LONG_COLOUR),
        "a stale reading's wait is amber: {got}"
    );
    let idle = CILoad {
        observed: now - 3 * MIN,
        failed: now,
        ..CILoad::default()
    };
    let got = ci_line(Some(&idle), &at(now), false);
    assert!(
        got.contains(&format!(
            "{CI_ICON} {CI_IDLE_ICON} · {CI_READ_FAIL_ICON} 3m"
        )),
        "a failing read after an idle one: {got}"
    );
    let never = CILoad {
        failed: now,
        error: "no sign-in".into(),
        ..CILoad::default()
    };
    let got = ci_line(Some(&never), &at(now), false);
    assert!(
        got.contains(&format!("{CI_ICON} {CI_READ_FAIL_ICON}")),
        "never read: {got}"
    );
}

#[test]
fn jobs_group_by_the_runners_they_need() {
    let job = |id: i64, status: &str, runs_on: &[&str], seen: i64| CIJob {
        id,
        status: status.into(),
        runs_on: runs_on.iter().map(|s| s.to_string()).collect(),
        seen,
        ..CIJob::default()
    };
    let l = CILoad {
        jobs: vec![
            job(1, "waiting", &["windows-latest"], 50),
            job(2, "waiting", &["ubuntu-latest"], 30),
            job(3, "running", &["linux", "nas"], 0),
            job(4, "waiting", &["ubuntu-latest"], 10),
            job(5, "running", &["windows"], 0),
            job(6, "waiting", &["gpu"], 5),
        ],
        ..CILoad::default()
    };
    let gs = groups(&l);
    let got: Vec<String> = gs
        .iter()
        .map(|g| {
            format!(
                "{}:{}",
                g.platform,
                g.jobs.iter().map(|j| j.id.to_string()).collect::<String>()
            )
        })
        .collect();
    assert_eq!(got.join(" "), "Linux:342 Windows:51 gpu:6");
    assert!(
        gs[0].running == 1 && gs[0].waiting == 2,
        "Linux counts: {:?}",
        gs[0]
    );
}

#[test]
fn unheard_ci_is_dim_with_the_offline_icon_and_never_amber() {
    let now = 100000;
    let got = ci_line(Some(&ci_at(now, 25 * MIN)), &at(now), true);
    let want = format!(
        "#[range=user|ci]#[fg={CI_DIM_COLOUR}]{CI_ICON} {CI_RUNNING_ICON} 4 · {CI_WAITING_ICON} 2 · {CI_QUEUED_ICON} 3 {OFFLINE_ICON}"
    );
    assert!(got.starts_with(&want), "offline: {got}");
    assert!(
        !got.contains(CI_LONG_COLOUR),
        "an unheard wait is amber: {got}"
    );
    assert_eq!(
        ci_line(
            Some(&CILoad {
                observed: now,
                ..CILoad::default()
            }),
            &at(now),
            true
        ),
        ""
    );
}
