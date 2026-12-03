//! The strip's CI part (AGT-43): how much of Forgejo's CI runs and waits, and how many PRs
//! wait in merge-queue's line, the same on every conversation's strip (ci.go).

use gotime::Duration;
use strip_protocol::{CIJob, CILoad};

use crate::icons::OFFLINE_ICON;
use crate::{clock, gostr};

/// The strip's range for the CI part, which opens its view.
pub const CI_RANGE: &str = "ci";

const MINUTE: i64 = 60_000_000_000;

/// How long the oldest job may wait for a runner before the waiting count turns amber and
/// says how long.
pub const LONG_WAIT: Duration = Duration(10 * MINUTE);

pub(crate) const CI_LONG_COLOUR: &str = "#FFAD66";
pub(crate) const CI_DIM_COLOUR: &str = "#8A9199";

pub(crate) const CI_ICON: &str = "\u{1F9EA}"; // test tube: Forgejo's CI
pub(crate) const CI_RUNNING_ICON: &str = "\u{1F3C3}"; // runner: jobs running
pub(crate) const CI_WAITING_ICON: &str = "\u{1F68F}"; // bus stop: jobs waiting for a runner
pub(crate) const CI_OLDEST_ICON: &str = "\u{1F474}"; // old man: the longest wait
pub(crate) const CI_QUEUED_ICON: &str = "\u{1F6A6}"; // traffic light: PRs in merge-queue's line
pub(crate) const CI_IDLE_ICON: &str = "\u{1F4A4}"; // zzz: nothing running, waiting or queued
pub(crate) const CI_READ_FAIL_ICON: &str = "\u{2753}"; // question mark: the last read failed

/// The CI part's running count as the side panel's view heads it.
pub fn ci_running(n: i64) -> String {
    format!("{CI_RUNNING_ICON} {n} running")
}

/// The CI part's waiting count as the side panel's view heads it.
pub fn ci_waiting(n: i64) -> String {
    format!("{CI_WAITING_ICON} {n} waiting")
}

/// The merge queue's heading in the side panel's view.
pub fn ci_queued() -> String {
    format!("{CI_QUEUED_ICON} Merge queue")
}

/// The strip's CI part from the newest reading at now: the CI icon, then the jobs running,
/// the jobs waiting and the PRs queued to merge, each its icon and count, with the waiting
/// count amber and its oldest wait once that is past LONG_WAIT. Nothing when no reading is
/// held, or nothing runs, waits or is queued. A failed last read is what it last knew, dim,
/// with how long ago that was; offline, it is dim with the PR part's offline icon. The part
/// is its own range, CI_RANGE.
pub fn ci_line(l: Option<&CILoad>, now: &jiff::Zoned, offline: bool) -> String {
    let mut line = ci_text(l, now, offline);
    if line.is_empty() {
        return String::new();
    }
    if offline && !line.starts_with(&format!("#[fg={CI_DIM_COLOUR}]")) {
        line = format!("#[fg={CI_DIM_COLOUR}]{line} {OFFLINE_ICON}#[fg=default]");
    }
    format!("#[range=user|{CI_RANGE}]{line}#[norange]")
}

fn ci_text(l: Option<&CILoad>, now: &jiff::Zoned, offline: bool) -> String {
    let Some(l) = l else {
        return String::new();
    };
    let now = clock::instant(now);
    let failed = l.failed > 0 || offline;
    if l.failed > 0 && l.observed == 0 {
        return format!("#[fg={CI_DIM_COLOUR}]{CI_ICON} {CI_READ_FAIL_ICON}#[fg=default]");
    }
    let (running, waiting) = l.count();
    let mut parts = Vec::new();
    if running > 0 {
        parts.push(format!("{CI_RUNNING_ICON} {running}"));
    }
    if waiting > 0 {
        let mut text = format!("{CI_WAITING_ICON} {waiting}");
        let oldest = l.oldest_wait();
        if !failed && oldest > 0 {
            let waited = now.sub(&clock::unix(oldest));
            if waited.0 > LONG_WAIT.0 {
                text = format!(
                    "#[fg={CI_LONG_COLOUR}]{text} {CI_OLDEST_ICON} {}#[fg=default]",
                    span(waited)
                );
            }
        }
        parts.push(text);
    }
    if !l.queue.is_empty() {
        parts.push(format!("{CI_QUEUED_ICON} {}", l.queue.len()));
    }
    if parts.is_empty() {
        if l.failed == 0 {
            return String::new();
        }
        parts.push(CI_IDLE_ICON.to_string());
    }
    let line = format!("{CI_ICON} {}", parts.join(" · "));
    if l.failed > 0 {
        let ago = span(now.sub(&clock::unix(l.observed)));
        return format!("#[fg={CI_DIM_COLOUR}]{line} · {CI_READ_FAIL_ICON} {ago}#[fg=default]");
    }
    line
}

/// A wait as the strip says it: minutes, then hours and minutes.
pub fn span(d: Duration) -> String {
    let m = d.0 / MINUTE;
    if m < 60 {
        return format!("{}m", m.max(0));
    }
    if m % 60 == 0 {
        return format!("{}h", m / 60);
    }
    format!("{}h {}m", m / 60, m % 60)
}

/// Which runners a job waits for or runs on, by the labels it runs on.
pub fn platform(j: &CIJob) -> String {
    strip_protocol::platform_of(&j.runs_on)
}

/// A platform's jobs, running first, then the longest waiting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CIGroup {
    pub platform: String,
    pub running: i64,
    pub waiting: i64,
    pub jobs: Vec<CIJob>,
}

/// The reading's jobs by platform: Linux, then Windows, then any other.
pub fn groups(l: &CILoad) -> Vec<CIGroup> {
    let mut groups: Vec<CIGroup> = Vec::new();
    for j in &l.jobs {
        let p = platform(j);
        let i = match groups.iter().position(|g| g.platform == p) {
            Some(i) => i,
            None => {
                groups.push(CIGroup {
                    platform: p,
                    ..CIGroup::default()
                });
                groups.len() - 1
            }
        };
        let g = &mut groups[i];
        g.jobs.push(j.clone());
        if j.status == "running" {
            g.running += 1;
        } else {
            g.waiting += 1;
        }
    }
    let rank = |p: &str| match p {
        "Linux" => 0,
        "Windows" => 1,
        _ => 2,
    };
    gostr::sort_stable(&mut groups, |a, b| {
        rank(&a.platform) - rank(&b.platform) < 0
    });
    for g in &mut groups {
        gostr::sort_stable(&mut g.jobs, |a, b| {
            if a.status != b.status {
                return a.status == "running";
            }
            a.seen < b.seen
        });
    }
    groups
}
