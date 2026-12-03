package strip

import (
	_ "embed"
	"strconv"
	"strings"
)

// Review is a proposed architecture review (AGT-56): when Nelson asks for one (ATC-237),
// the agent hands the proposal to `tmux-strip review`, which runs a
// fresh, read-only agent, the reviewer, over his guidance and gives the agent the
// answer, with the references behind it for the agent to read on its own. There is no
// back and forth: the answer is all the agent gets. Nelson sees that it happened, and
// how often, from the strip, and what was said from its view in the side panel.
type Review struct {
	ID string `json:"id"`
	// Started is when the agent asked; Ended when the reviewer answered, failed or was
	// stopped, zero while it runs.
	Started int64 `json:"started"`
	Ended   int64 `json:"ended,omitempty"`
	// Pid is the `tmux-strip review` waiting on the reviewer, while it runs, so a view
	// can tell one whose caller was ended (an agent's timeout, a stopped background
	// task) from one still running; Reviewer is the reviewer's claude, for Stop.
	Pid      int `json:"pid,omitempty"`
	Reviewer int `json:"reviewer,omitempty"`
	// Step is what the reviewer is doing now, and Steps how many tool calls it has made.
	Step  string `json:"step,omitempty"`
	Steps int    `json:"steps,omitempty"`
	// Dir is where the agent was when it asked, and Repo the repo that is.
	Dir      string `json:"dir,omitempty"`
	Repo     string `json:"repo,omitempty"`
	Proposal string `json:"proposal"`
	Answer   string `json:"answer,omitempty"`
	Error    string `json:"error,omitempty"`
	Stopped  bool   `json:"stopped,omitempty"`
}

// Running says the reviewer hasn't finished: no answer, failure or stop is recorded,
// and the `tmux-strip review` waiting on it is still there to record one.
func (r Review) Running() bool { return r.Ended == 0 && Alive(r.Pid) }

// Abandoned says the review never finished: whatever ran `tmux-strip review` ended it
// before the reviewer answered, so nothing was left to record the end.
func (r Review) Abandoned() bool { return r.Ended == 0 && !Alive(r.Pid) }

// Alive says process pid is running, on this PC; a test may stand in for it.
var Alive = alive

// Verdict is the answer's first line, which the guidance makes its verdict: Fits,
// Conflicts or Not settled.
func (r Review) Verdict() string {
	line, _, _ := strings.Cut(strings.TrimSpace(r.Answer), "\n")
	return strings.TrimSpace(strings.Trim(strings.TrimSpace(line), "*#"))
}

// ReviewGuidance is what the reviewer is told, released with the app as CheckGuidance
// is, so every PC's reviewer is told the same.
//
//go:embed review.md
var ReviewGuidance string

// ReviewPrompt fills the guidance in with the proposal and where it was made.
func ReviewPrompt(proposal, transcript, repo, ticket string) string {
	if ticket == "" {
		ticket = "none"
	}
	if transcript == "" {
		transcript = "none"
	}
	return strings.NewReplacer("{proposal}", proposal, "{transcript}", transcript, "{repo}", repo, "{ticket}", ticket).Replace(ReviewGuidance)
}

// ReviewsRange is the strip's range for the reviews part, which opens their view.
const ReviewsRange = "reviews"

// reviewIcon marks the reviews part: a compass, the proposal checked for its direction.
const reviewIcon = "\U0001F9ED"

// reviewRunning is the part's colour while a reviewer runs.
const reviewRunning = "#FFCC66"

// ReviewLine is the strip's reviews part: its icon and how many reviews the agent has
// asked for in this conversation, in amber while one runs, nothing before the first.
func (m Model) ReviewLine() string {
	if len(m.Reviews) == 0 {
		return ""
	}
	colour := "default"
	for _, r := range m.Reviews {
		if r.Running() {
			colour = reviewRunning
			break
		}
	}
	return "#[range=user|" + ReviewsRange + ",fg=" + colour + "]" + reviewIcon + " " + strconv.Itoa(len(m.Reviews)) + "#[norange,fg=default]"
}

// StartReview records a review as running.
func (s Store) StartReview(r Review) error {
	return s.update(func(m *Model) error {
		r.Ended = 0
		m.Reviews = append(m.Reviews, r)
		return nil
	})
}

// ChangeReview changes review id and says whether the conversation has it.
func (s Store) ChangeReview(id string, change func(*Review, *Model)) (bool, error) {
	found := false
	err := s.update(func(m *Model) error {
		for i := range m.Reviews {
			if m.Reviews[i].ID == id {
				found = true
				change(&m.Reviews[i], m)
				return nil
			}
		}
		return nil
	})
	return found, err
}

// FindReview is review id, if the conversation has it.
func (m Model) FindReview(id string) (Review, bool) {
	for _, r := range m.Reviews {
		if r.ID == id {
			return r, true
		}
	}
	return Review{}, false
}

// reviewTip is the reviews part's tip: how many architecture reviews the agent asked for,
// where the latest stands or what it said, and what it was asked.
func (m Model) reviewTip() string {
	latest := m.Reviews[len(m.Reviews)-1]
	state := ""
	switch {
	case latest.Running():
		state = "Latest is running"
		if latest.Step != "" {
			state += ": " + latest.Step
		}
	case latest.Ended == 0:
		state = "Latest never finished"
	case latest.Stopped:
		state = "Latest was stopped"
	case latest.Error != "":
		state = "Latest failed: " + latest.Error
	default:
		state = "Latest: " + latest.Verdict()
	}
	proposal, _, _ := strings.Cut(strings.TrimSpace(latest.Proposal), "\n")
	lines := []string{plural(len(m.Reviews), "architecture review") + " asked for", state}
	return Tip(append(lines, wrapped("On: "+proposal, 2)...)...)
}
