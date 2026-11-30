package strip

import (
	"slices"
	"testing"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

// Beyond follows merge-queue's links from the shown PR to the front, keeping only what the
// conversation doesn't hold, and names what has no read yet; a link the records lack ends
// the line, and a loop ends too.
func TestBeyondFollowsTheLineToItsFront(t *testing.T) {
	pr := func(n, ahead string, read bool) records.Note {
		p := records.Note{URL: "u" + n, Ahead: ahead}
		if read {
			p.Head = "h"
		}
		return p
	}
	recorded := map[string]records.Note{"u1": pr("1", "", true), "u2": pr("2", "u1", false), "u9": pr("9", "u9", true)}
	lookup := func(url string) (records.Note, bool) { n, ok := recorded[url]; return n, ok }
	urls := func(ns []records.Note) (out []string) {
		for _, n := range ns {
			out = append(out, n.URL)
		}
		return out
	}

	m := Model{PRs: []records.Note{pr("3", "u2", true)}}
	others, missing := m.Beyond("u3", lookup)
	if !slices.Equal(urls(others), []string{"u2", "u1"}) || !slices.Equal(missing, []string{"u2"}) {
		t.Fatalf("others %v, missing %v", urls(others), missing)
	}
	others, missing = m.Beyond("u5", lookup)
	if len(others) != 0 || !slices.Equal(missing, []string{"u5"}) {
		t.Fatalf("a PR the records lack: others %v, missing %v", urls(others), missing)
	}
	if others, _ = m.Beyond("u9", lookup); !slices.Equal(urls(others), []string{"u9"}) {
		t.Fatalf("a loop: %v", urls(others))
	}
	if n, ok := (Model{PRs: m.PRs, Others: others}).Find("u9"); !ok || n.URL != "u9" {
		t.Fatalf("Find misses Others: %v", n)
	}
}
