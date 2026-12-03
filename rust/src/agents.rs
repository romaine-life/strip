//! The conversation's background work: subagents, worker windows, shell commands and
//! monitors (agents.go).

use std::collections::{HashMap, HashSet};

use gojson::go_struct;

use crate::Error;
use crate::strip::{Model, Store};

go_struct! {
    /// Something of the conversation's running now in the background: a subagent (AGT-7), a
    /// worker window it opened (ATC-256), or a shell command or monitor the session waits on
    /// (NAT-1).
    pub struct Agent as "strip.Agent" {
        pub id: String = "id" as "string",
        /// "" for a subagent, WINDOW_KIND for a worker window, else the task type Claude
        /// names it by, "shell" or "monitor".
        #[serde(skip_serializing_if = "String::is_empty")]
        pub kind: String = "kind" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub type_: String = "type" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub description: String = "description" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub command: String = "command" as "string",
        pub started: i64 = "started" as "int64",
        /// A subagent's own icon on the strip, an index into the agents' icons, kept while
        /// it runs.
        pub icon: i64 = "icon" as "int",
    }
}

go_struct! {
    /// What Claude Code's hooks say about the conversation's agents, and at-claude's
    /// WindowStart and WindowStop for a worker window (ATC-256).
    pub struct AgentHook as "strip.AgentHook" {
        pub event: String = "hook_event_name" as "string",
        pub agent_id: String = "agent_id" as "string",
        pub agent_type: String = "agent_type" as "string",
        pub source: String = "source" as "string",
        #[serde(skip_serializing_if = "String::is_empty")]
        pub description: String = "description" as "string",
        pub background_tasks: Vec<BackgroundTask> = "background_tasks" as "[]strip.BackgroundTask",
    }
}

go_struct! {
    /// One entry of a Stop hook's background_tasks.
    pub struct BackgroundTask as "strip.BackgroundTask" {
        pub id: String = "id" as "string",
        pub type_: String = "type" as "string",
        pub status: String = "status" as "string",
        pub description: String = "description" as "string",
        pub agent_type: String = "agent_type" as "string",
        pub command: String = "command" as "string",
    }
}

/// The icon of background work that isn't an agent: a laptop for a shell command, a
/// satellite dish for a monitor.
pub(crate) fn wait_icon(kind: &str) -> Option<&'static str> {
    match kind {
        "shell" => Some("\u{1F4BB}"),
        "monitor" => Some("\u{1F4E1}"),
        _ => None,
    }
}

/// The Kind of a worker window the session opened (ATC-256).
pub const WINDOW_KIND: &str = "window";

/// A subagent or a worker window: it takes one of the agents' icons.
fn has_icon(a: &Agent) -> bool {
    a.kind.is_empty() || a.kind == WINDOW_KIND
}

/// The worker windows among agents.
fn worker_windows(agents: &[Agent]) -> Vec<Agent> {
    agents
        .iter()
        .filter(|a| a.kind == WINDOW_KIND)
        .cloned()
        .collect()
}

/// The tmux range a click on the agents' icons reports.
pub const AGENTS_RANGE: &str = "agents";

/// Running agents' icons, color emoji (AGT-50): a robot, a space invader, an alien, a UFO,
/// a mechanical arm, a genie, an octopus, a fox, a frog, an owl, a bee, a unicorn.
pub const AGENT_ICONS: [&str; 12] = [
    "\u{1F916}",
    "\u{1F47E}",
    "\u{1F47D}",
    "\u{1F6F8}",
    "\u{1F9BE}",
    "\u{1F9DE}",
    "\u{1F419}",
    "\u{1F98A}",
    "\u{1F438}",
    "\u{1F989}",
    "\u{1F41D}",
    "\u{1F984}",
];

const ICONS: i64 = AGENT_ICONS.len() as i64;

/// The icon the strip draws for an agent, or for a shell command or monitor. An icon index
/// below zero, which no strip writes, panics as Go's index does.
pub fn agent_icon(a: &Agent) -> &'static str {
    if let Some(icon) = wait_icon(&a.kind) {
        return icon;
    }
    AGENT_ICONS[(a.icon % ICONS) as usize]
}

impl Model {
    /// Starts a running agent on the first icon no other running agent has.
    fn add_agent(&mut self, mut a: Agent) {
        if !has_icon(&a) {
            self.agents.push(a);
            return;
        }
        let used: HashSet<i64> = self
            .agents
            .iter()
            .filter(|held| has_icon(held))
            .map(|held| held.icon % ICONS)
            .collect();
        a.icon = used.len() as i64 % ICONS;
        if let Some(i) = (0..ICONS).find(|i| !used.contains(i)) {
            a.icon = i;
        }
        self.agents.push(a);
    }

    /// Applies a hook to the conversation's agents and says whether they changed. now is
    /// when the hook was heard.
    pub fn hear_agent(&mut self, h: &AgentHook, now: &jiff::Zoned) -> bool {
        let now = now.timestamp().as_second();
        let before = self.agents.clone();
        match h.event.as_str() {
            "SubagentStart" => {
                if !h.agent_id.is_empty() && !self.agents.iter().any(|a| a.id == h.agent_id) {
                    self.add_agent(Agent {
                        id: h.agent_id.clone(),
                        type_: h.agent_type.clone(),
                        started: now,
                        ..Agent::default()
                    });
                }
            }
            "SubagentStop" => self
                .state
                .agents
                .retain(|a| !(a.id == h.agent_id && a.kind != WINDOW_KIND)),
            "WindowStart" => {
                if !h.agent_id.is_empty() && !self.agents.iter().any(|a| a.id == h.agent_id) {
                    self.add_agent(Agent {
                        id: h.agent_id.clone(),
                        kind: WINDOW_KIND.into(),
                        description: h.description.clone(),
                        started: now,
                        ..Agent::default()
                    });
                }
            }
            "WindowStop" => self
                .state
                .agents
                .retain(|a| !(a.id == h.agent_id && a.kind == WINDOW_KIND)),
            "Stop" => {
                let mut running: HashMap<&str, &crate::BackgroundTask> = HashMap::new();
                for t in &h.background_tasks {
                    if (t.type_ == "subagent" || wait_icon(&t.type_).is_some())
                        && t.status == "running"
                    {
                        running.insert(&t.id, t);
                    }
                }
                let mut kept = Vec::new();
                for mut a in std::mem::take(&mut self.state.agents) {
                    if a.kind == WINDOW_KIND {
                        kept.push(a);
                        continue;
                    }
                    if let Some(t) = running.remove(a.id.as_str()) {
                        a.description = t.description.clone();
                        if !t.agent_type.is_empty() {
                            a.type_ = t.agent_type.clone();
                        }
                        kept.push(a);
                    }
                }
                self.state.agents = kept;
                for t in &h.background_tasks {
                    if running.contains_key(t.id.as_str()) {
                        let mut a = Agent {
                            id: t.id.clone(),
                            type_: t.agent_type.clone(),
                            description: t.description.clone(),
                            command: t.command.clone(),
                            started: now,
                            ..Agent::default()
                        };
                        if t.type_ != "subagent" {
                            a.kind = t.type_.clone();
                        }
                        self.add_agent(a);
                    }
                }
            }
            "SessionStart" => {
                // A new claude process, started or resumed, has no agents yet; /clear and
                // compaction keep the process and its agents. Worker windows run on their own.
                if h.source == "startup" || h.source == "resume" {
                    self.state.agents = worker_windows(&self.agents);
                }
            }
            "SessionEnd" => self.state.agents = worker_windows(&self.agents),
            _ => {}
        }
        before != self.agents
    }

    /// The conversation's running agents, shell commands and monitors as the strip draws
    /// them, each its own icon, in tmux's style syntax and one range; "" with none.
    pub fn agent_line(&self) -> String {
        if self.agents.is_empty() {
            return String::new();
        }
        let icons: Vec<&str> = self.agents.iter().map(agent_icon).collect();
        format!("#[range=user|{AGENTS_RANGE}]{}#[norange]", icons.join(" "))
    }
}

impl Store {
    /// Applies a hook to the conversation the owner holds, saving only a change.
    pub fn hear_agent(&self, h: &AgentHook, now: &jiff::Zoned) -> Result<(), Error> {
        let mut m = self.load();
        if !m.hear_agent(h, now) {
            return Ok(());
        }
        self.update(|m| {
            m.hear_agent(h, now);
            Ok(())
        })
    }
}

/// How an agent is named to the person: what it was asked to do, else its type; a shell
/// command by its description, else the command.
pub fn agent_name(a: &Agent) -> String {
    [&a.description, &a.type_, &a.command, &a.kind]
        .into_iter()
        .find(|name| !name.is_empty())
        .cloned()
        .unwrap_or_else(|| "agent".into())
}
