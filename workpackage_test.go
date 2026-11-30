package strip

import (
	"encoding/json"
	"strings"
	"testing"
)

// fakeWorkPackages answers the calls work-item-management makes, from replies by path, and keeps them.
func fakeWorkPackages(t *testing.T, replies map[string]string) *[]call {
	t.Helper()
	t.Setenv("STRIP_TICKETS", "")
	calls := &[]call{}
	old := openProject
	t.Cleanup(func() { openProject = old })
	openProject = func(method, path string, body, out any) error {
		c := call{method: method, path: path}
		if body != nil {
			b, _ := json.Marshal(body)
			json.Unmarshal(b, &c.body)
		}
		*calls = append(*calls, c)
		reply, ok := replies[method+" "+path]
		if !ok {
			reply = `{}`
		}
		if out == nil {
			return nil
		}
		return json.Unmarshal([]byte(reply), out)
	}
	return calls
}

const statusList = `{"_embedded":{"elements":[
	{"name":"New","_links":{"self":{"href":"/api/v3/statuses/1"}}},
	{"name":"Closed","_links":{"self":{"href":"/api/v3/statuses/12"}}},
	{"name":"Rejected","_links":{"self":{"href":"/api/v3/statuses/14"}}}]}}`

func TestShowGivesTheBriefAndNamedCommentsOnly(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /work_packages/AGT-9": `{"id":501,"displayId":"AGT-9","subject":"Strip misses a thing",
			"description":{"raw":"The record."},"customField9":{"raw":"The brief."},
			"_links":{"status":{"title":"New"},"project":{"title":"agent-tools"},"type":{"title":"Task"},
				"assignee":{"href":null},"schema":{"href":"/api/v3/work_packages/schemas/7-1"}}}`,
		"GET /work_packages/schemas/7-1": `{"customField9":{"name":"Brief"}}`,
		"GET /work_packages/AGT-9/activities": `{"_embedded":{"elements":[
			{"comment":{"raw":""},"createdAt":"2026-11-12T09:00:00Z","_links":{"user":{"href":"/api/v3/users/40"}}},
			{"comment":{"raw":"First."},"createdAt":"2026-11-12T09:01:00Z","_links":{"user":{"href":"/api/v3/users/40"}}},
			{"comment":{"raw":"Second."},"createdAt":"2026-11-12T09:02:00Z","_links":{"user":{"href":"/api/v3/users/40"}}}]}}`,
		"GET /users/40": `{"name":"Machine nelsonpc"}`,
	})
	v, err := ShowWorkPackage("AGT-9", true)
	if err != nil {
		t.Fatal(err)
	}
	text := v.String()
	for _, want := range []string{"AGT-9  Strip misses a thing", "https://openproject.home.romaine.life/wp/AGT-9",
		"Status: New · Assignee: nobody", "Description:\nThe record.", "Brief:\nThe brief.",
		"Comments (2):", "Machine nelsonpc:\nFirst.", "Second."} {
		if !strings.Contains(text, want) {
			t.Fatalf("show doesn't hold %q:\n%s", want, text)
		}
	}
	users := 0
	for _, c := range *calls {
		if c.path == "/users/40" {
			users++
		}
	}
	if users != 1 {
		t.Fatalf("the author was read %d times, want once", users)
	}

	without, err := ShowWorkPackage("AGT-9", false)
	if err != nil || without.Comments != nil || strings.Contains(without.String(), "Comments") {
		t.Fatalf("comments shown unasked: %v %q", err, without.String())
	}
}

func TestShowNamesEachLinkFromThisSide(t *testing.T) {
	fakeWorkPackages(t, map[string]string{
		"GET /work_packages/AGT-9": `{"id":501,"displayId":"AGT-9","subject":"Strip misses a thing"}`,
		"GET /work_packages/501/relations": `{"_embedded":{"elements":[
			{"type":"blocks","reverseType":"blocked_by","_links":{
				"from":{"href":"/api/v3/work_packages/501","title":"Strip misses a thing"},
				"to":{"href":"/api/v3/work_packages/600","title":"Release the strip"}}},
			{"type":"follows","reverseType":"precedes","_links":{
				"from":{"href":"/api/v3/work_packages/700","title":"Follow-up"},
				"to":{"href":"/api/v3/work_packages/501","title":"Strip misses a thing"}}}]}}`,
		"GET /work_packages/600": `{"displayId":"AGT-20"}`,
		"GET /work_packages/700": `{"displayId":"SES-4"}`,
	})
	v, err := ShowWorkPackage("AGT-9", false)
	if err != nil {
		t.Fatal(err)
	}
	if want := "\nRelations:\nblocks AGT-20  Release the strip\nprecedes SES-4  Follow-up\n"; !strings.Contains(v.String(), want) {
		t.Fatalf("show doesn't hold %q:\n%s", want, v.String())
	}
}

func TestSetNamesTheStatusAndProjectAndSendsTheLockVersion(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /statuses":               statusList,
		"GET /projects?pageSize=1000": `{"_embedded":{"elements":[{"id":3,"identifier":"SES","name":"Sessions"},{"id":7,"identifier":"AGT","name":"agent-tools"}]}}`,
		"GET /work_packages/SES-5":    `{"lockVersion":4}`,
		"PATCH /work_packages/SES-5":  `{"id":9,"displayId":"AGT-13","subject":"Tools","_links":{"status":{"title":"Closed"},"project":{"title":"agent-tools"}},"_embedded":{"status":{"isClosed":true}}}`,
	})
	got, closed, err := SetWorkPackage("SES-5", WorkPackageChange{Subject: " Tools ", Status: "closed", Project: "agent-tools"})
	if err != nil {
		t.Fatal(err)
	}
	if got.Key != "AGT-13" || got.Info.Status != "Closed" || !closed {
		t.Fatalf("%+v", got)
	}
	patch := (*calls)[len(*calls)-1]
	b, _ := json.Marshal(patch.body)
	for _, want := range []string{`"lockVersion":4`, `"subject":"Tools"`, `"/api/v3/statuses/12"`, `"/api/v3/projects/7"`} {
		if !strings.Contains(string(b), want) {
			t.Fatalf("the change doesn't hold %s: %s", want, b)
		}
	}
	if strings.Contains(string(b), "description") {
		t.Fatalf("an unchanged description was sent: %s", b)
	}
}

func TestSetRefusesWhatItCantName(t *testing.T) {
	fakeWorkPackages(t, map[string]string{"GET /statuses": statusList, "GET /projects?pageSize=1000": `{"_embedded":{"elements":[]}}`})
	if _, _, err := SetWorkPackage("AGT-9", WorkPackageChange{Status: "Done"}); err == nil || !strings.Contains(err.Error(), "New, Closed, Rejected") {
		t.Fatalf("err = %v, want the statuses there are", err)
	}
	if _, _, err := SetWorkPackage("AGT-9", WorkPackageChange{Project: "nowhere"}); err == nil || !strings.Contains(err.Error(), "no project") {
		t.Fatalf("err = %v", err)
	}
	if _, _, err := SetWorkPackage("AGT-9", WorkPackageChange{}); err == nil {
		t.Fatal("an empty change was sent")
	}
	if _, _, err := SetWorkPackage("agt 9", WorkPackageChange{Subject: "x"}); err == nil {
		t.Fatal("a malformed id was sent")
	}
}

func TestCommentIsMarkdownAndNeverEmpty(t *testing.T) {
	calls := fakeWorkPackages(t, nil)
	if err := CommentWorkPackage("AGT-9", "  \n "); err == nil {
		t.Fatal("an empty comment was sent")
	}
	if err := CommentWorkPackage("AGT-9", "Done.\n"); err != nil {
		t.Fatal(err)
	}
	c := (*calls)[len(*calls)-1]
	b, _ := json.Marshal(c.body)
	if c.method != "POST" || c.path != "/work_packages/AGT-9/activities" || string(b) != `{"comment":{"format":"markdown","raw":"Done."}}` {
		t.Fatalf("%s %s %s", c.method, c.path, b)
	}
}
