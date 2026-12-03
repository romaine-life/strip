package strip

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

// The strip an at-claude window takes is its host.Strip's JSON, key for key (AGT-49),
// with the links the copy buttons copy: the PR in hand's and the focused, uncleared work
// package's.
func TestWindowStripIsAtClaudesStrip(t *testing.T) {
	m := Model{
		PRs: []records.Note{{Repo: "r", Number: 1, URL: "https://forgejo/r/pulls/1", State: "CI running"}},
		State: State{
			Tickets: []Ticket{{ID: "AGT-1", Key: "AGT-1", IsCleared: true}, {ID: "AGT-49", Key: "AGT-49"}},
			Focus:   Focus{Ticket: "AGT-49"},
		},
	}
	w := m.Parts(false).ForWindow(m.Links())
	if w.PRURL != "https://forgejo/r/pulls/1" || w.TicketURL != TicketURL(m.Tickets[1]) {
		t.Fatalf("links %q %q", w.PRURL, w.TicketURL)
	}
	all := WindowStrip{"a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", map[string]string{"who": "m"}}
	data, _ := json.Marshal(all)
	var keys map[string]json.RawMessage
	json.Unmarshal(data, &keys)
	got := make([]string, 0, len(keys))
	for k := range keys {
		got = append(got, k)
	}
	slices.Sort(got)
	want := []string{"ci", "followups", "more", "plan", "pr", "pr_colour", "pr_url", "reviews", "ticket", "ticket_url", "tips", "usage", "who"}
	if !slices.Equal(got, want) {
		t.Fatalf("keys %q, want at-claude's %q", got, want)
	}
}

// A name or title from outside can't put a control character, such as an escape
// sequence, on the window's screen: the plain parts come cleaned.
func TestWindowStripHasNoControlCharacters(t *testing.T) {
	m := Model{State: State{Focus: Focus{Person: "nel\x1b[31mson"}}}
	if w := m.Parts(false).ForWindow(m.Links()); strings.ContainsRune(w.Who, 0x1b) {
		t.Fatalf("%q", w.Who)
	}
}

// A tip's lines come cleaned too, keeping the line breaks between them.
func TestWindowStripTipsHaveNoControlCharacters(t *testing.T) {
	w := Parts{Tips: map[string]string{"pr": "one\x1b[31m\ntwo\x07"}}.ForWindow("", "")
	if w.Tips["pr"] != "one [31m\ntwo " {
		t.Fatalf("%q", w.Tips["pr"])
	}
	if (Parts{}).ForWindow("", "").Tips != nil {
		t.Fatal("no tips should send none")
	}
}
