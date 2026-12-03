//! haiku/haiku_test.go.

use crate::haiku::{child_env, stdin};

/// claude -p acts on how its input starts, so the input never starts it.
#[test]
fn stdin_leads_with_its_own_line() {
    for input in [
        "<cross-session-message from=\"uds:x\" from-name=\"auth-02\">\nFix fzt-picker\n</cross-session-message>",
        "/cost of the strip card is too high",
        "plain request",
    ] {
        let got = stdin(input);
        let (lead, rest) = got.split_once("\n\n").unwrap_or((&got, ""));
        assert!(
            !lead.starts_with('<') && !lead.starts_with('/') && rest == input,
            "stdin({input:?}) = {got:?}"
        );
    }
}

#[test]
fn child_env_drops_what_ties_a_run_to_the_session() {
    let env: Vec<String> = [
        r"PATH=C:\x",
        "TMUX=/tmp/x,1,0",
        "TMUX_PANE=%3",
        "CLAUDE_CODE_SESSION_ID=abc",
        "CLAUDE_PID=9",
        "CLAUDE_CODE_MESSAGING_SOCKET=p",
        "CLAUDE_CODE_MESSAGING_TOKEN=t",
        r"CLAUDE_CODE_PLUGIN_DIRS=S:\mods",
        r"CLAUDE_CODE_EXECPATH=C:\claude.exe",
        r"USERPROFILE=C:\Users\N",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        child_env(&env),
        [
            r"PATH=C:\x",
            r"CLAUDE_CODE_EXECPATH=C:\claude.exe",
            r"USERPROFILE=C:\Users\N"
        ]
    );
}
