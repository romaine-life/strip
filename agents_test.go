package strip

import (
	"fmt"
	"testing"
	"time"
)

func TestTheStripShowsEachAgentRunningNow(t *testing.T) {
	now := time.Unix(1000, 0)
	var m Model
	if m.AgentLine() != "" {
		t.Fatal("no agents drew a glyph")
	}
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "a1", AgentType: "general-purpose"}, now)
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "a2", AgentType: "Explore"}, now)
	if got, want := m.AgentLine(), "#[range=user|agents]"+agentIcons[0]+" "+agentIcons[1]+"#[norange]"; got != want {
		t.Fatalf("got %q, want %q", got, want)
	}
	if m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "a1"}, now) {
		t.Fatal("a start heard twice counted twice")
	}
	m.HearAgent(AgentHook{Event: "SubagentStop", AgentID: "a2"}, now)
	if len(m.Agents) != 1 || m.Agents[0].ID != "a1" || m.Agents[0].Started != 1000 {
		t.Fatalf("%+v", m.Agents)
	}
}

// An agent stopped early gets no SubagentStop; the turn's end lists what still runs.
func TestATurnsEndPutsTheAgentsRightAndNamesThem(t *testing.T) {
	now := time.Unix(1000, 0)
	var m Model
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "kept", AgentType: "Explore"}, now)
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "stopped", AgentType: "general-purpose"}, now)
	m.HearAgent(AgentHook{Event: "Stop", BackgroundTasks: []BackgroundTask{
		{ID: "kept", Type: "subagent", Status: "running", Description: "GBA game", AgentType: "general-purpose"},
		{ID: "unheard", Type: "subagent", Status: "running", Description: "Late", AgentType: "Explore"},
		{ID: "done", Type: "subagent", Status: "completed"},
		{ID: "b1", Type: "local_bash", Status: "running", Description: "a dev server"},
	}}, time.Unix(2000, 0))
	want := []Agent{{ID: "kept", Type: "general-purpose", Description: "GBA game", Started: 1000}, {ID: "unheard", Type: "Explore", Description: "Late", Started: 2000, Icon: 1}}
	if len(m.Agents) != len(want) || m.Agents[0] != want[0] || m.Agents[1] != want[1] {
		t.Fatalf("%+v", m.Agents)
	}
	m.HearAgent(AgentHook{Event: "Stop"}, now)
	if m.Agents != nil || m.AgentLine() != "" {
		t.Fatalf("%+v", m.Agents)
	}
}

func TestANewClaudeProcessHasNoAgents(t *testing.T) {
	now := time.Unix(1000, 0)
	for source, cleared := range map[string]bool{"startup": true, "resume": true, "clear": false, "compact": false} {
		m := Model{State: State{Agents: []Agent{{ID: "a1"}}}}
		if m.HearAgent(AgentHook{Event: "SessionStart", Source: source}, now) != cleared {
			t.Errorf("%s: cleared %v", source, !cleared)
		}
	}
	m := Model{State: State{Agents: []Agent{{ID: "a1"}}}}
	if !m.HearAgent(AgentHook{Event: "SessionEnd"}, now) || m.Agents != nil {
		t.Fatal("the session's end kept its agents")
	}
}

func TestAnAgentIsNamedByWhatItWasAskedToDo(t *testing.T) {
	for want, a := range map[string]Agent{"GBA game": {Type: "general-purpose", Description: "GBA game"}, "Explore": {Type: "Explore"}, "agent": {}} {
		if got := AgentName(a); got != want {
			t.Errorf("got %q, want %q", got, want)
		}
	}
}

// An agent keeps its icon while it runs, and a new one takes the first icon free, so two
// running together look different until every icon is taken.
func TestEachRunningAgentHasItsOwnIcon(t *testing.T) {
	now := time.Unix(1000, 0)
	var m Model
	for _, id := range []string{"a", "b", "c"} {
		m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: id}, now)
	}
	m.HearAgent(AgentHook{Event: "SubagentStop", AgentID: "a"}, now)
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "d"}, now)
	icons := map[string]int{}
	for _, a := range m.Agents {
		icons[a.ID] = a.Icon
	}
	if icons["b"] != 1 || icons["c"] != 2 || icons["d"] != 0 {
		t.Fatalf("%v", icons)
	}
	m = Model{}
	for i := range len(agentIcons) + 1 {
		m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: fmt.Sprint(i)}, now)
	}
	seen := map[string]bool{}
	for _, a := range m.Agents[:len(agentIcons)] {
		if seen[AgentIcon(a)] {
			t.Fatalf("two of the first %d agents share %q", len(agentIcons), AgentIcon(a))
		}
		seen[AgentIcon(a)] = true
	}
}

// A shell command or monitor the session waits on shows from the turn's end that heard of
// it until one ends without it, with an icon of its own that no agent takes (NAT-1).
func TestTheStripShowsWhatTheSessionWaitsOn(t *testing.T) {
	var m Model
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "a1"}, time.Unix(1000, 0))
	m.HearAgent(AgentHook{Event: "Stop", BackgroundTasks: []BackgroundTask{
		{ID: "a1", Type: "subagent", Status: "running", Description: "GBA game"},
		{ID: "b1", Type: "shell", Status: "running", Description: "Sync the NAS", Command: "home-sync sync"},
		{ID: "m1", Type: "monitor", Status: "running", Description: "CI"},
		{ID: "b2", Type: "shell", Status: "completed"},
		{ID: "w1", Type: "workflow", Status: "running"},
	}}, time.Unix(2000, 0))
	want := []Agent{
		{ID: "a1", Description: "GBA game", Started: 1000},
		{ID: "b1", Kind: "shell", Description: "Sync the NAS", Command: "home-sync sync", Started: 2000},
		{ID: "m1", Kind: "monitor", Description: "CI", Started: 2000},
	}
	if fmt.Sprint(m.Agents) != fmt.Sprint(want) {
		t.Fatalf("%+v", m.Agents)
	}
	if got, wantLine := m.AgentLine(), "#[range=user|agents]"+agentIcons[0]+" "+waitIcons["shell"]+" "+waitIcons["monitor"]+"#[norange]"; got != wantLine {
		t.Fatalf("got %q, want %q", got, wantLine)
	}
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "a2"}, time.Unix(2000, 0))
	if m.Agents[3].Icon != 1 {
		t.Fatalf("a wait took an agent's icon: %+v", m.Agents[3])
	}
	m.HearAgent(AgentHook{Event: "Stop", BackgroundTasks: []BackgroundTask{{ID: "m1", Type: "monitor", Status: "running"}}}, time.Unix(3000, 0))
	if len(m.Agents) != 1 || m.Agents[0].ID != "m1" || m.Agents[0].Started != 2000 {
		t.Fatalf("%+v", m.Agents)
	}
	if got := AgentName(Agent{Kind: "shell", Command: "go test ./..."}); got != "go test ./..." {
		t.Fatalf("a command with no description is named %q", got)
	}
}

// A worker window the session opened (ATC-256) is an agent with an agent's icon, from its
// WindowStart until its WindowStop: a turn's end, a new claude process and the claude
// ending all leave it, since no hook of Claude Code's knows of it.
func TestAWorkerWindowRunsUntilItsOwnStop(t *testing.T) {
	var m Model
	m.HearAgent(AgentHook{Event: "SubagentStart", AgentID: "a1"}, time.Unix(1000, 0))
	if !m.HearAgent(AgentHook{Event: "WindowStart", AgentID: "s1", Description: "rust-logline-magnet"}, time.Unix(2000, 0)) {
		t.Fatal("a worker window's start changed nothing")
	}
	want := Agent{ID: "s1", Kind: WindowKind, Description: "rust-logline-magnet", Started: 2000, Icon: 1}
	if len(m.Agents) != 2 || m.Agents[1] != want {
		t.Fatalf("%+v", m.Agents)
	}
	if got, wantLine := m.AgentLine(), "#[range=user|agents]"+agentIcons[0]+" "+agentIcons[1]+"#[norange]"; got != wantLine {
		t.Fatalf("got %q, want %q", got, wantLine)
	}
	if m.HearAgent(AgentHook{Event: "WindowStart", AgentID: "s1", Description: "again"}, time.Unix(3000, 0)) {
		t.Fatal("a start heard twice counted twice")
	}
	for _, h := range []AgentHook{
		{Event: "Stop"},
		{Event: "SubagentStop", AgentID: "s1"},
		{Event: "SessionStart", Source: "resume"},
		{Event: "SessionEnd"},
	} {
		m.HearAgent(h, time.Unix(4000, 0))
		if len(m.Agents) != 1 || m.Agents[0] != want {
			t.Fatalf("after %s: %+v", h.Event, m.Agents)
		}
	}
	if !m.HearAgent(AgentHook{Event: "WindowStop", AgentID: "s1"}, time.Unix(5000, 0)) || m.Agents != nil {
		t.Fatalf("%+v", m.Agents)
	}
}
