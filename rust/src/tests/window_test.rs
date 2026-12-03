//! window_test.go.

use strip_protocol::Note;

use crate::{Focus, Model, State, Ticket, WindowStrip, ticket_url};

/// The strip an at-claude window takes is its host.Strip's JSON, key for key (AGT-49), with
/// the links the copy buttons copy: the PR in hand's and the focused, uncleared work
/// package's.
#[test]
fn window_strip_is_at_claudes_strip() {
    let m = Model {
        prs: vec![Note {
            repo: "r".into(),
            number: 1,
            url: "https://forgejo/r/pulls/1".into(),
            state: "CI running".into(),
            ..Note::default()
        }],
        state: State {
            tickets: vec![
                Ticket {
                    id: "AGT-1".into(),
                    key: "AGT-1".into(),
                    is_cleared: true,
                    ..Ticket::default()
                },
                Ticket {
                    id: "AGT-49".into(),
                    key: "AGT-49".into(),
                    ..Ticket::default()
                },
            ],
            focus: Focus {
                ticket: "AGT-49".into(),
                ..Focus::default()
            },
            ..State::default()
        },
        ..Model::default()
    };
    let (pr_url, ticket) = m.links();
    let w = m.parts(false).for_window(&pr_url, &ticket);
    assert!(
        w.pr_url == "https://forgejo/r/pulls/1" && w.ticket_url == ticket_url(&m.tickets[1]),
        "links {} {}",
        w.pr_url,
        w.ticket_url
    );
    let s = |x: &str| x.to_string();
    let all = WindowStrip {
        who: s("a"),
        plan: s("b"),
        pr: s("c"),
        pr_colour: s("d"),
        ticket: s("e"),
        more: s("f"),
        follow_ups: s("g"),
        reviews: s("h"),
        usage: s("i"),
        ci: s("j"),
        pr_url: s("k"),
        ticket_url: s("l"),
        tips: [(s("who"), s("m"))].into(),
    };
    let keys: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&gojson::marshal(&all).unwrap()).unwrap();
    let mut got: Vec<&String> = keys.keys().collect();
    got.sort();
    let want = [
        "ci",
        "followups",
        "more",
        "plan",
        "pr",
        "pr_colour",
        "pr_url",
        "reviews",
        "ticket",
        "ticket_url",
        "tips",
        "usage",
        "who",
    ];
    assert_eq!(got, want, "keys, want at-claude's");
}

/// A name or title from outside can't put a control character, such as an escape sequence,
/// on the window's screen: the plain parts come cleaned.
#[test]
fn window_strip_has_no_control_characters() {
    let m = Model {
        state: State {
            focus: Focus {
                person: "nel\x1b[31mson".into(),
                ..Focus::default()
            },
            ..State::default()
        },
        ..Model::default()
    };
    let (pr, ticket) = m.links();
    let w = m.parts(false).for_window(&pr, &ticket);
    assert!(!w.who.contains('\x1b'), "{:?}", w.who);
}
