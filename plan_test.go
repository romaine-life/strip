package strip

import (
	"fmt"
	"slices"
	"strings"
	"testing"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

func TestPlanArgumentsAreStepsOfRepos(t *testing.T) {
	steps, err := ParsePlan([]string{"agent-tools", "at-tmux+romaine-life/shell-config-profile-home", "at-tmux"})
	if err != nil {
		t.Fatal(err)
	}
	if fmt.Sprint(steps) != "[[agent-tools] [at-tmux romaine-life/shell-config-profile-home] [at-tmux]]" {
		t.Fatal(steps)
	}
	if PlanText(steps) != "agent-tools → (at-tmux + romaine-life/shell-config-profile-home) → at-tmux" {
		t.Fatal(PlanText(steps))
	}
	for _, bad := range []string{"", "a+", "a b", "#1", "a/b/c"} {
		if _, err := ParsePlan([]string{bad}); err == nil {
			t.Errorf("accepted %q", bad)
		}
	}
}

func pr(repo string, number int, state string, opened int64) records.Note {
	return records.Note{Repo: repo, Number: number, State: state, URL: fmt.Sprintf("https://x/%s/%d", repo, number), Opened: opened, Updated: opened}
}

// slotNames is a plan's slots as "repo#n", "repo" for one not opened.
func slotNames(m Model) string {
	var steps []string
	for _, step := range m.Slots() {
		var row []string
		for _, s := range step {
			if s.PR == nil {
				row = append(row, s.Repo)
			} else {
				row = append(row, fmt.Sprintf("%s#%d", s.PR.Repo, s.PR.Number))
			}
		}
		steps = append(steps, strings.Join(row, " "))
	}
	return strings.Join(steps, " | ")
}

func TestPRsFillTheirReposSlotsInTheOrderOpened(t *testing.T) {
	earlier := pr("o/at-tmux", 1, "merged", 10)
	prs := []records.Note{
		pr("o/at-tmux", 6, "CI running", 300),
		pr("o/agent-tools", 3, "merged", 100),
		pr("o/other", 9, "awaiting", 400),
		pr("o/at-tmux", 5, "awaiting", 200),
		earlier,
	}
	m := Model{all: prs, PRs: prs, State: State{Plan: &Plan{
		Steps:  [][]string{{"agent-tools"}, {"at-tmux", "shell-config-profile-home"}, {"at-tmux"}},
		Before: []string{earlier.Key()},
	}}}
	if got := slotNames(m); got != "o/agent-tools#3 | o/at-tmux#5 shell-config-profile-home | o/at-tmux#6 | o/other#9" {
		t.Fatal(got)
	}
	// A PR dismissed from the strip still holds its slot, but doesn't join the end.
	m.Cleared = map[string]int64{prs[1].URL: 1000, prs[2].URL: 1000}
	if got := slotNames(m); got != "o/agent-tools#3 | o/at-tmux#5 shell-config-profile-home | o/at-tmux#6" {
		t.Fatal(got)
	}
}

func TestWithNoPlanEachPRIsAStep(t *testing.T) {
	prs := []records.Note{pr("o/b", 2, "CI running", 20), pr("o/a", 1, "merged", 10)}
	m := Model{all: prs, PRs: prs}
	if got := slotNames(m); got != "o/a#1 | o/b#2" {
		t.Fatal(got)
	}
	if (Model{}).PlanLine() != "" {
		t.Fatal("a conversation with no PRs and no plan drew a plan line")
	}
}

func TestAMarkFillsAsThePRGoesAndSaysWhenItNeedsSomeone(t *testing.T) {
	for _, c := range []struct {
		n             records.Note
		glyph, colour string
	}{
		{records.Note{State: "draft"}, "○", "default"},
		{records.Note{State: "CI running"}, "○", "default"},
		{records.Note{State: "awaiting"}, "◔", "default"},
		{records.Note{State: "APPROVED"}, "◔", "default"},
		{records.Note{State: "merged", Delivery: "releasing at-tmux", DeliveryStage: records.StageRelease}, "◑", "default"},
		{records.Note{State: "merged", Delivery: "delivering"}, "◑", "default"},
		{records.Note{State: "merged", Release: records.CheckRunning}, "◑", "default"},
		{records.Note{State: "merged", Delivery: "at-home-tools taking agent-tools v1", DeliveryStage: records.StageDownstream}, "◕", "default"},
		{records.Note{State: "merged", Delivery: "installing tmux v1", DeliveryStage: records.StageInstall}, "◕", "default"},
		{records.Note{State: "merged", Delivery: "web rolling out on the cluster", DeliveryStage: records.StageCluster}, "◕", "default"},
		{records.Note{State: "merged", Delivery: "homesvc/nas applying nas-backup", DeliveryStage: records.StageApply}, "◕", "default"},
		{records.Note{State: "merged"}, "●", "default"},
		{records.Note{State: "merged", Release: records.CheckPassed}, "●", "default"},
		{records.Note{State: "CI failed"}, "×", planFailed},
		{records.Note{State: "merged", Release: records.CheckFailed}, "×", planFailed},
		{records.Note{State: "merged", Release: records.CheckFailed, Delivered: true}, "●", "default"},
		{records.Note{State: "conflict"}, "!", planAttention},
		{records.Note{State: "changes req."}, "!", planAttention},
		{records.Note{State: "awaiting", Problem: "Forgejo refused the merge"}, "!", planAttention},
		{records.Note{State: "merged", Delivery: "releasing at-tmux", Problem: "its release failed"}, "!", planAttention},
		{records.Note{State: "closed"}, "×", planLink},
	} {
		if glyph, colour := Mark(c.n); glyph != c.glyph || colour != c.colour {
			t.Errorf("%+v: %s %s, want %s %s", c.n, glyph, colour, c.glyph, c.colour)
		}
	}
}

func TestThePlanLineUnderlinesThePRInHand(t *testing.T) {
	done, failed := pr("o/a", 1, "merged", 10), pr("o/b", 2, "CI failed", 20)
	failed.Updated = 50
	m := Model{all: []records.Note{done, failed}, PRs: []records.Note{failed, done}, State: State{Plan: &Plan{
		Steps: [][]string{{"a"}, {"b", "c"}, {"d"}},
	}}}
	want := "#[range=user|slot0,fg=default]●#[range=user|pr]#[fg=#8A9199]─#[fg=#8A9199](" +
		"#[range=user|slot1,fg=#F07178]#[underscore]×#[nounderscore]#[range=user|pr] " +
		"#[range=user|slot2,fg=#5C6773]◌#[range=user|pr]#[fg=#8A9199])#[fg=#8A9199]─" +
		"#[range=user|slot3,fg=#5C6773]◌#[range=user|pr]#[fg=default]"
	if got := m.PlanLine(); got != want {
		t.Fatalf("\n got %s\nwant %s", got, want)
	}
	if got := m.Parts(false).Plan; got != want {
		t.Fatalf("the strip's plan %q", got)
	}
}

func TestTheWorkPackageShowsByItsIDAlone(t *testing.T) {
	ticket := Ticket{ID: "1", Key: "TMUX-170", Title: "Strip plan"}
	m := Model{State: State{Focus: Focus{Ticket: "TMUX-170"}, Tickets: []Ticket{ticket}}}
	if got := m.Parts(false).Ticket; got != ticketIcon+" TMUX-170" {
		t.Fatal(got)
	}
}

func TestSettingAPlanKeepsItsWorkAndLeavesEarlierWorkOut(t *testing.T) {
	store := useRecords(t)
	note := func(n records.Note) {
		n.Session = "plan"
		if _, err := store.Note(n); err != nil {
			t.Fatal(err)
		}
	}
	note(pr("o/a", 1, "merged", 10))     // earlier work, finished
	note(pr("o/a", 2, "CI running", 20)) // still open: part of this work
	s := Store{Home: t.TempDir(), Session: "plan", Agent: "claude"}
	if err := s.SetPlan([][]string{{"a"}, {"b"}}); err != nil {
		t.Fatal(err)
	}
	m := s.Load()
	if got := slotNames(m); got != "o/a#2 | b" {
		t.Fatal(got)
	}
	if !strings.HasPrefix(m.History[0].Text, "Plan: a → b") {
		t.Fatal(m.History[0])
	}
	// Growing the plan under way keeps what it had left out.
	note(pr("o/b", 3, "CI running", 30))
	if err := s.SetPlan([][]string{{"a"}, {"b"}, {"c"}}); err != nil {
		t.Fatal(err)
	}
	if got := slotNames(s.Load()); got != "o/a#2 | o/b#3 | c" {
		t.Fatal(got)
	}
	// A plan whose every PR finished gives way to a new one with none of them.
	note(pr("o/a", 2, "merged", 20))
	note(pr("o/b", 3, "merged", 30))
	note(pr("o/c", 4, "closed", 40))
	if err := s.SetPlan([][]string{{"a"}}); err != nil {
		t.Fatal(err)
	}
	m = s.Load()
	if got := slotNames(m); got != "a" || !slices.Contains(m.Plan.Before, pr("o/c", 4, "", 0).Key()) {
		t.Fatal(got, m.Plan.Before)
	}
	if err := s.SetPlan(nil); err != nil {
		t.Fatal(err)
	}
	if m = s.Load(); m.Plan != nil || m.History[0].Text != "Plan cleared" {
		t.Fatal(m.Plan, m.History[0])
	}
}

func TestAClickOnAGlyphNamesItsSlot(t *testing.T) {
	a, b := pr("o/a", 1, "merged", 10), pr("o/c", 2, "CI running", 20)
	m := Model{all: []records.Note{a, b}, PRs: []records.Note{b, a}, State: State{Plan: &Plan{
		Steps: [][]string{{"a"}, {"b", "c"}},
	}}}
	for n, want := range []string{"o/a#1", "b", "o/c#2"} {
		s, ok := m.Slot(n)
		got := s.Repo
		if s.PR != nil {
			got = fmt.Sprintf("%s#%d", s.PR.Repo, s.PR.Number)
		}
		if !ok || got != want {
			t.Errorf("slot %d: %s %v, want %s", n, got, ok, want)
		}
	}
	if _, ok := m.Slot(3); ok {
		t.Error("a slot past the line")
	}
	if _, ok := m.Slot(-1); ok {
		t.Error("a slot before the line")
	}
	if n, ok := ParseSlotRange(SlotRange(12)); !ok || n != 12 {
		t.Error(n, ok)
	}
	for _, other := range []string{"pr", "ticket", "slot", "slot1x", "slot-1", "slot01"} {
		if _, ok := ParseSlotRange(other); ok {
			t.Errorf("%q read as a slot", other)
		}
	}
	if len(SlotRange(9999)) > 15 {
		t.Error("tmux keeps 15 characters of a range's name")
	}
}

func TestWithAPlanThePRInHandIsOneOfItsOwn(t *testing.T) {
	earlier, mine := pr("o/x", 9, "merged", 5), pr("o/a", 1, "CI running", 10)
	earlier.Updated = 100 // touched since, so the conversation's newest
	m := Model{all: []records.Note{earlier, mine}, PRs: []records.Note{earlier, mine}, State: State{Plan: &Plan{
		Steps: [][]string{{"a"}, {"b"}}, Before: []string{earlier.Key()},
	}}}
	if p := m.Parts(false); p.PR != prIcon+" a #1 \U000023F3" || !p.HasPR {
		t.Fatalf("%q", p.PR)
	}
	m.all, m.PRs = []records.Note{earlier}, []records.Note{earlier}
	if p := m.Parts(false); p.PR != "" || p.HasPR || m.InHand() != nil {
		t.Fatalf("a plan with nothing opened named %q", p.PR)
	}
	m.Plan = nil
	if p := m.Parts(false); p.PR != prIcon+" x #9 \U0001F7E3" {
		t.Fatalf("with no plan: %q", p.PR)
	}
}
