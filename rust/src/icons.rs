//! The strip's icons and their legend (icons.go).

use serde::Serialize;
use strip_protocol::{
    Note, STEP_APPLYING, STEP_COPYING, STEP_INSTALLING, STEP_READING, STEP_RELEASING,
    STEP_ROLLING_OUT, STEP_TAKING, took,
};

use crate::agents::{AGENT_ICONS, wait_icon};
use crate::ci::{
    CI_ICON, CI_IDLE_ICON, CI_OLDEST_ICON, CI_QUEUED_ICON, CI_READ_FAIL_ICON, CI_RUNNING_ICON,
    CI_WAITING_ICON,
};
use crate::followup::{FOLLOW_UP_CLOSED, FOLLOW_UP_SPAWNED, FOLLOW_UP_WAITING};
use crate::gostr;
use crate::review::REVIEW_ICON;
use crate::usage::{
    CALLS_ICON, CARRY_ICON, COMPACTED_ICON, CONTEXT_ICON, FIVE_HOUR_ICON, WEEK_ICON,
};

/// A PR state's icon where a PR is one of many (AGT-34), each one color emoji code point
/// with no variation selector (AGT-50). A state with none keeps its word.
pub(crate) const STATE_ICONS: [(&str, &str); 9] = [
    ("CI running", "\u{23F3}"),    // hourglass: CI running
    ("CI failed", "\u{274C}"),     // cross: CI failed
    ("conflict", "\u{1F4A5}"),     // collision: rebase onto its base
    ("draft", "\u{1F4DD}"),        // memo: a draft
    ("changes req.", "\u{1F527}"), // wrench: changes requested
    ("APPROVED", "\u{1F44D}"),     // thumbs up: approved
    ("awaiting", "\u{1F440}"),     // eyes: waiting on a reviewer
    ("merged", "\u{1F7E3}"),       // purple circle, as Forgejo and GitHub mark merged
    ("closed", "\u{1F6AB}"),       // no entry: closed without merging
];

pub(crate) fn state_icon_of(state: &str) -> Option<&'static str> {
    STATE_ICONS
        .iter()
        .find(|(s, _)| *s == state)
        .map(|(_, i)| *i)
}

/// A delivery step's icon, followed by what it acts on.
pub(crate) fn step_icon(step: &str) -> Option<&'static str> {
    Some(match step {
        s if s == STEP_COPYING => "\u{1F504}", // arrows: Forgejo copying a GitHub module
        s if s == STEP_TAKING => "\u{1F4E6}",  // package: a repo taking up a module's version
        s if s == STEP_RELEASING => "\u{1F516}", // bookmark: releasing a tag
        s if s == STEP_ROLLING_OUT => "\u{1F6A2}", // ship: on the cluster
        s if s == STEP_READING => "\u{1F6A2}", // ship: reading the cluster
        s if s == STEP_APPLYING => "\u{1F4BE}", // floppy disk: its applier applying it
        s if s == STEP_INSTALLING => "\u{1F4E5}", // inbox tray: at-update installing it here
        _ => return None,
    })
}

#[cfg(test)]
pub(crate) const STEPS: [&str; 7] = [
    STEP_COPYING,
    STEP_TAKING,
    STEP_RELEASING,
    STEP_ROLLING_OUT,
    STEP_READING,
    STEP_APPLYING,
    STEP_INSTALLING,
];

pub(crate) const DELIVERING_ICON: &str = "\u{1F69A}"; // truck: delivering, with no step to name
pub(crate) const USUALLY_ICON: &str = "\u{1F501}"; // repeat: how long the step usually takes
pub(crate) const LATE_ICON: &str = "\u{23F0}"; // alarm clock: the step is late
pub(crate) const OFFLINE_ICON: &str = "\u{1F4F4}"; // phone off: the owner can't hear Forgejo

/// A PR state as its icon, or its word when it has none.
pub fn state_icon(state: &str) -> String {
    state_icon_of(state).unwrap_or(state).to_string()
}

/// A PR state as its icon and its word, for the view that explains it.
pub fn state_named(state: &str) -> String {
    match state_icon_of(state) {
        Some(icon) => format!("{icon} {state}"),
        None => state.to_string(),
    }
}

/// What a delivering PR waits for, as the strip draws it: the step's icon, what it acts on
/// unless that is the PR's own repo, the limit it is late past once it is, and how long it
/// usually takes (AGT-83). A record from an owner that doesn't send the step keeps the words.
pub fn delivery_label(n: &Note) -> String {
    let Some(icon) = step_icon(&n.delivery_step) else {
        if n.delivery.is_empty() || n.delivery == "delivering" {
            return DELIVERING_ICON.to_string();
        }
        return format!("{DELIVERING_ICON} {}", n.delivery);
    };
    let mut label = icon.to_string();
    if !n.delivery_subject.is_empty() && n.delivery_subject != crate::strip::path_base(&n.repo) {
        label = format!("{label} {}", n.delivery_subject);
    }
    if n.delivery_late > 0 {
        label = format!("{label} {LATE_ICON} {}", took(n.delivery_late));
    }
    if n.delivery_usual > 0 {
        label = format!("{label} {USUALLY_ICON} {}", took(n.delivery_usual));
    }
    label
}

pub(crate) const WHO_ICON: &str = "\u{1F464}"; // bust: who the conversation is for
pub(crate) const PR_ICON: &str = "\u{1F500}"; // shuffle arrows: the PR in hand
pub(crate) const TICKET_ICON: &str = "\u{1F3AB}"; // ticket: the work package

/// One icon the strip draws, a word for it to be found by, and what it means.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LegendEntry {
    pub icon: String,
    pub name: String,
    pub meaning: String,
}

/// A part of the strip and the icons it draws.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LegendSection {
    pub name: String,
    pub icons: Vec<LegendEntry>,
}

fn e(icon: &str, name: &str, meaning: &str) -> LegendEntry {
    LegendEntry {
        icon: icon.into(),
        name: name.into(),
        meaning: meaning.into(),
    }
}

fn section(name: &str, icons: Vec<LegendEntry>) -> LegendSection {
    LegendSection {
        name: name.into(),
        icons,
    }
}

/// The PR states in the order a PR meets them, for the legend.
pub(crate) const STATE_ORDER: [&str; 9] = [
    "draft",
    "CI running",
    "CI failed",
    "conflict",
    "awaiting",
    "changes req.",
    "APPROVED",
    "merged",
    "closed",
];

/// Every icon the strip draws and what it means, by the part it is in.
pub fn legend() -> Vec<LegendSection> {
    let step = |s: &str| step_icon(s).unwrap_or_default();
    let mut pr = vec![e(PR_ICON, "pr", "the PR in hand; — when there is none")];
    for s in STATE_ORDER {
        let name = gostr::to_lower(&s.strip_suffix('.').unwrap_or(s).replace(' ', "-"));
        pr.push(e(
            state_icon_of(s).unwrap_or_default(),
            &name,
            &format!("PR state: {s}"),
        ));
    }
    pr.extend([
        e(DELIVERING_ICON, "delivering", "delivering, with no step to name"),
        e(step(STEP_COPYING), "copying", "delivering: Forgejo copying a GitHub module"),
        e(step(STEP_TAKING), "taking", "delivering: a repo taking up a module's version"),
        e(step(STEP_RELEASING), "releasing", "delivering: releasing"),
        e(step(STEP_ROLLING_OUT), "rolling-out", "delivering: rolling out on the cluster, or reading it"),
        e(step(STEP_APPLYING), "applying", "delivering: what runs it applying it (homesvc on the NAS, avatars/home)"),
        e(step(STEP_INSTALLING), "installing", "delivering: at-update installing it here"),
        e(LATE_ICON, "late", "the delivery step is late, past this limit: three times its usual time and at least 10m, or 30m with no usual time; strip-owner still follows it and wakes the session only if it fails"),
        e(USUALLY_ICON, "usually", "how long the delivery step usually takes"),
        e(OFFLINE_ICON, "offline", "the PR's state may be behind: the owner can't hear Forgejo"),
    ]);
    vec![
        section(
            "who",
            vec![e(
                WHO_ICON,
                "who",
                "who the conversation is for, after its theme when it has one",
            )],
        ),
        section(
            "plan",
            vec![
                e("◌", "planned", "a planned PR, not opened yet"),
                e("○", "opened", "a PR opened"),
                e("◔", "in-review", "a PR awaiting review, or approved"),
                e("●", "merged", "merged"),
                e("◑", "releasing", "merged, releasing or delivering"),
                e(
                    "◕",
                    "reaching",
                    "merged, reaching its last places: downstream, the cluster, its applier, the install",
                ),
                e(
                    "!",
                    "attention",
                    "a PR that needs someone: a conflict, changes requested, a problem",
                ),
                e(
                    "×",
                    "failed",
                    "a PR whose CI or release failed, or one closed",
                ),
                e(
                    "─",
                    "step",
                    "between the plan's steps; ( ) holds a step's PRs side by side",
                ),
            ],
        ),
        section("pr", pr),
        section(
            "work-package",
            vec![e(
                TICKET_ICON,
                "work-package",
                "the work package; — when there is none",
            )],
        ),
        section(
            "follow-ups",
            vec![
                e(
                    FOLLOW_UP_WAITING,
                    "waiting",
                    "a follow-up waiting for a session",
                ),
                e(
                    FOLLOW_UP_SPAWNED,
                    "started",
                    "a follow-up a session was started for",
                ),
                e(FOLLOW_UP_CLOSED, "closed", "a follow-up closed"),
            ],
        ),
        section(
            "reviews",
            vec![e(
                REVIEW_ICON,
                "reviews",
                "architecture reviews the agent asked for on its own proposals, how many; amber while one runs; a click opens what each said",
            )],
        ),
        section(
            "background",
            vec![
                e(
                    AGENT_ICONS[0],
                    "agent",
                    "a running agent; each one running has its own robot",
                ),
                e(
                    wait_icon("shell").unwrap_or_default(),
                    "shell",
                    "a background shell command",
                ),
                e(
                    wait_icon("monitor").unwrap_or_default(),
                    "monitor",
                    "a monitor",
                ),
            ],
        ),
        section(
            "usage",
            vec![
                e(
                    CONTEXT_ICON,
                    "context",
                    "the context claude holds, of its window; the conversation's cost follows; a click on the usage opens the account, how it bills and its limits",
                ),
                e(COMPACTED_ICON, "compacted", "times the context compacted"),
                e(
                    CALLS_ICON,
                    "calls",
                    "the latest message's calls to Claude and what each cost on average, at API prices",
                ),
                e(
                    CARRY_ICON,
                    "carrying-cost",
                    "what re-reading the conversation beyond a fresh session's start cost the latest message",
                ),
                e(
                    FIVE_HOUR_ICON,
                    "5h-limit",
                    "the account's 5-hour limit, how much is used and when it starts again; ∞ when the account has none",
                ),
                e(
                    WEEK_ICON,
                    "weekly-limit",
                    "the account's weekly limit, how much is used and when it starts again",
                ),
            ],
        ),
        section(
            "ci",
            vec![
                e(
                    CI_ICON,
                    "ci",
                    "Forgejo's CI, the same on every strip; a click opens its jobs and merge-queue's line",
                ),
                e(CI_RUNNING_ICON, "running", "CI jobs running"),
                e(
                    CI_WAITING_ICON,
                    "waiting",
                    "CI jobs waiting for a runner; amber once the oldest has waited over 10 minutes",
                ),
                e(
                    CI_OLDEST_ICON,
                    "oldest",
                    "how long the oldest waiting job has waited",
                ),
                e(CI_QUEUED_ICON, "queued", "PRs in merge-queue's line"),
                e(
                    CI_IDLE_ICON,
                    "idle",
                    "nothing running, waiting or queued when CI was last read",
                ),
                e(
                    CI_READ_FAIL_ICON,
                    "read-failed",
                    "CI can't be read now; how long ago it last was",
                ),
            ],
        ),
        section(
            "side-panel",
            vec![e(
                "›",
                "side-panel",
                "opens the side panel; +N is how many PRs and work packages it holds",
            )],
        ),
    ]
}
