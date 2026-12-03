//! tips_test.go.

use std::collections::BTreeMap;

use jiff::tz::{Offset, TimeZone};
use jiff::{Zoned, civil};
use strip_protocol::{
    CHECK_FAILED, CHECK_PASSED, CHECK_RUNNING, CIJob, CILoad, Check, Note, QueuedPR,
};

use crate::{
    Account, Balance, Focus, FollowUp, Limits, MessageSpend, Model, Plan, Review, State, TIP_LINES,
    TIP_WIDTH, Ticket, Usage, Window, balance_tip, ci_tip, pr_tip_lines, tip,
};

/// The moment the sample strip is read at, in a zone of its own so the tips' clock times
/// don't hang on the PC's.
fn tip_now() -> Zoned {
    let pst = TimeZone::fixed(Offset::from_seconds(-8 * 3600).unwrap());
    civil::date(2026, 12, 3)
        .at(14, 30, 0, 0)
        .to_zoned(pst)
        .unwrap()
}

fn unix(z: &Zoned, minutes: i64) -> i64 {
    z.timestamp().as_second() + minutes * 60
}

fn at(z: &Zoned, minutes: i64) -> gotime::Time {
    gotime::Time::unix(unix(z, minutes), 0)
}

/// A conversation with a plan of two steps, the first's PR in hand with CI running, a
/// follow-up a session was started for, a finished review, usage on the subscription and CI
/// busy.
fn sample_strip(now: &Zoned) -> Model {
    let check = |name: &str, state: &str| Check {
        name: name.into(),
        state: state.into(),
        ..Check::default()
    };
    let pr = Note {
        host: "forgejo.romaine.life".into(),
        repo: "romaine-life/strip".into(),
        number: 42,
        url: "https://forgejo.romaine.life/romaine-life/strip/pulls/42".into(),
        title: "Strip tooltips: the tip text for each part of the strip".into(),
        state: "CI running".into(),
        updated: unix(now, 0),
        checks: vec![
            check("build", CHECK_PASSED),
            check("test", CHECK_RUNNING),
            check("lint", CHECK_PASSED),
        ],
        ..Note::default()
    };
    let mut ticket = Ticket {
        id: "ATC-271".into(),
        key: "ATC-271".into(),
        title: "Hovering any part of the strip shows a tooltip, and a click keeps it".into(),
        ..Ticket::default()
    };
    ticket.info.status = "In progress".into();
    ticket.info.project = "at-claude".into();
    Model {
        prs: vec![pr.clone()],
        all: vec![pr],
        state: State {
            focus: Focus {
                person: "nelson".into(),
                team: "strip tooltips".into(),
                ticket: "ATC-271".into(),
            },
            tickets: vec![ticket],
            plan: Some(Plan {
                steps: Some(vec![vec!["strip".into()], vec!["strip-owner".into()]]),
                before: Vec::new(),
            }),
            follow_ups: vec![FollowUp {
                id: "900".into(),
                key: "STR-3".into(),
                title: "The Rust crate's strip has no tooltips yet".into(),
                status: "New".into(),
                spawned: unix(now, -40),
                name: "strip-tips-rust".into(),
                repo: "strip".into(),
                ..FollowUp::default()
            }],
            reviews: vec![Review {
                id: "r1".into(),
                started: unix(now, -60),
                ended: unix(now, -50),
                proposal: "Tips travel in WindowStrip, keyed by range name\nmore".into(),
                answer: "Fits\n\nThe strip's composer is where...".into(),
                ..Review::default()
            }],
            usage: Some(Usage {
                context_tokens: 105_000,
                context_window: 200_000,
                compactions: 1,
                cost_usd: 3.21,
                observed: unix(now, 0),
                message: Some(MessageSpend {
                    usd: 0.5,
                    calls: 12,
                    per_call_usd: 0.041,
                    carrying_usd: 0.02,
                }),
                account: Some(Account {
                    email: "nelson@example.com".into(),
                    subscription_type: "max".into(),
                    ..Account::default()
                }),
                ..Usage::default()
            }),
            ..State::default()
        },
        limits: Some(Limits {
            five_hour: Some(Window {
                utilization: 42.0,
                resets_at: at(now, 150),
            }),
            seven_day: Some(Window {
                utilization: 63.4,
                resets_at: at(now, 3 * 24 * 60 - 5 * 60),
            }),
        }),
        ci: Some(CILoad {
            observed: unix(now, 0),
            jobs: vec![
                CIJob {
                    repo: "romaine-life/strip".into(),
                    name: "test".into(),
                    status: "running".into(),
                    runs_on: vec!["ubuntu-latest".into()],
                    ..CIJob::default()
                },
                CIJob {
                    repo: "romaine-life/at-claude".into(),
                    name: "build".into(),
                    status: "waiting".into(),
                    runs_on: vec!["windows".into()],
                    seen: unix(now, -12),
                    ..CIJob::default()
                },
            ],
            queue: vec![QueuedPR {
                repo: "romaine-life/pr".into(),
                number: 7,
                title: "x".into(),
                url: "u".into(),
                ..QueuedPR::default()
            }],
            ..CILoad::default()
        }),
        ..Model::default()
    }
}

/// Each part's tip says what it is and its detail, and none says what a click does.
#[test]
fn tips_of_a_sample_strip() {
    let now = tip_now();
    let want: BTreeMap<String, String> = [
        ("who", "The conversation is for nelson\nTheme: strip tooltips"),
        ("ticket", "Work package ATC-271 · In progress\nHovering any part of the strip shows a tooltip, and a click\nkeeps it\nProject: at-claude"),
        ("pr", "strip #42 · CI running\nStrip tooltips: the tip text for each part of the strip\nCI: 1 running, 2 passed\nRunning: test"),
        ("slot0", "Plan step 1 of 2\nstrip #42 · CI running\nStrip tooltips: the tip text for each part of the strip\nCI: 1 running, 2 passed\nRunning: test"),
        ("slot1", "Plan step 2 of 2 · strip-owner\nPlanned, not opened yet"),
        ("followup0", "Follow-up STR-3 · New\nThe Rust crate's strip has no tooltips yet\nSession strip-tips-rust started 1:50pm\nRepo: strip"),
        ("reviews", "1 architecture review asked for\nLatest: Fits\nOn: Tips travel in WindowStrip, keyed by range name"),
        ("usage", "Context: 105k of 200k tokens, compacted 1 time\nThe conversation has cost $3.21\nLatest message: 12 calls at 4.1¢ each, +2.0¢ carrying\n5-hour limit: 42% used, resets 5pm\nWeekly limit: 63% used, resets Sun 9:30am\nSigned in as nelson@example.com · max"),
        ("ci", "Forgejo CI: 1 running, 1 waiting\nLinux · running · strip test\nWindows · waiting since 2:18pm · at-claude build\nMerge queue: pr #7"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let got = sample_strip(&now).tips(false, &now);
    assert_eq!(got, want);
    for (k, t) in &got {
        let lines: Vec<&str> = t.split('\n').collect();
        assert!(lines.len() <= TIP_LINES, "{k} has {} lines", lines.len());
        for l in lines {
            assert!(
                l.chars().count() <= TIP_WIDTH && !l.contains("#["),
                "{k}: {l:?}"
            );
        }
    }
    let m = sample_strip(&now);
    let (pr, ticket) = m.links();
    let w = m.parts(false).for_window(&pr, &ticket);
    assert!(
        w.tips["pr"].starts_with("strip #42 · CI running\n"),
        "{:?}",
        w.tips
    );
}

/// A tip is at most TIP_LINES lines of TIP_WIDTH, each cleaned and its spaces run together,
/// with empty lines left out.
#[test]
fn tip_bounds() {
    assert_eq!(
        tip(&["a\x1b[1m  b", "", "1", "2", "3", "4", "5", "6"]),
        "a [1m b\n1\n2\n3\n4\n5"
    );
    assert_eq!(tip(&["x".repeat(70)]), format!("{}…", "x".repeat(59)));
}

/// A PR's tip names what stops it, its delivery, its failed checks and its place in line,
/// and says when its state may be behind.
#[test]
fn pr_tip_lines_say_what_stops_it() {
    let check = |name: &str, state: &str| Check {
        name: name.into(),
        state: state.into(),
        ..Check::default()
    };
    let failed = Note {
        host: "f".into(),
        repo: "o/r".into(),
        number: 3,
        title: "t".into(),
        state: "CI failed".into(),
        queue: "2nd in line, behind #41".into(),
        checks: vec![
            check("lint", CHECK_FAILED),
            check("test", CHECK_FAILED),
            check("build", CHECK_PASSED),
        ],
        ..Note::default()
    };
    assert_eq!(
        tip(&pr_tip_lines(&failed, true)),
        "r #3 · CI failed · may be behind\nt\nCI: 2 failed, 1 passed\nFailed: lint, test\nMerge queue: 2nd in line, behind #41"
    );
    let delivering = Note {
        host: "f".into(),
        repo: "o/r".into(),
        number: 3,
        title: "t".into(),
        state: "merged".into(),
        delivery: "releasing at-tmux".into(),
        delivery_late: 1800,
        delivery_usual: 240,
        problem: "the release's install failed".into(),
        ..Note::default()
    };
    assert_eq!(
        tip(&pr_tip_lines(&delivering, true)),
        "r #3 · merged, delivering\nt\nProblem: the release's install failed\nDelivering: releasing at-tmux · late, past 30m · usually 4m"
    );
}

/// The balance tip says the amount and whether it reloads, why the newest read failed, and
/// when there is nothing to show, why.
#[test]
fn balance_tip_says_the_amount_or_why_not() {
    let b = |observed: i64, cents: i64, signed_out: bool, failed: &str| Balance {
        observed,
        cents,
        signed_out,
        failed: failed.into(),
        ..Balance::default()
    };
    assert_eq!(balance_tip(None), "API key balance: not read yet");
    assert_eq!(
        balance_tip(Some(&b(0, 0, true, ""))),
        "API key balance: the Console sign-in is gone"
    );
    assert_eq!(
        balance_tip(Some(&b(1, 250, true, ""))),
        "API key balance: the Console sign-in is gone\nLast read: $2.50"
    );
    assert_eq!(
        balance_tip(Some(&b(1, 500, false, "the page timed out"))),
        "API key balance: $5.00\nAuto-reload is off\nThe newest read failed: the page timed out"
    );
}

/// The CI tip lists as many jobs as fit and how many more there are, and says when the
/// reading may be behind.
#[test]
fn ci_tip_lists_what_fits() {
    let now = tip_now();
    let mut l = CILoad {
        observed: unix(&now, -5),
        failed: unix(&now, 0),
        error: "Forgejo answered 502".into(),
        ..CILoad::default()
    };
    for name in ["a", "b", "c", "d", "e", "f"] {
        l.jobs.push(CIJob {
            repo: "o/r".into(),
            name: name.into(),
            status: "running".into(),
            runs_on: vec!["ubuntu-latest".into()],
            ..CIJob::default()
        });
    }
    assert_eq!(
        ci_tip(Some(&l), &now, false),
        "Forgejo CI: 6 running, 0 waiting\nLinux · running · r a\nLinux · running · r b\nLinux · running · r c\nand 3 more\nAs of 5m ago; the read since failed: Forgejo answered 502"
    );
    let idle = CILoad {
        observed: unix(&now, 0),
        queue: vec![QueuedPR {
            repo: "o/r".into(),
            number: 1,
            ..QueuedPR::default()
        }],
        ..CILoad::default()
    };
    assert_eq!(
        ci_tip(Some(&idle), &now, true),
        "Forgejo CI: nothing running or waiting\nMerge queue: r #1\nMay be behind: strip-owner can't hear Forgejo"
    );
}

/// With no PR in hand and no work package, the tips say so.
#[test]
fn tips_with_nothing_in_hand() {
    let now = tip_now();
    let m = Model::default();
    let tips = m.tips(false, &now);
    assert_eq!(tips.len(), 3, "{tips:?}");
    assert_eq!(tips["pr"], "No PR in hand");
    assert_eq!(tips["ticket"], "No work package");
}
