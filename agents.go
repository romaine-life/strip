package strip

import (
	"slices"
	"strings"
	"time"
)

// Agent is something of the conversation's running now in the background: a subagent
// (AGT-7), a worker window it opened (ATC-256), or a shell command or monitor the session
// waits on (NAT-1).
type Agent struct {
	ID string `json:"id"`
	// Kind is "" for a subagent, WindowKind for a worker window, else the task type Claude
	// names it by, "shell" or "monitor".
	Kind        string `json:"kind,omitempty"`
	Type        string `json:"type,omitempty"`
	Description string `json:"description,omitempty"`
	Command     string `json:"command,omitempty"`
	Started     int64  `json:"started"`
	// Icon is a subagent's own icon on the strip, an index into agentIcons, kept while it runs.
	Icon int `json:"icon"`
}

// AgentHook is what Claude Code's hooks say about the conversation's agents.
// SubagentStart and SubagentStop name one agent. Stop, as a turn ends, lists every
// background task still running: an agent stopped early (TaskStop) gets no
// SubagentStop, so the list is what puts that right. SessionStart and SessionEnd mark a
// claude process that has none.
//
// WindowStart and WindowStop are at-claude's, not Claude Code's: a worker window the
// session opened started, or went away once it and the session agreed its work was done
// (ATC-256). AgentID is the window's session and Description its name. No hook of
// Claude Code's knows of a worker window, so nothing else adds or removes one.
type AgentHook struct {
	Event           string           `json:"hook_event_name"`
	AgentID         string           `json:"agent_id"`
	AgentType       string           `json:"agent_type"`
	Source          string           `json:"source"`
	Description     string           `json:"description,omitempty"`
	BackgroundTasks []BackgroundTask `json:"background_tasks"`
}

// BackgroundTask is one entry of a Stop hook's background_tasks.
type BackgroundTask struct {
	ID          string `json:"id"`
	Type        string `json:"type"`
	Status      string `json:"status"`
	Description string `json:"description"`
	AgentType   string `json:"agent_type"`
	Command     string `json:"command"`
}

// waitIcons are the icons of the background work that isn't an agent, which Claude hears
// of only as a turn ends: a laptop for a shell command, as at-claude's tool calls have
// it, and a satellite dish for a monitor.
var waitIcons = map[string]string{"shell": "\U0001F4BB", "monitor": "\U0001F4E1"}

// WindowKind is the Kind of a worker window the session opened: an at-claude session of
// its own in the agents tmux session that reports to this one (ATC-256). It is an agent,
// with an agent's icon, that only WindowStart and WindowStop add and remove.
const WindowKind = "window"

// hasIcon says an agent takes one of agentIcons: a subagent or a worker window.
func hasIcon(a Agent) bool { return a.Kind == "" || a.Kind == WindowKind }

// workerWindows are the worker windows among agents. They outlive a turn's end and a new or
// ended claude process alike, since the window runs on its own: its WindowStop removes it.
func workerWindows(agents []Agent) []Agent {
	return slices.DeleteFunc(slices.Clone(agents), func(a Agent) bool { return a.Kind != WindowKind })
}

// AgentsRange is the tmux range a click on the agents' icons reports.
const AgentsRange = "agents"

// agentIcons tell running agents apart, since colour on the strip is kept for what
// needs the person: color emoji (AGT-50), a robot, a space invader, an alien, a UFO,
// a mechanical arm, a genie, an octopus, a fox, a frog, an owl, a bee, a unicorn.
var agentIcons = []string{
	"\U0001F916", "\U0001F47E", "\U0001F47D", "\U0001F6F8", "\U0001F9BE", "\U0001F9DE",
	"\U0001F419", "\U0001F98A", "\U0001F438", "\U0001F989", "\U0001F41D", "\U0001F984",
}

// AgentIcon is the icon the strip draws for an agent, or for a shell command or monitor.
func AgentIcon(a Agent) string {
	if icon, ok := waitIcons[a.Kind]; ok {
		return icon
	}
	return agentIcons[a.Icon%len(agentIcons)]
}

// addAgent starts a running agent on the first icon no other running agent has, so two
// running together never share one until every icon is taken.
func (m *Model) addAgent(a Agent) {
	if !hasIcon(a) {
		m.Agents = append(m.Agents, a)
		return
	}
	used := map[int]bool{}
	for _, held := range m.Agents {
		if hasIcon(held) {
			used[held.Icon%len(agentIcons)] = true
		}
	}
	a.Icon = len(used) % len(agentIcons)
	for i := range agentIcons {
		if !used[i] {
			a.Icon = i
			break
		}
	}
	m.Agents = append(m.Agents, a)
}

// HearAgent applies a hook to the conversation's agents and says whether they changed.
func (m *Model) HearAgent(h AgentHook, now time.Time) bool {
	before := slices.Clone(m.Agents)
	switch h.Event {
	case "SubagentStart":
		if h.AgentID != "" && !slices.ContainsFunc(m.Agents, func(a Agent) bool { return a.ID == h.AgentID }) {
			m.addAgent(Agent{ID: h.AgentID, Type: h.AgentType, Started: now.Unix()})
		}
	case "SubagentStop":
		m.Agents = slices.DeleteFunc(m.Agents, func(a Agent) bool { return a.ID == h.AgentID && a.Kind != WindowKind })
	case "WindowStart":
		if h.AgentID != "" && !slices.ContainsFunc(m.Agents, func(a Agent) bool { return a.ID == h.AgentID }) {
			m.addAgent(Agent{ID: h.AgentID, Kind: WindowKind, Description: h.Description, Started: now.Unix()})
		}
	case "WindowStop":
		m.Agents = slices.DeleteFunc(m.Agents, func(a Agent) bool { return a.ID == h.AgentID && a.Kind == WindowKind })
	case "Stop":
		running := map[string]BackgroundTask{}
		for _, t := range h.BackgroundTasks {
			if (t.Type == "subagent" || waitIcons[t.Type] != "") && t.Status == "running" {
				running[t.ID] = t
			}
		}
		kept := m.Agents[:0:0]
		for _, a := range m.Agents {
			if a.Kind == WindowKind {
				kept = append(kept, a)
				continue
			}
			if t, ok := running[a.ID]; ok {
				a.Description = t.Description
				if t.AgentType != "" {
					a.Type = t.AgentType
				}
				kept = append(kept, a)
				delete(running, a.ID)
			}
		}
		m.Agents = kept
		for _, t := range h.BackgroundTasks {
			if _, ok := running[t.ID]; ok {
				a := Agent{ID: t.ID, Type: t.AgentType, Description: t.Description, Command: t.Command, Started: now.Unix()}
				if t.Type != "subagent" {
					a.Kind = t.Type
				}
				m.addAgent(a)
			}
		}
	case "SessionStart":
		// A new claude process, started or resumed, has no agents yet; /clear and
		// compaction keep the process and its agents. Worker windows run on their own.
		if h.Source == "startup" || h.Source == "resume" {
			m.Agents = workerWindows(m.Agents)
		}
	case "SessionEnd":
		m.Agents = workerWindows(m.Agents)
	}
	if len(m.Agents) == 0 {
		m.Agents = nil
	}
	return !slices.Equal(before, m.Agents)
}

// HearAgent applies a hook to the conversation the owner holds, saving only a change.
func (s Store) HearAgent(h AgentHook, now time.Time) error {
	m := s.Load()
	if !m.HearAgent(h, now) {
		return nil
	}
	return s.update(func(m *Model) error {
		m.HearAgent(h, now)
		return nil
	})
}

// AgentName is how an agent is named to the person: what it was asked to do, else its
// type; a shell command by its description, else the command.
func AgentName(a Agent) string {
	for _, name := range []string{a.Description, a.Type, a.Command, a.Kind} {
		if name != "" {
			return name
		}
	}
	return "agent"
}

// AgentLine is the conversation's running agents, shell commands and monitors as the strip
// draws them, each its own icon, in tmux's style syntax and one range, so a click lists them; "" with none.
func (m Model) AgentLine() string {
	if len(m.Agents) == 0 {
		return ""
	}
	icons := make([]string, len(m.Agents))
	for i, a := range m.Agents {
		icons[i] = AgentIcon(a)
	}
	return "#[range=user|" + AgentsRange + "]" + strings.Join(icons, " ") + "#[norange]"
}
