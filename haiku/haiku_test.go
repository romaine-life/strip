package haiku

import (
	"slices"
	"strings"
	"testing"
)

// claude -p acts on how its input starts, so the input never starts it.
func TestStdinLeadsWithItsOwnLine(t *testing.T) {
	for _, input := range []string{
		"<cross-session-message from=\"uds:x\" from-name=\"auth-02\">\nFix fzt-picker\n</cross-session-message>",
		"/cost of the strip card is too high",
		"plain request",
	} {
		got := stdin(input)
		lead, rest, _ := strings.Cut(got, "\n\n")
		if strings.HasPrefix(lead, "<") || strings.HasPrefix(lead, "/") || rest != input {
			t.Errorf("stdin(%q) = %q, want a line of its own and then the input", input, got)
		}
	}
}

func TestChildEnv(t *testing.T) {
	got := ChildEnv([]string{
		`PATH=C:\x`, "TMUX=/tmp/x,1,0", "TMUX_PANE=%3", "CLAUDE_CODE_SESSION_ID=abc",
		"CLAUDE_PID=9", "CLAUDE_CODE_MESSAGING_SOCKET=p", "CLAUDE_CODE_MESSAGING_TOKEN=t",
		`CLAUDE_CODE_PLUGIN_DIRS=S:\mods`, `CLAUDE_CODE_EXECPATH=C:\claude.exe`, `USERPROFILE=C:\Users\N`,
	})
	want := []string{`PATH=C:\x`, `CLAUDE_CODE_EXECPATH=C:\claude.exe`, `USERPROFILE=C:\Users\N`}
	if !slices.Equal(got, want) {
		t.Errorf("got %q", got)
	}
}
