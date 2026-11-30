package strip

import (
	"path/filepath"
	"testing"

	"forgejo.romaine.life/romaine-life/strip-protocol"
	"forgejo.romaine.life/romaine-life/strip-store"
)

// useRecords gives a test its own owner, in this process.
func useRecords(t *testing.T) *stripstore.Store {
	t.Helper()
	store, err := stripstore.Open(filepath.Join(t.TempDir(), "state.db"))
	if err != nil {
		t.Fatal(err)
	}
	records.UseLocal(stripstore.NewServer(store))
	t.Cleanup(func() {
		records.UseLocal(nil)
		store.Close()
	})
	return store
}

func TestConversationIsolationAndClear(t *testing.T) {
	store := useRecords(t)
	for _, n := range []records.Note{
		{Session: "one", Repo: "owner/one", Number: 1, URL: "https://example/one", Updated: 10},
		{Session: "two", Repo: "owner/two", Number: 2, URL: "https://example/two", Updated: 20},
		{Session: "", Repo: "owner/empty", Number: 3, URL: "https://example/empty", Updated: 30},
	} {
		if _, err := store.Note(n); err != nil {
			t.Fatal(err)
		}
	}
	s := Store{t.TempDir(), "one", "codex"}
	m := s.Load()
	if len(m.PRs) != 1 || m.PRs[0].Number != 1 {
		t.Fatalf("wrong conversation: %+v", m.PRs)
	}
	if err := s.update(func(m *Model) error {
		m.Cleared = map[string]int64{"https://example/one": 10}
		return nil
	}); err != nil {
		t.Fatal(err)
	}
	if len(s.Load().PRs) != 0 {
		t.Fatal("dismissed PR reappeared")
	}
}

func TestAConversationIDIsNeverAPath(t *testing.T) {
	if _, err := (Store{t.TempDir(), "../bad", "codex"}).ID(); err == nil {
		t.Fatal("accepted a path as a conversation id")
	}
}

func TestDetailsCacheKeepsAnUpdatedCodexFocus(t *testing.T) {
	useRecords(t)
	s := Store{t.TempDir(), "one", "codex"}
	if err := s.Set(map[string]string{"team": "first"}, &Ticket{ID: "42", Key: "TMUX-42", Seen: 10}); err != nil {
		t.Fatal(err)
	}
	if err := s.Set(map[string]string{"team": "second"}, &Ticket{ID: "43", Key: "TMUX-43", Seen: 20}); err != nil {
		t.Fatal(err)
	}
	if err := s.CacheTicket(Ticket{ID: "42", Key: "TMUX-42", Title: "Fresh details", Seen: 30}); err != nil {
		t.Fatal(err)
	}
	m := s.Load()
	if m.Focus.Ticket != "43" || m.Focus.Team != "second" {
		t.Fatal("details request rolled focus back", m.Focus)
	}
	if m.Tickets[0].Title != "Fresh details" || m.Tickets[0].Seen != 10 {
		t.Fatal("cache changed ticket identity/age or lost details", m.Tickets[0])
	}
}
func TestConcurrentRefreshAndClearKeepDismissal(t *testing.T) {
	useRecords(t)
	s := Store{Home: t.TempDir(), Session: "concurrent", Agent: "codex"}
	if err := s.Set(map[string]string{"team": "panel"}, &Ticket{ID: "42", Key: "TMUX-42"}); err != nil {
		t.Fatal(err)
	}
	errors := make(chan error, 64)
	for i := 0; i < 32; i++ {
		go func() { errors <- s.CacheTicket(Ticket{ID: "42", Key: "TMUX-42", Title: "Refreshed"}) }()
		go func() { errors <- s.Clear("ticket", "42") }()
	}
	for i := 0; i < 64; i++ {
		if err := <-errors; err != nil {
			t.Fatal(err)
		}
	}
	m := s.Load()
	if len(m.Tickets) != 1 || !m.Tickets[0].IsCleared || m.Focus.Ticket != "" || m.Focus.Team != "panel" {
		t.Fatalf("refresh undid dismissal or focus: %+v", m)
	}
}

func TestADeliveringPRShowsWhatItWaitsFor(t *testing.T) {
	m := Model{PRs: []records.Note{{Repo: "o/fzt-terminal", Number: 53, State: "merged", Delivery: "fzt-picker taking fzt-terminal v0.1.135 · usually 4m",
		DeliveryStep: records.StepTaking, DeliverySubject: "fzt-picker ← fzt-terminal v0.1.135", DeliveryUsual: 240}}}
	p := m.Parts(false)
	if p.PR != prIcon+" fzt-terminal #53 \U0001F4E6 fzt-picker ← fzt-terminal v0.1.135 \U0001F501 4m" || p.PRColour != "#FFB454" {
		t.Fatalf("%q %q", p.PR, p.PRColour)
	}
}

// A PR's state and delivery step are icons on the strip, and its own repo isn't named
// twice (AGT-34).
func TestTheStripShowsAPRsStateAsAnIcon(t *testing.T) {
	for _, c := range []struct {
		note records.Note
		want string
	}{
		{records.Note{State: "CI running"}, prIcon + " r #1 \U000023F3"},
		{records.Note{State: "APPROVED"}, prIcon + " r #1 \U0001F44D"},
		{records.Note{State: "wiz 2"}, prIcon + " r #1 wiz 2"},
		{records.Note{State: "merged", Delivery: "delivering"}, prIcon + " r #1 \U0001F69A"},
		{records.Note{State: "merged", Delivery: "releasing r", DeliveryStep: records.StepReleasing, DeliverySubject: "r"}, prIcon + " r #1 \U0001F516"},
		{records.Note{State: "merged", Delivery: "web rolling out on the cluster", DeliveryStep: records.StepRollingOut, DeliverySubject: "web"}, prIcon + " r #1 \U0001F6A2 web"},
		{records.Note{State: "merged", Delivery: "homesvc/nas applying r", DeliveryStep: records.StepApplying, DeliverySubject: "r"}, prIcon + " r #1 \U0001F4BE"},
		// A late step shows the limit it passed before its usual time (AGT-83).
		{records.Note{State: "merged", Delivery: "releasing r · usually 4m", DeliveryStep: records.StepReleasing, DeliverySubject: "r", DeliveryUsual: 240, DeliveryLate: 720}, prIcon + " r #1 \U0001F516 \U000023F0 12m \U0001F501 4m"},
		{records.Note{State: "merged", Delivery: "web rolling out on the cluster", DeliveryStep: records.StepRollingOut, DeliverySubject: "web", DeliveryLate: 1800}, prIcon + " r #1 \U0001F6A2 web \U000023F0 30m"},
		{records.Note{State: "merged", Delivery: "installing tmux v1"}, prIcon + " r #1 \U0001F69A installing tmux v1"},
		{records.Note{State: "CI running", Host: "forgejo"}, prIcon + " r #1 \U000023F3 \U0001F4F4"},
	} {
		c.note.Repo, c.note.Number = "o/r", 1
		if got := (Model{PRs: []records.Note{c.note}}).Parts(true).PR; got != c.want {
			t.Errorf("%+v: %q, want %q", c.note, got, c.want)
		}
	}
}

func TestATicketIsClearedByItsURL(t *testing.T) {
	useRecords(t)
	s := Store{Home: t.TempDir(), Session: "url", Agent: "codex"}
	if err := s.Set(nil, &Ticket{ID: "42", Key: "TMUX-42"}); err != nil {
		t.Fatal(err)
	}
	if err := s.Clear("ticket", TicketURL(Ticket{ID: "42", Key: "TMUX-42"})); err != nil {
		t.Fatal(err)
	}
	if m := s.Load(); len(m.Tickets) != 1 || !m.Tickets[0].IsCleared {
		t.Fatalf("clearing by URL left %+v", m.Tickets)
	}
}
