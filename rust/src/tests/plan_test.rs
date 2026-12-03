//! plan_test.go.

use strip_protocol::{
    CHECK_FAILED, CHECK_PASSED, CHECK_RUNNING, Note, STAGE_APPLY, STAGE_CLUSTER, STAGE_DOWNSTREAM,
    STAGE_INSTALL, STAGE_RELEASE,
};

use super::{conversation, use_records};
use crate::icons::{PR_ICON, TICKET_ICON};
use crate::plan::{PLAN_ATTENTION, PLAN_FAILED, PLAN_LINK};
use crate::{
    Focus, Model, Plan, State, Ticket, mark, parse_plan, parse_slot_range, plan_text, slot_range,
};

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn plan_arguments_are_steps_of_repos() {
    let steps = parse_plan(&args(&[
        "agent-tools",
        "at-tmux+romaine-life/shell-config-profile-home",
        "at-tmux",
    ]))
    .unwrap();
    assert_eq!(
        steps,
        vec![
            args(&["agent-tools"]),
            args(&["at-tmux", "romaine-life/shell-config-profile-home"]),
            args(&["at-tmux"])
        ]
    );
    assert_eq!(
        plan_text(&steps),
        "agent-tools → (at-tmux + romaine-life/shell-config-profile-home) → at-tmux"
    );
    for bad in ["", "a+", "a b", "#1", "a/b/c"] {
        assert!(parse_plan(&args(&[bad])).is_err(), "accepted {bad:?}");
    }
}

fn pr(repo: &str, number: i64, state: &str, opened: i64) -> Note {
    Note {
        repo: repo.into(),
        number,
        state: state.into(),
        url: format!("https://x/{repo}/{number}"),
        opened,
        updated: opened,
        ..Note::default()
    }
}

/// A plan's slots as "repo#n", "repo" for one not opened.
fn slot_names(m: &Model) -> String {
    m.slots()
        .iter()
        .map(|step| {
            step.iter()
                .map(|s| match &s.pr {
                    None => s.repo.clone(),
                    Some(p) => format!("{}#{}", p.repo, p.number),
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn plan(steps: &[&[&str]], before: Vec<String>) -> Option<Plan> {
    Some(Plan {
        steps: Some(steps.iter().map(|s| args(s)).collect()),
        before,
    })
}

#[test]
fn prs_fill_their_repos_slots_in_the_order_opened() {
    let earlier = pr("o/at-tmux", 1, "merged", 10);
    let prs = vec![
        pr("o/at-tmux", 6, "CI running", 300),
        pr("o/agent-tools", 3, "merged", 100),
        pr("o/other", 9, "awaiting", 400),
        pr("o/at-tmux", 5, "awaiting", 200),
        earlier.clone(),
    ];
    let mut m = Model {
        all: prs.clone(),
        prs: prs.clone(),
        state: State {
            plan: plan(
                &[
                    &["agent-tools"],
                    &["at-tmux", "shell-config-profile-home"],
                    &["at-tmux"],
                ],
                vec![earlier.key()],
            ),
            ..State::default()
        },
        ..Model::default()
    };
    assert_eq!(
        slot_names(&m),
        "o/agent-tools#3 | o/at-tmux#5 shell-config-profile-home | o/at-tmux#6 | o/other#9"
    );
    // A PR dismissed from the strip still holds its slot, but doesn't join the end.
    m.cleared = [(prs[1].url.clone(), 1000), (prs[2].url.clone(), 1000)].into();
    assert_eq!(
        slot_names(&m),
        "o/agent-tools#3 | o/at-tmux#5 shell-config-profile-home | o/at-tmux#6"
    );
}

#[test]
fn with_no_plan_each_pr_is_a_step() {
    let prs = vec![pr("o/b", 2, "CI running", 20), pr("o/a", 1, "merged", 10)];
    let m = Model {
        all: prs.clone(),
        prs,
        ..Model::default()
    };
    assert_eq!(slot_names(&m), "o/a#1 | o/b#2");
    assert_eq!(
        Model::default().plan_line(),
        "",
        "a conversation with no PRs and no plan drew a plan line"
    );
}

#[test]
fn a_mark_fills_as_the_pr_goes_and_says_when_it_needs_someone() {
    let n = |state: &str| Note {
        state: state.into(),
        ..Note::default()
    };
    let merged = |delivery: &str, stage: &str| Note {
        delivery: delivery.into(),
        delivery_stage: stage.into(),
        ..n("merged")
    };
    for (note, glyph, colour) in [
        (n("draft"), "○", "default"),
        (n("CI running"), "○", "default"),
        (n("awaiting"), "◔", "default"),
        (n("APPROVED"), "◔", "default"),
        (merged("releasing at-tmux", STAGE_RELEASE), "◑", "default"),
        (merged("delivering", ""), "◑", "default"),
        (
            Note {
                release: CHECK_RUNNING.into(),
                ..n("merged")
            },
            "◑",
            "default",
        ),
        (
            merged("at-home-tools taking agent-tools v1", STAGE_DOWNSTREAM),
            "◕",
            "default",
        ),
        (merged("installing tmux v1", STAGE_INSTALL), "◕", "default"),
        (
            merged("web rolling out on the cluster", STAGE_CLUSTER),
            "◕",
            "default",
        ),
        (
            merged("homesvc/nas applying nas-backup", STAGE_APPLY),
            "◕",
            "default",
        ),
        (n("merged"), "●", "default"),
        (
            Note {
                release: CHECK_PASSED.into(),
                ..n("merged")
            },
            "●",
            "default",
        ),
        (n("CI failed"), "×", PLAN_FAILED),
        (
            Note {
                release: CHECK_FAILED.into(),
                ..n("merged")
            },
            "×",
            PLAN_FAILED,
        ),
        (
            Note {
                release: CHECK_FAILED.into(),
                delivered: true,
                ..n("merged")
            },
            "●",
            "default",
        ),
        (n("conflict"), "!", PLAN_ATTENTION),
        (n("changes req."), "!", PLAN_ATTENTION),
        (
            Note {
                problem: "Forgejo refused the merge".into(),
                ..n("awaiting")
            },
            "!",
            PLAN_ATTENTION,
        ),
        (
            Note {
                problem: "its release failed".into(),
                ..merged("releasing at-tmux", "")
            },
            "!",
            PLAN_ATTENTION,
        ),
        (n("closed"), "×", PLAN_LINK),
    ] {
        assert_eq!(mark(&note), (glyph, colour), "{note:?}");
    }
}

#[test]
fn the_plan_line_underlines_the_pr_in_hand() {
    let done = pr("o/a", 1, "merged", 10);
    let mut failed = pr("o/b", 2, "CI failed", 20);
    failed.updated = 50;
    let m = Model {
        all: vec![done.clone(), failed.clone()],
        prs: vec![failed, done],
        state: State {
            plan: plan(&[&["a"], &["b", "c"], &["d"]], vec![]),
            ..State::default()
        },
        ..Model::default()
    };
    let want = "#[range=user|slot0,fg=default]●#[range=user|pr]#[fg=#8A9199]─#[fg=#8A9199]("
        .to_string()
        + "#[range=user|slot1,fg=#F07178]#[underscore]×#[nounderscore]#[range=user|pr] "
        + "#[range=user|slot2,fg=#5C6773]◌#[range=user|pr]#[fg=#8A9199])#[fg=#8A9199]─"
        + "#[range=user|slot3,fg=#5C6773]◌#[range=user|pr]#[fg=default]";
    assert_eq!(m.plan_line(), want);
    assert_eq!(m.parts(false).plan, want);
}

#[test]
fn the_work_package_shows_by_its_id_alone() {
    let ticket = Ticket {
        id: "1".into(),
        key: "TMUX-170".into(),
        title: "Strip plan".into(),
        ..Ticket::default()
    };
    let m = Model {
        state: State {
            focus: Focus {
                ticket: "TMUX-170".into(),
                ..Focus::default()
            },
            tickets: vec![ticket],
            ..State::default()
        },
        ..Model::default()
    };
    assert_eq!(m.parts(false).ticket, format!("{TICKET_ICON} TMUX-170"));
}

#[test]
fn setting_a_plan_keeps_its_work_and_leaves_earlier_work_out() {
    let r = use_records();
    let note = |mut n: Note| {
        n.session = "plan".into();
        r.store.note(n).unwrap();
    };
    note(pr("o/a", 1, "merged", 10)); // earlier work, finished
    note(pr("o/a", 2, "CI running", 20)); // still open: part of this work
    let (s, _t) = conversation("plan", "claude");
    s.set_plan(&[args(&["a"]), args(&["b"])]).unwrap();
    let m = s.load();
    assert_eq!(slot_names(&m), "o/a#2 | b");
    assert!(
        m.history[0].text.starts_with("Plan: a → b"),
        "{:?}",
        m.history[0]
    );
    // Growing the plan under way keeps what it had left out.
    note(pr("o/b", 3, "CI running", 30));
    s.set_plan(&[args(&["a"]), args(&["b"]), args(&["c"])])
        .unwrap();
    assert_eq!(slot_names(&s.load()), "o/a#2 | o/b#3 | c");
    // A plan whose every PR finished gives way to a new one with none of them.
    note(pr("o/a", 2, "merged", 20));
    note(pr("o/b", 3, "merged", 30));
    note(pr("o/c", 4, "closed", 40));
    s.set_plan(&[args(&["a"])]).unwrap();
    let m = s.load();
    assert!(
        slot_names(&m) == "a"
            && m.plan
                .as_ref()
                .unwrap()
                .before
                .contains(&pr("o/c", 4, "", 0).key()),
        "{} {:?}",
        slot_names(&m),
        m.plan
    );
    s.set_plan(&[]).unwrap();
    let m = s.load();
    assert!(
        m.plan.is_none() && m.history[0].text == "Plan cleared",
        "{:?} {:?}",
        m.plan,
        m.history[0]
    );
}

#[test]
fn a_click_on_a_glyph_names_its_slot() {
    let (a, b) = (pr("o/a", 1, "merged", 10), pr("o/c", 2, "CI running", 20));
    let m = Model {
        all: vec![a.clone(), b.clone()],
        prs: vec![b, a],
        state: State {
            plan: plan(&[&["a"], &["b", "c"]], vec![]),
            ..State::default()
        },
        ..Model::default()
    };
    for (n, want) in ["o/a#1", "b", "o/c#2"].into_iter().enumerate() {
        let s = m.slot(n as i64).unwrap_or_else(|| panic!("slot {n}"));
        let got = match &s.pr {
            Some(p) => format!("{}#{}", p.repo, p.number),
            None => s.repo.clone(),
        };
        assert_eq!(got, want, "slot {n}");
    }
    assert!(m.slot(3).is_none(), "a slot past the line");
    assert!(m.slot(-1).is_none(), "a slot before the line");
    assert_eq!(parse_slot_range(&slot_range(12)), Some(12));
    for other in ["pr", "ticket", "slot", "slot1x", "slot-1", "slot01"] {
        assert!(
            parse_slot_range(other).is_none(),
            "{other:?} read as a slot"
        );
    }
    assert!(
        slot_range(9999).len() <= 15,
        "tmux keeps 15 characters of a range's name"
    );
}

#[test]
fn with_a_plan_the_pr_in_hand_is_one_of_its_own() {
    let mut earlier = pr("o/x", 9, "merged", 5);
    let mine = pr("o/a", 1, "CI running", 10);
    earlier.updated = 100; // touched since, so the conversation's newest
    let mut m = Model {
        all: vec![earlier.clone(), mine.clone()],
        prs: vec![earlier.clone(), mine],
        state: State {
            plan: plan(&[&["a"], &["b"]], vec![earlier.key()]),
            ..State::default()
        },
        ..Model::default()
    };
    let p = m.parts(false);
    assert!(
        p.pr == format!("{PR_ICON} a #1 \u{23F3}") && p.has_pr,
        "{:?}",
        p.pr
    );
    m.all = vec![earlier.clone()];
    m.prs = vec![earlier];
    let p = m.parts(false);
    assert!(
        p.pr.is_empty() && !p.has_pr && m.in_hand().is_none(),
        "a plan with nothing opened named {:?}",
        p.pr
    );
    m.plan = None;
    assert_eq!(
        m.parts(false).pr,
        format!("{PR_ICON} x #9 \u{1F7E3}"),
        "with no plan"
    );
}
