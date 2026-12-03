package strip

import (
	"cmp"
	"fmt"
	"path"
	"regexp"
	"slices"
	"strings"
	"time"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

// Plan is the PRs a conversation means to open, as signed off: steps one after another,
// each step's PRs side by side, each named by its repo. A PR the conversation opens
// fills the first open slot for its repo, so nobody says which PR is which; one no slot
// names joins the end. Before is the PRs already finished when the plan began, which
// belong to earlier work and fill nothing.
type Plan struct {
	Steps  [][]string `json:"steps"`
	Before []string   `json:"before,omitempty"`
}

// Slot is one PR of the plan: its repo, and the PR once opened.
type Slot struct {
	Repo string
	PR   *records.Note
}

var repoRE = regexp.MustCompile(`^[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)?$`)

// ParsePlan reads `tmux-strip plan`'s arguments: one per step, a step's repos joined by +.
func ParsePlan(args []string) ([][]string, error) {
	var steps [][]string
	for _, arg := range args {
		var step []string
		for _, repo := range strings.Split(arg, "+") {
			if !repoRE.MatchString(repo) {
				return nil, fmt.Errorf("%q is not a repo name, in %q", repo, arg)
			}
			step = append(step, repo)
		}
		steps = append(steps, step)
	}
	return steps, nil
}

// PlanText is a plan as its history entry says it.
func PlanText(steps [][]string) string {
	var parts []string
	for _, step := range steps {
		if len(step) > 1 {
			parts = append(parts, "("+strings.Join(step, " + ")+")")
		} else {
			parts = append(parts, step[0])
		}
	}
	return strings.Join(parts, " → ")
}

func sameRepo(full, name string) bool { return full == name || path.Base(full) == name }

// opened orders PRs by when they were opened; a record no full read has filled in yet
// goes by its number within its repo.
func opened(a, b records.Note) int {
	if a.Opened != 0 && b.Opened != 0 && a.Opened != b.Opened {
		return cmp.Compare(a.Opened, b.Opened)
	}
	return cmp.Compare(a.Number, b.Number)
}

// Slots is the plan with each PR in its place. With no plan, every PR the strip lists is
// a step of its own, in the order they were opened.
func (m Model) Slots() [][]Slot {
	var candidates []records.Note
	if m.Plan == nil {
		candidates = slices.Clone(m.PRs)
	} else {
		for _, n := range m.all {
			if !slices.Contains(m.Plan.Before, n.Key()) {
				candidates = append(candidates, n)
			}
		}
	}
	slices.SortStableFunc(candidates, opened)
	used := make([]bool, len(candidates))
	var steps [][]Slot
	if m.Plan != nil {
		for _, step := range m.Plan.Steps {
			var row []Slot
			for _, repo := range step {
				s := Slot{Repo: repo}
				for i := range candidates {
					if !used[i] && sameRepo(candidates[i].Repo, repo) {
						used[i], s.PR = true, &candidates[i]
						break
					}
				}
				row = append(row, s)
			}
			steps = append(steps, row)
		}
	}
	for i := range candidates {
		if !used[i] && m.Cleared[candidates[i].URL] < candidates[i].Updated {
			steps = append(steps, []Slot{{Repo: candidates[i].Repo, PR: &candidates[i]}})
		}
	}
	return steps
}

// Slot is the plan's nth slot, counting along the line, as the strip's click on it names
// it; false when the plan has no such slot.
func (m Model) Slot(n int) (Slot, bool) {
	if n < 0 {
		return Slot{}, false
	}
	for _, step := range m.Slots() {
		if n < len(step) {
			return step[n], true
		}
		n -= len(step)
	}
	return Slot{}, false
}

// SlotRange is the tmux range a click on the nth slot reports.
func SlotRange(n int) string { return fmt.Sprintf("slot%d", n) }

// ParseSlotRange is the slot a click names, false for any other part of the strip.
func ParseSlotRange(part string) (int, bool) {
	var n int
	if _, err := fmt.Sscanf(part, "slot%d", &n); err != nil || n < 0 || SlotRange(n) != part {
		return 0, false
	}
	return n, true
}

// InHand is the PR the strip names: with a plan, its newest-touched PR, none while
// nothing in it is opened; with none, the conversation's newest.
func (m Model) InHand() *records.Note {
	if m.Plan == nil {
		if len(m.PRs) > 0 {
			return &m.PRs[0]
		}
		return nil
	}
	var newest *records.Note
	for _, step := range m.Slots() {
		for _, s := range step {
			if s.PR != nil && (newest == nil || s.PR.Updated > newest.Updated) {
				newest = s.PR
			}
		}
	}
	return newest
}

// finished says every slot holds a PR that has nothing more to do.
func (m Model) finished() bool {
	for _, step := range m.Slots() {
		for _, s := range step {
			if s.PR == nil || !s.PR.Done() || s.PR.Delivery != "" || s.PR.Releasing() {
				return false
			}
		}
	}
	return true
}

// The plan line's colours: a PR's stage is its glyph, and colour says only that it needs
// someone.
const (
	planLink      = "#8A9199"
	planPlanned   = "#5C6773"
	planFailed    = "#F07178"
	planAttention = "#D2A6FF"
)

// Mark is a PR's glyph on the plan line and its colour: it fills as the PR goes from
// opened to delivered, and turns to × or ! when it needs someone.
func Mark(n records.Note) (glyph, colour string) {
	switch {
	case n.State == "closed":
		return "×", planLink
	case n.State == "CI failed", n.State == "merged" && n.Release == records.CheckFailed && n.Delivery == "" && !n.Delivered:
		return "×", planFailed
	case n.Problem != "", n.State == "conflict", n.State == "changes req.":
		return "!", planAttention
	case n.State == "merged" && (n.DeliveryStage == records.StageDownstream || n.DeliveryStage == records.StageCluster || n.DeliveryStage == records.StageApply || n.DeliveryStage == records.StageInstall):
		return "◕", "default"
	case n.State == "merged" && (n.Delivery != "" || n.Releasing()):
		return "◑", "default"
	case n.State == "merged":
		return "●", "default"
	case n.State == "awaiting", n.State == "APPROVED":
		return "◔", "default"
	}
	return "○", "default"
}

// PlanLine is the plan as the strip draws it, in tmux's style syntax: ─ between steps,
// a step's PRs side by side in brackets, ◌ for one not opened yet, and the PR the strip
// names underlined. Each glyph is a range of its own, so a click on it opens that slot;
// the rest is the strip's PR part, whose range the footer opens before the line.
func (m Model) PlanLine() string {
	steps := m.Slots()
	if len(steps) == 0 {
		return ""
	}
	inHand := ""
	if p := m.InHand(); p != nil {
		inHand = p.Key()
	}
	n := 0
	var b strings.Builder
	link := func(s string) { b.WriteString("#[fg=" + planLink + "]" + s) }
	for i, step := range steps {
		if i > 0 {
			link("─")
		}
		if len(step) > 1 {
			link("(")
		}
		for j, s := range step {
			if j > 0 {
				b.WriteString(" ")
			}
			glyph, colour := "◌", planPlanned
			if s.PR != nil {
				glyph, colour = Mark(*s.PR)
			}
			b.WriteString("#[range=user|" + SlotRange(n) + ",fg=" + colour + "]")
			if s.PR != nil && s.PR.Key() == inHand {
				glyph = "#[underscore]" + glyph + "#[nounderscore]"
			}
			b.WriteString(glyph)
			b.WriteString("#[range=user|pr]")
			n++
		}
		if len(step) > 1 {
			link(")")
		}
	}
	b.WriteString("#[fg=default]")
	return b.String()
}

// SetPlan replaces the conversation's plan; no steps clears it. A plan that replaces one
// still under way keeps its PRs, since it is the same work grown or reordered.
func (s Store) SetPlan(steps [][]string) error {
	return s.update(func(m *Model) error {
		text := "Plan cleared"
		switch {
		case len(steps) == 0:
			m.Plan = nil
		case m.Plan != nil && !m.finished():
			m.Plan.Steps = steps
			text = "Plan: " + PlanText(steps)
		default:
			var before []string
			for _, n := range m.all {
				if n.Done() {
					before = append(before, n.Key())
				}
			}
			m.Plan = &Plan{Steps: steps, Before: before}
			text = "Plan: " + PlanText(steps)
		}
		m.History = append([]Entry{{At: time.Now().Unix(), Text: text}}, m.History...)
		if len(m.History) > 300 {
			m.History = m.History[:300]
		}
		return nil
	})
}

// slotTips put each plan slot's tip in tips, under its range: where it is in the plan,
// then its PR's tip, or that it is planned and not opened yet. With no plan, each PR the
// strip lists is a slot of its own.
func (m Model) slotTips(tips map[string]string, offline bool) {
	steps := m.Slots()
	n := 0
	for i, step := range steps {
		where := fmt.Sprintf("PR %d of %d", i+1, len(steps))
		if m.Plan != nil {
			where = fmt.Sprintf("Plan step %d of %d", i+1, len(steps))
		}
		for _, s := range step {
			if s.PR == nil {
				tips[SlotRange(n)] = Tip(where+" · "+s.Repo, "Planned, not opened yet")
			} else {
				tips[SlotRange(n)] = Tip(append([]string{where}, PRTipLines(*s.PR, offline)...)...)
			}
			n++
		}
	}
}
