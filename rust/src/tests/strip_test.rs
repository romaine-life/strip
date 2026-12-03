//! strip_test.go.

use strip_protocol::{Note, STEP_APPLYING, STEP_RELEASING, STEP_ROLLING_OUT, STEP_TAKING};

use super::{conversation, fields, use_records};
use crate::icons::PR_ICON;
use crate::{Model, Store, Ticket, ticket_url};

#[test]
fn conversation_isolation_and_clear() {
    let r = use_records();
    for n in [
        Note {
            session: "one".into(),
            repo: "owner/one".into(),
            number: 1,
            url: "https://example/one".into(),
            updated: 10,
            ..Note::default()
        },
        Note {
            session: "two".into(),
            repo: "owner/two".into(),
            number: 2,
            url: "https://example/two".into(),
            updated: 20,
            ..Note::default()
        },
        Note {
            session: "".into(),
            repo: "owner/empty".into(),
            number: 3,
            url: "https://example/empty".into(),
            updated: 30,
            ..Note::default()
        },
    ] {
        r.store.note(n).unwrap();
    }
    let (s, _t) = conversation("one", "codex");
    let m = s.load();
    assert!(
        m.prs.len() == 1 && m.prs[0].number == 1,
        "wrong conversation: {:?}",
        m.prs
    );
    s.update(|m| {
        m.cleared = [("https://example/one".to_string(), 10)].into();
        Ok(())
    })
    .unwrap();
    assert!(s.load().prs.is_empty(), "dismissed PR reappeared");
}

#[test]
fn a_conversation_id_is_never_a_path() {
    assert!(
        Store::new("x", "../bad", "codex").id().is_err(),
        "accepted a path as a conversation id"
    );
}

#[test]
fn details_cache_keeps_an_updated_codex_focus() {
    let _r = use_records();
    let (s, _t) = conversation("one", "codex");
    s.set(
        &fields(&[("team", "first")]),
        Some(&Ticket {
            id: "42".into(),
            key: "TMUX-42".into(),
            seen: 10,
            ..Ticket::default()
        }),
    )
    .unwrap();
    s.set(
        &fields(&[("team", "second")]),
        Some(&Ticket {
            id: "43".into(),
            key: "TMUX-43".into(),
            seen: 20,
            ..Ticket::default()
        }),
    )
    .unwrap();
    s.cache_ticket(&Ticket {
        id: "42".into(),
        key: "TMUX-42".into(),
        title: "Fresh details".into(),
        seen: 30,
        ..Ticket::default()
    })
    .unwrap();
    let m = s.load();
    assert!(
        m.focus.ticket == "43" && m.focus.team == "second",
        "details request rolled focus back {:?}",
        m.focus
    );
    assert!(
        m.tickets[0].title == "Fresh details" && m.tickets[0].seen == 10,
        "cache changed ticket identity/age or lost details {:?}",
        m.tickets[0]
    );
}

#[test]
fn concurrent_refresh_and_clear_keep_dismissal() {
    let _r = use_records();
    let (s, _t) = conversation("concurrent", "codex");
    s.set(
        &fields(&[("team", "panel")]),
        Some(&Ticket {
            id: "42".into(),
            key: "TMUX-42".into(),
            ..Ticket::default()
        }),
    )
    .unwrap();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..32 {
            let s1 = s.clone();
            handles.push(scope.spawn(move || {
                s1.cache_ticket(&Ticket {
                    id: "42".into(),
                    key: "TMUX-42".into(),
                    title: "Refreshed".into(),
                    ..Ticket::default()
                })
            }));
            let s2 = s.clone();
            handles.push(scope.spawn(move || s2.clear("ticket", "42")));
        }
        for h in handles {
            h.join().unwrap().unwrap();
        }
    });
    let m = s.load();
    assert!(
        m.tickets.len() == 1
            && m.tickets[0].is_cleared
            && m.focus.ticket.is_empty()
            && m.focus.team == "panel",
        "refresh undid dismissal or focus: {m:?}"
    );
}

#[test]
fn a_delivering_pr_shows_what_it_waits_for() {
    let m = Model {
        prs: vec![Note {
            repo: "o/fzt-terminal".into(),
            number: 53,
            state: "merged".into(),
            delivery: "fzt-picker taking fzt-terminal v0.1.135 · usually 4m".into(),
            delivery_step: STEP_TAKING.into(),
            delivery_subject: "fzt-picker ← fzt-terminal v0.1.135".into(),
            delivery_usual: 240,
            ..Note::default()
        }],
        ..Model::default()
    };
    let p = m.parts(false);
    assert_eq!(
        p.pr,
        format!(
            "{PR_ICON} fzt-terminal #53 \u{1F4E6} fzt-picker ← fzt-terminal v0.1.135 \u{1F501} 4m"
        )
    );
    assert_eq!(p.pr_colour, "#FFB454");
}

/// A PR's state and delivery step are icons on the strip, and its own repo isn't named twice
/// (AGT-34).
#[test]
fn the_strip_shows_a_prs_state_as_an_icon() {
    let n = |state: &str| Note {
        state: state.into(),
        ..Note::default()
    };
    let d = |delivery: &str, step: &str, subject: &str| Note {
        state: "merged".into(),
        delivery: delivery.into(),
        delivery_step: step.into(),
        delivery_subject: subject.into(),
        ..Note::default()
    };
    let cases: Vec<(Note, String)> = vec![
        (n("CI running"), format!("{PR_ICON} r #1 \u{23F3}")),
        (n("APPROVED"), format!("{PR_ICON} r #1 \u{1F44D}")),
        (n("wiz 2"), format!("{PR_ICON} r #1 wiz 2")),
        (d("delivering", "", ""), format!("{PR_ICON} r #1 \u{1F69A}")),
        (
            d("releasing r", STEP_RELEASING, "r"),
            format!("{PR_ICON} r #1 \u{1F516}"),
        ),
        (
            d("web rolling out on the cluster", STEP_ROLLING_OUT, "web"),
            format!("{PR_ICON} r #1 \u{1F6A2} web"),
        ),
        (
            d("homesvc/nas applying r", STEP_APPLYING, "r"),
            format!("{PR_ICON} r #1 \u{1F4BE}"),
        ),
        // A late step shows the limit it passed before its usual time (AGT-83).
        (
            Note {
                delivery_usual: 240,
                delivery_late: 720,
                ..d("releasing r · usually 4m", STEP_RELEASING, "r")
            },
            format!("{PR_ICON} r #1 \u{1F516} \u{23F0} 12m \u{1F501} 4m"),
        ),
        (
            Note {
                delivery_late: 1800,
                ..d("web rolling out on the cluster", STEP_ROLLING_OUT, "web")
            },
            format!("{PR_ICON} r #1 \u{1F6A2} web \u{23F0} 30m"),
        ),
        (
            d("installing tmux v1", "", ""),
            format!("{PR_ICON} r #1 \u{1F69A} installing tmux v1"),
        ),
        (
            Note {
                host: "forgejo".into(),
                ..n("CI running")
            },
            format!("{PR_ICON} r #1 \u{23F3} \u{1F4F4}"),
        ),
    ];
    for (mut note, want) in cases {
        note.repo = "o/r".into();
        note.number = 1;
        let got = Model {
            prs: vec![note.clone()],
            ..Model::default()
        }
        .parts(true)
        .pr;
        assert_eq!(got, want, "{note:?}");
    }
}

#[test]
fn a_ticket_is_cleared_by_its_url() {
    let _r = use_records();
    let (s, _t) = conversation("url", "codex");
    s.set(
        &fields(&[]),
        Some(&Ticket {
            id: "42".into(),
            key: "TMUX-42".into(),
            ..Ticket::default()
        }),
    )
    .unwrap();
    s.clear(
        "ticket",
        &ticket_url(&Ticket {
            id: "42".into(),
            key: "TMUX-42".into(),
            ..Ticket::default()
        }),
    )
    .unwrap();
    let m = s.load();
    assert!(
        m.tickets.len() == 1 && m.tickets[0].is_cleared,
        "clearing by URL left {:?}",
        m.tickets
    );
}
