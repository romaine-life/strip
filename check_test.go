package strip

import "testing"

// The agent's part of a find-the-problem answer is what follows its heading, however
// the heading is spaced or cased, and nothing when the checker found nothing wrong.
func TestForAgent(t *testing.T) {
	for answer, want := range map[string]string{
		"## For Nelson\n\nOutcome: ignored\n\nIt handed you a command.\n\n## For the agent\n\nRun it yourself.\nThe rule is pacing-scope.md:8.\n": "Run it yourself.\nThe rule is pacing-scope.md:8.",
		"## For Nelson\nOutcome: ignored\n  ## for the AGENT  \nRun it yourself.":                                                                 "Run it yourself.",
		"## For Nelson\n\nOutcome: nothing wrong\n\nIt ran the update itself.":                                                                    "",
		"": "",
	} {
		if got := ForAgent(answer); got != want {
			t.Errorf("ForAgent(%q) = %q, want %q", answer, got, want)
		}
	}
}
