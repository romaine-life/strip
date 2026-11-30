package strip

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestAFollowUpIsRefusedWithWhatItLacksOrHoldsTooMuchOf(t *testing.T) {
	err := FollowUpRequest{Title: "Two\nlines", Brief: strings.Repeat("b", briefMost+1), Name: "Not A Name"}.Check()
	if err == nil {
		t.Fatal("a follow-up with no description was accepted")
	}
	for _, want := range []string{"--description is missing", "--brief is 501 characters; at most 500", "--title is more than one line", `--name "Not A Name" is not lowercase words`} {
		if !strings.Contains(err.Error(), want) {
			t.Fatalf("%q doesn't say %q", err, want)
		}
	}
	if err := (FollowUpRequest{Title: "t", Description: "d", Brief: "b", Name: "strip-misses-a-thing"}).Check(); err != nil {
		t.Fatal(err)
	}
}

// The brief goes in the field OpenProject calls Brief, whatever its number, apart from
// the description, and the follow-up is related to the conversation's work package.
func TestFilingPutsTheBriefInItsOwnFieldAndRelatesItToTheConversationsWorkPackage(t *testing.T) {
	t.Setenv("STRIP_TICKETS", "")
	var calls []call
	old := openProject
	t.Cleanup(func() { openProject = old })
	openProject = func(method, path string, body, out any) error {
		c := call{method: method, path: path}
		if body != nil {
			b, _ := json.Marshal(body)
			json.Unmarshal(b, &c.body)
		}
		calls = append(calls, c)
		reply := `{}`
		switch {
		case path == "/projects?pageSize=1000":
			reply = `{"_embedded":{"elements":[{"id":7,"name":"agent-tools","_links":{"parent":{"href":null}}}]}}`
		case path == "/work_packages/schemas/7-1":
			reply = `{"subject":{"name":"Subject"},"customField3":{"name":"Other"},"customField9":{"name":"Brief"}}`
		case path == "/projects/7/work_packages":
			reply = `{"id":501,"displayId":"AGT-9","subject":"Strip misses a thing","_links":{"status":{"title":"New"}}}`
		}
		return json.Unmarshal([]byte(reply), out)
	}
	f, err := FileFollowUp(FollowUpRequest{Title: "Strip misses a thing", Description: "The record.", Brief: "The brief.", Name: "strip-misses-a-thing", Dir: repo(t)}, "3248")
	if err != nil {
		t.Fatal(err)
	}
	if f.ID != "501" || f.Key != "AGT-9" || f.Repo != "agent-tools" || f.Brief != "The brief." || f.Name != "strip-misses-a-thing" || f.Status != "New" {
		t.Fatalf("%+v", f)
	}
	var post, relate *call
	for i := range calls {
		switch calls[i].path {
		case "/projects/7/work_packages":
			post = &calls[i]
		case "/work_packages/3248/relations":
			relate = &calls[i]
		}
	}
	if post == nil || relate == nil {
		t.Fatalf("filed or related nothing: %+v", calls)
	}
	brief, _ := post.body["customField9"].(map[string]any)
	description, _ := post.body["description"].(map[string]any)
	if brief["raw"] != "The brief." || description["raw"] != "The record." || post.body["customField3"] != nil {
		t.Fatalf("%+v", post.body)
	}
	to, _ := relate.body["_links"].(map[string]any)["to"].(map[string]any)
	if relate.body["type"] != "relates" || to["href"] != "/api/v3/work_packages/501" {
		t.Fatalf("%+v", relate.body)
	}
}

func TestOpenProjectSayingAWorkPackageClosedChangesOnlyThatFollowUp(t *testing.T) {
	state, _ := json.Marshal(State{FollowUps: []FollowUp{{ID: "1", Key: "AGT-1", Status: "New"}, {ID: "2", Key: "AGT-2"}}})
	next, changed := HearClosed(state, "AGT-1", true)
	if !changed {
		t.Fatal("no change")
	}
	var st State
	json.Unmarshal(next, &st)
	if !st.FollowUps[0].Closed || st.FollowUps[0].Status != "" || st.FollowUps[1].Closed {
		t.Fatalf("%+v", st.FollowUps)
	}
	if _, changed := HearClosed(next, "AGT-1", true); changed {
		t.Fatal("hearing the same again changed it")
	}
	if _, changed := HearClosed(next, "OTHER-1", true); changed {
		t.Fatal("another work package changed it")
	}
}

func TestEachFollowUpIsAGlyphTheStripCanOpen(t *testing.T) {
	m := Model{State: State{FollowUps: []FollowUp{{ID: "1"}, {ID: "2", Spawned: 5}, {ID: "3", Spawned: 5, Closed: true}}}}
	line := m.FollowUpLine()
	for i, glyph := range []string{followUpWaiting, followUpSpawned, followUpClosed} {
		if !strings.Contains(line, "range=user|"+FollowUpRange(i)+",") || !strings.Contains(line, glyph) {
			t.Fatalf("follow-up %d isn't %s with its range: %q", i, glyph, line)
		}
	}
	if n, ok := ParseFollowUpRange(FollowUpRange(2)); !ok || n != 2 {
		t.Fatal(n, ok)
	}
	if _, ok := ParseFollowUpRange("slot2"); ok {
		t.Fatal("a plan slot read as a follow-up")
	}
	if got := m.Parts(false).FollowUps; got != line {
		t.Fatalf("the strip's follow-ups %q, want %q", got, line)
	}
	if (Model{}).FollowUpLine() != "" {
		t.Fatal("no follow-ups drew something")
	}
}

// items lists a follow-up by its URL, so the commands that take one find it by that too.
func TestAFollowUpIsFoundByItsURLAsWellAsItsIDAndKey(t *testing.T) {
	m := Model{State: State{FollowUps: []FollowUp{{ID: "162", Key: "ATC-162"}}}}
	for _, name := range []string{"162", "ATC-162", FollowUpURL(m.FollowUps[0])} {
		if f, ok := m.FollowUp(name); !ok || f.ID != "162" {
			t.Fatalf("%q found %+v, %v", name, f, ok)
		}
	}
	if _, ok := m.FollowUp("https://openproject.home.romaine.life/wp/ATC-163"); ok {
		t.Fatal("another work package's URL found the follow-up")
	}
}
