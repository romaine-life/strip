//! agents_test.go.

use super::at;
use crate::agents::wait_icon;
use crate::{
    AGENT_ICONS, Agent, AgentHook, BackgroundTask, Model, State, WINDOW_KIND, agent_icon,
    agent_name,
};

fn hook(event: &str, id: &str) -> AgentHook {
    AgentHook {
        event: event.into(),
        agent_id: id.into(),
        ..AgentHook::default()
    }
}

fn task(id: &str, kind: &str, status: &str) -> BackgroundTask {
    BackgroundTask {
        id: id.into(),
        type_: kind.into(),
        status: status.into(),
        ..BackgroundTask::default()
    }
}

#[test]
fn the_strip_shows_each_agent_running_now() {
    let now = at(1000);
    let mut m = Model::default();
    assert_eq!(m.agent_line(), "", "no agents drew a glyph");
    m.hear_agent(
        &AgentHook {
            agent_type: "general-purpose".into(),
            ..hook("SubagentStart", "a1")
        },
        &now,
    );
    m.hear_agent(
        &AgentHook {
            agent_type: "Explore".into(),
            ..hook("SubagentStart", "a2")
        },
        &now,
    );
    assert_eq!(
        m.agent_line(),
        format!(
            "#[range=user|agents]{} {}#[norange]",
            AGENT_ICONS[0], AGENT_ICONS[1]
        )
    );
    assert!(
        !m.hear_agent(&hook("SubagentStart", "a1"), &now),
        "a start heard twice counted twice"
    );
    m.hear_agent(&hook("SubagentStop", "a2"), &now);
    assert!(
        m.agents.len() == 1 && m.agents[0].id == "a1" && m.agents[0].started == 1000,
        "{:?}",
        m.agents
    );
}

/// An agent stopped early gets no SubagentStop; the turn's end lists what still runs.
#[test]
fn a_turns_end_puts_the_agents_right_and_names_them() {
    let now = at(1000);
    let mut m = Model::default();
    m.hear_agent(
        &AgentHook {
            agent_type: "Explore".into(),
            ..hook("SubagentStart", "kept")
        },
        &now,
    );
    m.hear_agent(
        &AgentHook {
            agent_type: "general-purpose".into(),
            ..hook("SubagentStart", "stopped")
        },
        &now,
    );
    m.hear_agent(
        &AgentHook {
            background_tasks: vec![
                BackgroundTask {
                    description: "GBA game".into(),
                    agent_type: "general-purpose".into(),
                    ..task("kept", "subagent", "running")
                },
                BackgroundTask {
                    description: "Late".into(),
                    agent_type: "Explore".into(),
                    ..task("unheard", "subagent", "running")
                },
                task("done", "subagent", "completed"),
                BackgroundTask {
                    description: "a dev server".into(),
                    ..task("b1", "local_bash", "running")
                },
            ],
            ..hook("Stop", "")
        },
        &at(2000),
    );
    let want = vec![
        Agent {
            id: "kept".into(),
            type_: "general-purpose".into(),
            description: "GBA game".into(),
            started: 1000,
            ..Agent::default()
        },
        Agent {
            id: "unheard".into(),
            type_: "Explore".into(),
            description: "Late".into(),
            started: 2000,
            icon: 1,
            ..Agent::default()
        },
    ];
    assert_eq!(m.agents, want);
    m.hear_agent(&hook("Stop", ""), &now);
    assert!(
        m.agents.is_empty() && m.agent_line().is_empty(),
        "{:?}",
        m.agents
    );
}

#[test]
fn a_new_claude_process_has_no_agents() {
    let now = at(1000);
    for (source, cleared) in [
        ("startup", true),
        ("resume", true),
        ("clear", false),
        ("compact", false),
    ] {
        let mut m = Model {
            state: State {
                agents: vec![Agent {
                    id: "a1".into(),
                    ..Agent::default()
                }],
                ..State::default()
            },
            ..Model::default()
        };
        assert_eq!(
            m.hear_agent(
                &AgentHook {
                    source: source.into(),
                    ..hook("SessionStart", "")
                },
                &now
            ),
            cleared,
            "{source}"
        );
    }
    let mut m = Model {
        state: State {
            agents: vec![Agent {
                id: "a1".into(),
                ..Agent::default()
            }],
            ..State::default()
        },
        ..Model::default()
    };
    assert!(
        m.hear_agent(&hook("SessionEnd", ""), &now) && m.agents.is_empty(),
        "the session's end kept its agents"
    );
}

#[test]
fn an_agent_is_named_by_what_it_was_asked_to_do() {
    for (want, a) in [
        (
            "GBA game",
            Agent {
                type_: "general-purpose".into(),
                description: "GBA game".into(),
                ..Agent::default()
            },
        ),
        (
            "Explore",
            Agent {
                type_: "Explore".into(),
                ..Agent::default()
            },
        ),
        ("agent", Agent::default()),
    ] {
        assert_eq!(agent_name(&a), want);
    }
}

/// An agent keeps its icon while it runs, and a new one takes the first icon free.
#[test]
fn each_running_agent_has_its_own_icon() {
    let now = at(1000);
    let mut m = Model::default();
    for id in ["a", "b", "c"] {
        m.hear_agent(&hook("SubagentStart", id), &now);
    }
    m.hear_agent(&hook("SubagentStop", "a"), &now);
    m.hear_agent(&hook("SubagentStart", "d"), &now);
    let icon = |id: &str| m.agents.iter().find(|a| a.id == id).map(|a| a.icon);
    assert!(
        icon("b") == Some(1) && icon("c") == Some(2) && icon("d") == Some(0),
        "{:?}",
        m.agents
    );
    let mut m = Model::default();
    for i in 0..=AGENT_ICONS.len() {
        m.hear_agent(&hook("SubagentStart", &i.to_string()), &now);
    }
    let mut seen = std::collections::HashSet::new();
    for a in &m.agents[..AGENT_ICONS.len()] {
        assert!(
            seen.insert(agent_icon(a)),
            "two of the first {} agents share {}",
            AGENT_ICONS.len(),
            agent_icon(a)
        );
    }
}

/// A shell command or monitor the session waits on shows from the turn's end that heard of it
/// until one ends without it, with an icon of its own that no agent takes (NAT-1).
#[test]
fn the_strip_shows_what_the_session_waits_on() {
    let mut m = Model::default();
    m.hear_agent(&hook("SubagentStart", "a1"), &at(1000));
    m.hear_agent(
        &AgentHook {
            background_tasks: vec![
                BackgroundTask {
                    description: "GBA game".into(),
                    ..task("a1", "subagent", "running")
                },
                BackgroundTask {
                    description: "Sync the NAS".into(),
                    command: "home-sync sync".into(),
                    ..task("b1", "shell", "running")
                },
                BackgroundTask {
                    description: "CI".into(),
                    ..task("m1", "monitor", "running")
                },
                task("b2", "shell", "completed"),
                task("w1", "workflow", "running"),
            ],
            ..hook("Stop", "")
        },
        &at(2000),
    );
    let want = vec![
        Agent {
            id: "a1".into(),
            description: "GBA game".into(),
            started: 1000,
            ..Agent::default()
        },
        Agent {
            id: "b1".into(),
            kind: "shell".into(),
            description: "Sync the NAS".into(),
            command: "home-sync sync".into(),
            started: 2000,
            ..Agent::default()
        },
        Agent {
            id: "m1".into(),
            kind: "monitor".into(),
            description: "CI".into(),
            started: 2000,
            ..Agent::default()
        },
    ];
    assert_eq!(m.agents, want);
    assert_eq!(
        m.agent_line(),
        format!(
            "#[range=user|agents]{} {} {}#[norange]",
            AGENT_ICONS[0],
            wait_icon("shell").unwrap(),
            wait_icon("monitor").unwrap()
        )
    );
    m.hear_agent(&hook("SubagentStart", "a2"), &at(2000));
    assert_eq!(
        m.agents[3].icon, 1,
        "a wait took an agent's icon: {:?}",
        m.agents[3]
    );
    m.hear_agent(
        &AgentHook {
            background_tasks: vec![task("m1", "monitor", "running")],
            ..hook("Stop", "")
        },
        &at(3000),
    );
    assert!(
        m.agents.len() == 1 && m.agents[0].id == "m1" && m.agents[0].started == 2000,
        "{:?}",
        m.agents
    );
    assert_eq!(
        agent_name(&Agent {
            kind: "shell".into(),
            command: "go test ./...".into(),
            ..Agent::default()
        }),
        "go test ./..."
    );
}

/// A worker window the session opened (ATC-256) is an agent with an agent's icon, from its
/// WindowStart until its WindowStop.
#[test]
fn a_worker_window_runs_until_its_own_stop() {
    let mut m = Model::default();
    m.hear_agent(&hook("SubagentStart", "a1"), &at(1000));
    assert!(
        m.hear_agent(
            &AgentHook {
                description: "rust-logline-magnet".into(),
                ..hook("WindowStart", "s1")
            },
            &at(2000)
        ),
        "a worker window's start changed nothing"
    );
    let want = Agent {
        id: "s1".into(),
        kind: WINDOW_KIND.into(),
        description: "rust-logline-magnet".into(),
        started: 2000,
        icon: 1,
        ..Agent::default()
    };
    assert!(m.agents.len() == 2 && m.agents[1] == want, "{:?}", m.agents);
    assert_eq!(
        m.agent_line(),
        format!(
            "#[range=user|agents]{} {}#[norange]",
            AGENT_ICONS[0], AGENT_ICONS[1]
        )
    );
    assert!(
        !m.hear_agent(
            &AgentHook {
                description: "again".into(),
                ..hook("WindowStart", "s1")
            },
            &at(3000)
        ),
        "a start heard twice counted twice"
    );
    for h in [
        hook("Stop", ""),
        hook("SubagentStop", "s1"),
        AgentHook {
            source: "resume".into(),
            ..hook("SessionStart", "")
        },
        hook("SessionEnd", ""),
    ] {
        m.hear_agent(&h, &at(4000));
        assert!(
            m.agents.len() == 1 && m.agents[0] == want,
            "after {}: {:?}",
            h.event,
            m.agents
        );
    }
    assert!(
        m.hear_agent(&hook("WindowStop", "s1"), &at(5000)) && m.agents.is_empty(),
        "{:?}",
        m.agents
    );
}
