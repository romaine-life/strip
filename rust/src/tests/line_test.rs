//! line_test.go.

use std::collections::HashMap;

use strip_protocol::Note;

use crate::Model;

/// Beyond follows merge-queue's links from the shown PR to the front, keeping only what the
/// conversation doesn't hold, and names what has no read yet; a link the records lack ends
/// the line, and a loop ends too.
#[test]
fn beyond_follows_the_line_to_its_front() {
    let pr = |n: &str, ahead: &str, read: bool| Note {
        url: format!("u{n}"),
        ahead: ahead.into(),
        head: if read { "h".into() } else { String::new() },
        ..Note::default()
    };
    let recorded: HashMap<String, Note> = [
        ("u1", pr("1", "", true)),
        ("u2", pr("2", "u1", false)),
        ("u9", pr("9", "u9", true)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let lookup = |url: &str| recorded.get(url).cloned();
    let urls = |ns: &[Note]| ns.iter().map(|n| n.url.clone()).collect::<Vec<_>>();

    let m = Model {
        prs: vec![pr("3", "u2", true)],
        ..Model::default()
    };
    let (others, missing) = m.beyond("u3", lookup);
    assert!(
        urls(&others) == ["u2", "u1"] && missing == ["u2"],
        "others {:?}, missing {missing:?}",
        urls(&others)
    );
    let (others, missing) = m.beyond("u5", lookup);
    assert!(
        others.is_empty() && missing == ["u5"],
        "a PR the records lack: others {:?}, missing {missing:?}",
        urls(&others)
    );
    let (others, _) = m.beyond("u9", lookup);
    assert_eq!(urls(&others), ["u9"], "a loop");
    let found = Model {
        prs: m.prs.clone(),
        others,
        ..Model::default()
    }
    .find("u9");
    assert_eq!(
        found.map(|n| n.url),
        Some("u9".to_string()),
        "find misses others"
    );
}
