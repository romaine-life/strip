package strip

import (
	_ "embed"
	"errors"
	"strings"
)

// Check is a guidance check (AGT-25): Nelson asked from the Supervisor tab for a fresh
// agent to go through his guidance on the agent's last question. Only the latest is
// kept. It runs until the checker answers, fails or is stopped; the answer then goes to
// the conversation's at-claude window, which shows it without sending it to the agent,
// and Choice is what Nelson did with it there: send, comment, discuss or discard.
type Check struct {
	ID string `json:"id"`
	// Kind is ProblemCheck for a find-the-problem review (AGT-38), whose answer splits
	// into Nelson's part and the agent's; empty is a proposed architecture review.
	Kind string `json:"kind,omitempty"`
	// Started is when it was asked for; Pid the checker's claude while it runs.
	Started int64 `json:"started"`
	Pid     int   `json:"pid,omitempty"`
	Running bool  `json:"running,omitempty"`
	// Step is what the checker is doing now, and Steps how many tool calls it has made.
	Step  string `json:"step,omitempty"`
	Steps int    `json:"steps,omitempty"`
	// Checker is the checker's own Claude session, and Dir where it ran, for discussing
	// the answer with it.
	Checker string `json:"checker,omitempty"`
	Dir     string `json:"dir,omitempty"`
	Answer  string `json:"answer,omitempty"`
	// Delivered says the conversation's window has the answer; Error why it hasn't.
	Delivered bool   `json:"delivered,omitempty"`
	Error     string `json:"error,omitempty"`
	Stopped   bool   `json:"stopped,omitempty"`
	Choice    string `json:"choice,omitempty"`
}

// CheckGuidance is what the checker is told: the guidance is the app's, released with
// it, so every PC's checker is told the same.
//
//go:embed check.md
var CheckGuidance string

// CheckPrompt fills the guidance in with the question and where it was asked.
func CheckPrompt(reply, transcript, repo, ticket string) string {
	return fillCheck(CheckGuidance, reply, transcript, repo, ticket)
}

// ProblemCheck is a find-the-problem review's Kind (AGT-38): Nelson thinks the agent's
// last turn did something his guidance rules out, and the checker finds which rule, or
// says nothing was wrong.
const ProblemCheck = "problem"

// ProblemGuidance is what the find-the-problem checker is told, released with the app
// as CheckGuidance is.
//
//go:embed problem.md
var ProblemGuidance string

// ProblemPrompt fills the find-the-problem guidance in as CheckPrompt does.
func ProblemPrompt(reply, transcript, repo, ticket string) string {
	return fillCheck(ProblemGuidance, reply, transcript, repo, ticket)
}

// Prompt is the checker's prompt for c's kind.
func (c Check) Prompt(reply, transcript, repo, ticket string) string {
	if c.Kind == ProblemCheck {
		return ProblemPrompt(reply, transcript, repo, ticket)
	}
	return CheckPrompt(reply, transcript, repo, ticket)
}

// Name is how the tab, the history and the work package name c's kind.
func (c Check) Name() string {
	if c.Kind == ProblemCheck {
		return "Find the problem review"
	}
	return "Proposed architecture review"
}

func fillCheck(guidance, reply, transcript, repo, ticket string) string {
	if ticket == "" {
		ticket = "none"
	}
	return strings.NewReplacer("{reply}", reply, "{transcript}", transcript, "{repo}", repo, "{ticket}", ticket).Replace(guidance)
}

// ForAgent is the part of a find-the-problem answer written to the agent: what follows
// its "## For the agent" heading, or nothing when the checker found nothing wrong.
func ForAgent(answer string) string {
	lines := strings.Split(answer, "\n")
	for i, line := range lines {
		if strings.EqualFold(strings.TrimSpace(line), "## For the agent") {
			return strings.TrimSpace(strings.Join(lines[i+1:], "\n"))
		}
	}
	return ""
}

// ErrCheckRunning refuses a second check while one runs.
var ErrCheckRunning = errors.New("a check is already running: stop it first")

// StartCheck records a new check as running, replacing a finished one.
func (s Store) StartCheck(c Check) error {
	return s.update(func(m *Model) error {
		if m.Check != nil && m.Check.Running {
			return ErrCheckRunning
		}
		c.Running = true
		m.Check = &c
		return nil
	})
}

// ChangeCheck changes check id, if it is still the conversation's latest, and says
// whether it was.
func (s Store) ChangeCheck(id string, change func(*Check, *Model)) (bool, error) {
	found := false
	err := s.update(func(m *Model) error {
		if m.Check == nil || m.Check.ID != id {
			return nil
		}
		found = true
		change(m.Check, m)
		return nil
	})
	return found, err
}
