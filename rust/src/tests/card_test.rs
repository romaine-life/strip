//! card_test.go.

use super::{conversation, use_records};
use crate::CardRead;
use crate::card::picked_lines;

#[test]
fn only_what_the_reply_said_reaches_the_card() {
    let reply = "Merged.\n\nI haven't tried it\nfrom a panel row. The rest works.";
    for (name, answer, lines, dropped, bad) in [
        (
            "a quote across a line break",
            r#"["I haven't tried it from a panel row."]"#,
            1,
            0,
            false,
        ),
        (
            "wrapped in a code fence",
            "```json\n[\"Merged.\"]\n```",
            1,
            0,
            false,
        ),
        (
            "an invented line",
            r#"["Merged.", "I skipped the tests."]"#,
            1,
            1,
            false,
        ),
        ("an empty line", r#"[""]"#, 0, 1, false),
        ("nothing picked", "[]", 0, 0, false),
        ("no list", "I found nothing.", 0, 0, true),
        ("a broken list", r#"["Merged.]"#, 0, 0, true),
    ] {
        let got = picked_lines(answer, reply);
        let (l, d) = got.clone().unwrap_or_default();
        assert!(
            l.len() == lines && d == dropped && got.is_err() == bad,
            "{name}: {got:?}"
        );
    }
}

#[test]
fn a_card_follows_its_turns() {
    let _r = use_records();
    let (s, _t) = conversation("one", "claude");
    let first = s.start_card().unwrap();
    assert!(s.load().card.reading);
    let second = s.start_card().unwrap();
    s.finish_card(
        second,
        &CardRead {
            lines: vec!["I haven't.".into()],
            send: "Look at: {sentence}".into(),
            dropped: 0,
        },
        None,
    )
    .unwrap();
    // A slower read of the turn before must not replace it.
    s.finish_card(
        first,
        &CardRead {
            lines: vec!["old".into()],
            ..CardRead::default()
        },
        None,
    )
    .unwrap();
    let c = s.load().state.card;
    assert!(
        !c.reading && c.lines().len() == 1 && c.lines()[0].text == "I haven't.",
        "{c:?}"
    );
    let text = s.ask_line(0, true).unwrap();
    assert_eq!(text, "Look at: I haven't.");
    s.card_working().unwrap();
    s.card_sent().unwrap();
    let c = s.load().state.card;
    assert!(c.working && c.lines()[0].sent, "{c:?}");
    assert!(
        s.ask_line(1, true).is_err(),
        "asked for a line that isn't there"
    );
}

#[test]
fn a_failed_read_says_so() {
    let _r = use_records();
    let (s, _t) = conversation("one", "claude");
    let seq = s.start_card().unwrap();
    s.finish_card(
        seq,
        &CardRead::default(),
        Some(&crate::Error("guidance.md is missing".into())),
    )
    .unwrap();
    let c = s.load().state.card;
    assert!(!c.reading && c.error == "guidance.md is missing", "{c:?}");
}
