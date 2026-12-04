package strip

import (
	"maps"
	"slices"
	"strings"
	"testing"
	"time"
	"unicode/utf8"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

// tipNow is the moment the sample strip is read at, in a zone of its own so the tips'
// clock times don't hang on the PC's.
var tipNow = time.Date(2026, 12, 3, 14, 30, 0, 0, time.FixedZone("PST", -8*3600))

// sampleStrip is a conversation with a plan of two steps, the first's PR in hand with CI
// running, a follow-up a session was started for, a finished review, usage on the
// subscription and CI busy.
func sampleStrip() Model {
	pr := records.Note{Host: "forgejo.romaine.life", Repo: "romaine-life/strip", Number: 42, URL: "https://forgejo.romaine.life/romaine-life/strip/pulls/42",
		Title: "Strip tooltips: the tip text for each part of the strip", State: "CI running", Updated: tipNow.Unix(),
		Checks: []records.Check{{Name: "build", State: records.CheckPassed}, {Name: "test", State: records.CheckRunning}, {Name: "lint", State: records.CheckPassed}}}
	m := Model{PRs: []records.Note{pr}, all: []records.Note{pr}}
	m.Focus = Focus{Person: "nelson", Team: "strip tooltips", Ticket: "ATC-271"}
	m.Tickets = []Ticket{{ID: "ATC-271", Key: "ATC-271", Title: "Hovering any part of the strip shows a tooltip, and a click keeps it"}}
	m.Tickets[0].Info.Status, m.Tickets[0].Info.Project = "In progress", "at-claude"
	m.Plan = &Plan{Steps: [][]string{{"strip"}, {"strip-owner"}}}
	m.FollowUps = []FollowUp{{ID: "900", Key: "STR-3", Title: "The Rust crate's strip has no tooltips yet", Status: "New",
		Spawned: tipNow.Add(-40 * time.Minute).Unix(), Name: "strip-tips-rust", Repo: "strip"}}
	m.Reviews = []Review{{ID: "r1", Started: tipNow.Add(-time.Hour).Unix(), Ended: tipNow.Add(-50 * time.Minute).Unix(),
		Proposal: "Tips travel in WindowStrip, keyed by range name\nmore", Answer: "Fits\n\nThe strip's composer is where..."}}
	m.Usage = &Usage{ContextTokens: 105_000, ContextWindow: 200_000, Compactions: 1, CostUSD: 3.21, Observed: tipNow.Unix(),
		Message: &MessageSpend{USD: 0.5, Calls: 12, PerCallUSD: 0.041, CarryingUSD: 0.02},
		Account: &Account{Email: "nelson@example.com", SubscriptionType: "max"}}
	m.Limits = &Limits{FiveHour: &Window{Utilization: 42, ResetsAt: tipNow.Add(150 * time.Minute)},
		SevenDay: &Window{Utilization: 63.4, ResetsAt: tipNow.Add(3*24*time.Hour - 5*time.Hour)}}
	m.CI = &records.CILoad{Observed: tipNow.Unix(), Jobs: []records.CIJob{
		{Repo: "romaine-life/strip", Name: "test", Status: "running", RunsOn: []string{"ubuntu-latest"}},
		{Repo: "romaine-life/at-claude", Name: "build", Status: "waiting", RunsOn: []string{"windows"}, Seen: tipNow.Add(-12 * time.Minute).Unix()},
	}, Queue: []records.QueuedPR{{Repo: "romaine-life/pr", Number: 7, Title: "x", URL: "u"}}}
	return m
}

// Each part's tip says what it is and its detail, and none says what a click does.
func TestTipsOfASampleStrip(t *testing.T) {
	want := map[string]string{
		"who":       "The conversation is for nelson\nTheme: strip tooltips",
		"ticket":    "Work package ATC-271 · In progress\nHovering any part of the strip shows a tooltip, and a click\nkeeps it\nProject: at-claude",
		"pr":        "strip #42 · CI running\nStrip tooltips: the tip text for each part of the strip\nCI: 1 running, 2 passed\nRunning: test",
		"slot0":     "Plan step 1 of 2\nstrip #42 · CI running\nStrip tooltips: the tip text for each part of the strip\nCI: 1 running, 2 passed\nRunning: test",
		"slot1":     "Plan step 2 of 2 · strip-owner\nPlanned, not opened yet",
		"followup0": "Follow-up STR-3 · New\nThe Rust crate's strip has no tooltips yet\nSession strip-tips-rust started 1:50pm\nRepo: strip",
		"reviews":   "1 architecture review asked for\nLatest: Fits\nOn: Tips travel in WindowStrip, keyed by range name",
		"usage": "Context: 105k of 200k tokens, compacted 1 time\nThe conversation has cost $3.21\n" +
			"Latest message: 12 calls at 4.1¢ each, +2.0¢ carrying\n5-hour limit: 42% used, resets 5pm\n" +
			"Weekly limit: 63% used, resets Sun 9:30am\nSigned in as nelson@example.com · max",
		"ci": "Forgejo CI: 1 running, 1 waiting\nLinux · running · strip test\nWindows · waiting since 2:18pm · at-claude build\nMerge queue: pr #7",
	}
	got := sampleStrip().Tips(false, tipNow)
	for _, k := range slices.Sorted(maps.Keys(got)) {
		if got[k] != want[k] {
			t.Errorf("%s:\n%s\nwant\n%s", k, got[k], want[k])
		}
	}
	if !slices.Equal(slices.Sorted(maps.Keys(got)), slices.Sorted(maps.Keys(want))) {
		t.Errorf("tips for %q, want %q", slices.Sorted(maps.Keys(got)), slices.Sorted(maps.Keys(want)))
	}
	for k, tip := range got {
		lines := strings.Split(tip, "\n")
		if len(lines) > TipLines {
			t.Errorf("%s has %d lines", k, len(lines))
		}
		for _, l := range lines {
			if utf8.RuneCountInString(l) > TipWidth || strings.Contains(l, "#[") || strings.Contains(strings.ToLower(l), "click") && k != "ticket" {
				t.Errorf("%s: %q", k, l)
			}
		}
	}
}

// The parts carry the tips, and the window's strip takes them.
func TestPartsCarryTips(t *testing.T) {
	m := sampleStrip()
	w := m.Parts(false).ForWindow(m.Links())
	if !strings.HasPrefix(w.Tips[PRRange], "strip #42 · CI running\n") || w.Tips[TicketRange] == "" || w.Tips[CIRange] == "" {
		t.Fatalf("%q", w.Tips)
	}
}

// A tip is at most TipLines lines of TipWidth, each cleaned and its spaces run together,
// with empty lines left out; wrapped text breaks between words and cuts its last line.
func TestTipBounds(t *testing.T) {
	if got := Tip("a\x1b[1m  b", "", "1", "2", "3", "4", "5", "6"); got != "a [1m b\n1\n2\n3\n4\n5" {
		t.Fatalf("%q", got)
	}
	if got := Tip(strings.Repeat("x", 70)); got != strings.Repeat("x", 59)+"…" {
		t.Fatalf("%q", got)
	}
	lines := wrapped(strings.Repeat("word ", 40), 2)
	if len(lines) != 2 || lines[0] != strings.TrimSpace(strings.Repeat("word ", 12)) || !strings.HasSuffix(lines[1], "…") || utf8.RuneCountInString(lines[1]) != TipWidth {
		t.Fatalf("%q", lines)
	}
	if got := wrapped("short title", 2); !slices.Equal(got, []string{"short title"}) {
		t.Fatalf("%q", got)
	}
}

// With no PR in hand and no work package, the tips say so; with a work package the
// conversation hasn't read, its ID.
func TestTipsWithNothingInHand(t *testing.T) {
	var m Model
	tips := m.Tips(false, tipNow)
	if tips[PRRange] != "No PR in hand" || tips[TicketRange] != "No work package" || tips[WhoRange] != "The conversation is for nelson" {
		t.Fatalf("%q", tips)
	}
	if len(tips) != 3 {
		t.Fatalf("tips for parts the strip doesn't draw: %q", tips)
	}
	m.Focus.Ticket = "AGT-9"
	if got := m.Tips(false, tipNow)[TicketRange]; got != "Work package AGT-9" {
		t.Fatalf("%q", got)
	}
}

// A PR's tip names what stops it, its delivery, its failed checks and its place in line,
// and says when its state may be behind.
func TestPRTipLines(t *testing.T) {
	failed := records.Note{Host: "f", Repo: "o/r", Number: 3, Title: "t", State: "CI failed", Queue: "2nd in line, behind #41",
		Checks: []records.Check{{Name: "lint", State: records.CheckFailed}, {Name: "test", State: records.CheckFailed}, {Name: "build", State: records.CheckPassed}}}
	if got := Tip(PRTipLines(failed, true)...); got != "r #3 · CI failed · may be behind\nt\nCI: 2 failed, 1 passed\nFailed: lint, test\nMerge queue: 2nd in line, behind #41" {
		t.Fatalf("%q", got)
	}
	delivering := records.Note{Host: "f", Repo: "o/r", Number: 3, Title: "t", State: "merged", Delivery: "releasing at-tmux",
		DeliveryLate: 1800, DeliveryUsual: 240, Problem: "the release's install failed"}
	if got := Tip(PRTipLines(delivering, true)...); got != "r #3 · merged, delivering\nt\nProblem: the release's install failed\nDelivering: releasing at-tmux · late, past 30m · usually 4m" {
		t.Fatalf("%q", got)
	}
	for state, words := range map[string]string{"awaiting": "awaiting review", "APPROVED": "approved", "changes req.": "changes requested",
		"conflict": "conflicts with its base", "closed": "closed without merging", "draft": "draft"} {
		if got := StateWords(records.Note{State: state}); got != words {
			t.Errorf("%s: %q", state, got)
		}
	}
	if got := StateWords(records.Note{State: "merged", Delivered: true}); got != "merged and delivered" {
		t.Errorf("%q", got)
	}
	if got := StateWords(records.Note{State: "merged", Release: records.CheckFailed}); got != "merged, release failed" {
		t.Errorf("%q", got)
	}
	if got := deliveryWords(records.Note{Delivery: "delivering"}); got != "Delivering" {
		t.Errorf("%q", got)
	}
}

// With no plan, each PR the strip lists is a slot, counted as a PR.
func TestSlotTipsWithNoPlan(t *testing.T) {
	m := Model{PRs: []records.Note{{Repo: "o/a", Number: 1, State: "awaiting", Opened: 1, Updated: 1}, {Repo: "o/b", Number: 2, State: "draft", Opened: 2, Updated: 1}}}
	tips := map[string]string{}
	m.slotTips(tips, false)
	if tips["slot0"] != "PR 1 of 2\na #1 · awaiting review" || tips["slot1"] != "PR 2 of 2\nb #2 · draft" {
		t.Fatalf("%q", tips)
	}
}

// A follow-up's tip says whether it waits for a session or is closed.
func TestFollowUpTips(t *testing.T) {
	m := Model{State: State{FollowUps: []FollowUp{{Key: "A-1", Title: "one"}, {Key: "A-2", Title: "two", Closed: true, Spawned: 1},
		{Key: "A-3", Title: "three", Spawned: tipNow.Add(-48 * time.Hour).Unix()}}}}
	tips := map[string]string{}
	m.followUpTips(tips, tipNow)
	if tips["followup0"] != "Follow-up A-1 · open\none\nWaiting for a session" || tips["followup1"] != "Follow-up A-2 · closed\ntwo" ||
		tips["followup2"] != "Follow-up A-3 · open\nthree\nSession started Tue 2:30pm" {
		t.Fatalf("%q", tips)
	}
}

// The reviews tip says where the latest review stands.
func TestReviewTip(t *testing.T) {
	defer func(old func(int) bool) { Alive = old }(Alive)
	Alive = func(pid int) bool { return pid == 1 }
	for _, c := range []struct {
		r    Review
		want string
	}{
		{Review{Pid: 1, Step: "reading strip.go", Proposal: "p"}, "Latest is running: reading strip.go"},
		{Review{Pid: 2, Proposal: "p"}, "Latest never finished"},
		{Review{Ended: 1, Stopped: true, Proposal: "p"}, "Latest was stopped"},
		{Review{Ended: 1, Error: "it timed out", Proposal: "p"}, "Latest failed: it timed out"},
		{Review{Ended: 1, Answer: "**Conflicts**\nbecause", Proposal: "p"}, "Latest: Conflicts"},
	} {
		m := Model{State: State{Reviews: []Review{{Ended: 1, Answer: "Fits"}, c.r}}}
		if got := m.reviewTip(); got != "2 architecture reviews asked for\n"+c.want+"\nOn: p" {
			t.Errorf("%q", got)
		}
	}
}

// The usage tip says what it can: limits alone, an account with no 5-hour window, a
// window whose reset has passed, and claude billed to the API key.
func TestUsageTip(t *testing.T) {
	if got := UsageTip(nil, nil, tipNow); got != "" {
		t.Fatalf("%q", got)
	}
	l := &Limits{SevenDay: &Window{Utilization: 99.6, ResetsAt: tipNow.Add(-time.Hour)}}
	if got := UsageTip(nil, l, tipNow); got != "5-hour limit: none on this account\nWeekly limit: started again 1:30pm, not read since" {
		t.Fatalf("%q", got)
	}
	u := &Usage{ContextTokens: 950, ContextWindow: 1_000_000, CostUSD: 0.5, PriorUSD: 1, APIKey: true, Account: &Account{APIKeySource: "ANTHROPIC_API_KEY"}}
	if got := UsageTip(u, nil, tipNow); got != "Context: 950 of 1M tokens\nThe conversation has cost $1.50\nBilled to the API key, from ANTHROPIC_API_KEY" {
		t.Fatalf("%q", got)
	}
}

// The balance tip says the amount and whether it reloads, that the newest read failed
// (never the reader's error, which is for its log), and when there is nothing to show, why.
func TestBalanceTip(t *testing.T) {
	for _, c := range []struct {
		b    *Balance
		want string
	}{
		{nil, "API key balance: not read yet"},
		{&Balance{SignedOut: true}, "API key balance: the Console sign-in is gone"},
		{&Balance{SignedOut: true, Observed: 1, Cents: 250}, "API key balance: the Console sign-in is gone\nLast read: $2.50"},
		{&Balance{Observed: 1, Cents: 1234, AutoReload: true}, "API key balance: $12.34\nAuto-reload is on"},
		{&Balance{Observed: 1, Cents: 500, Failed: "navigate: net::ERR_TIMED_OUT"}, "API key balance: $5.00\nAuto-reload is off\nThe newest read failed"},
	} {
		if got := BalanceTip(c.b); got != c.want {
			t.Errorf("%q, want %q", got, c.want)
		}
	}
	m := Model{State: State{Usage: &Usage{APIKey: true}}}
	if got := m.Tips(false, tipNow)[BalanceRange]; got != "API key balance: not read yet" {
		t.Fatalf("%q", got)
	}
}

// The CI tip lists as many jobs as fit and how many more there are, and says when the
// reading may be behind, never with strip-owner's error, which is for its log.
func TestCITip(t *testing.T) {
	l := &records.CILoad{Observed: tipNow.Add(-5 * time.Minute).Unix(), Failed: tipNow.Unix(), Error: "dial tcp 10.0.0.5:443: i/o timeout"}
	for i := range 6 {
		l.Jobs = append(l.Jobs, records.CIJob{Repo: "o/r", Name: string(rune('a' + i)), Status: "running", RunsOn: []string{"ubuntu-latest"}})
	}
	want := "Forgejo CI: 6 running, 0 waiting\nLinux · running · r a\nLinux · running · r b\nLinux · running · r c\nand 3 more\nAs of 5m ago; reading it since failed"
	if got := CITip(l, tipNow, false); got != want {
		t.Fatalf("%q", got)
	}
	idle := &records.CILoad{Observed: tipNow.Unix(), Queue: []records.QueuedPR{{Repo: "o/r", Number: 1}}}
	if got := CITip(idle, tipNow, true); got != "Forgejo CI: nothing running or waiting\nMerge queue: r #1\nMay be behind: strip-owner can't hear Forgejo" {
		t.Fatalf("%q", got)
	}
	if got := CITip(&records.CILoad{Failed: 1, Error: "no route"}, tipNow, false); got != "Forgejo CI: not read yet, the read failed" {
		t.Fatalf("%q", got)
	}
	if (Model{}).Tips(false, tipNow)[CIRange] != "" {
		t.Fatal("a CI tip with no CI part")
	}
}
