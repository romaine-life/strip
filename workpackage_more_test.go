package strip

import (
	"encoding/json"
	"net/url"
	"strings"
	"testing"
)

const projectList = `{"_embedded":{"elements":[
	{"id":3,"identifier":"SES","name":"Sessions","_links":{"parent":{"title":null}}},
	{"id":7,"identifier":"AGT","name":"agent-tools","_links":{"parent":{"title":null}}},
	{"id":9,"identifier":"ANS","name":"ansible","_links":{"parent":{"href":"/api/v3/projects/1","title":"EA"}}}]}}`

func TestCreateFilesInTheNamedProjectAsATask(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /projects?pageSize=1000":    projectList,
		"GET /projects/7/types":          `{"_embedded":{"elements":[{"name":"Task","_links":{"self":{"href":"/api/v3/types/1"}}},{"name":"Bug","_links":{"self":{"href":"/api/v3/types/7"}}}]}}`,
		"POST /projects/7/work_packages": `{"id":42,"displayId":"AGT-13","subject":"Tools"}`,
	})
	got, err := CreateWorkPackage(NewWorkPackage{Project: "agt", Subject: " Tools ", Description: "Why."})
	if err != nil || got.Key != "AGT-13" {
		t.Fatalf("%+v %v", got, err)
	}
	b, _ := json.Marshal((*calls)[len(*calls)-1].body)
	for _, want := range []string{`"subject":"Tools"`, `"/api/v3/types/1"`, `"raw":"Why."`} {
		if !strings.Contains(string(b), want) {
			t.Fatalf("the new work package doesn't hold %s: %s", want, b)
		}
	}
	if _, err := CreateWorkPackage(NewWorkPackage{Project: "AGT", Subject: "x", Type: "Epic"}); err == nil || !strings.Contains(err.Error(), "Task, Bug") {
		t.Fatalf("err = %v, want the types there are", err)
	}
	for _, n := range []NewWorkPackage{{Project: "AGT"}, {Project: "AGT", Subject: "two\nlines"}, {Subject: "no project"}} {
		if _, err := CreateWorkPackage(n); err == nil {
			t.Fatalf("%+v was filed", n)
		}
	}
}

func TestRelateLinksTheNumbersOfBoth(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /work_packages/SES-120": `{"id":3348}`,
		"GET /work_packages/AGT-12":  `{"id":3389}`,
	})
	if already, err := RelateWorkPackages("SES-120", "AGT-12", ""); err != nil || already {
		t.Fatal(already, err)
	}
	c := (*calls)[len(*calls)-1]
	b, _ := json.Marshal(c.body)
	if c.method != "POST" || c.path != "/work_packages/3348/relations" || !strings.Contains(string(b), `"type":"relates"`) || !strings.Contains(string(b), "/api/v3/work_packages/3389") {
		t.Fatalf("%s %s %s", c.method, c.path, b)
	}
}

func TestRelateALinkThatExistsIsAlreadyTrueOrNamesTheOtherKind(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /work_packages/AGT-63": `{"id":10}`,
		"GET /work_packages/AGT-58": `{"id":20}`,
		"GET /work_packages/10/relations": `{"_embedded":{"elements":[
			{"type":"follows","reverseType":"precedes","_links":{"from":{"href":"/api/v3/work_packages/20"},"to":{"href":"/api/v3/work_packages/10"}}}]}}`,
	})
	if already, err := RelateWorkPackages("AGT-63", "AGT-58", "precedes"); err != nil || !already {
		t.Fatal(already, err)
	}
	if _, err := RelateWorkPackages("AGT-63", "AGT-58", "relates"); err == nil || !strings.Contains(err.Error(), "AGT-63 already precedes AGT-58") {
		t.Fatalf("err = %v", err)
	}
	for _, c := range *calls {
		if c.method == "POST" {
			t.Fatalf("posted %s though the link exists", c.path)
		}
	}
}

// The link is found from either side and deleted by its own ID; no link is an error.
func TestUnrelateDeletesTheLinkWhicheverSideMadeIt(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /work_packages/ATC-220": `{"id":10}`,
		"GET /work_packages/ATC-208": `{"id":20}`,
		"GET /work_packages/AGT-1":   `{"id":30}`,
		"GET /work_packages/10/relations": `{"_embedded":{"elements":[
			{"id":7,"type":"relates","reverseType":"relates","_links":{"from":{"href":"/api/v3/work_packages/10"},"to":{"href":"/api/v3/work_packages/99"}}},
			{"id":8,"type":"duplicated","reverseType":"duplicates","_links":{"from":{"href":"/api/v3/work_packages/20"},"to":{"href":"/api/v3/work_packages/10"}}}]}}`,
	})
	if kind, err := UnrelateWorkPackages("ATC-220", "ATC-208"); err != nil || kind != "duplicates" {
		t.Fatal(kind, err)
	}
	if c := (*calls)[len(*calls)-1]; c.method != "DELETE" || c.path != "/relations/8" {
		t.Fatalf("%s %s", c.method, c.path)
	}
	*calls = nil
	if _, err := UnrelateWorkPackages("ATC-220", "AGT-1"); err == nil || !strings.Contains(err.Error(), "ATC-220 and AGT-1 aren't linked") {
		t.Fatalf("err = %v", err)
	}
	for _, c := range *calls {
		if c.method == "DELETE" {
			t.Fatalf("deleted %s with no link between them", c.path)
		}
	}
}

func TestFindFiltersByWhatItWasGiven(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /projects?pageSize=1000": projectList,
		"GET /statuses":               statusList,
	})
	if _, err := FindWorkPackages(Search{Project: "AGT", Status: "closed", Text: "strip"}); err != nil {
		t.Fatal(err)
	}
	last := (*calls)[len(*calls)-1].path
	q, _ := url.ParseQuery(strings.TrimPrefix(last, "/work_packages?"))
	f := q.Get("filters")
	for _, want := range []string{`"project":{"operator":"=","values":["7"]}`, `"status":{"operator":"=","values":["12"]}`, `"search":{"operator":"**","values":["strip"]}`} {
		if !strings.Contains(f, want) {
			t.Fatalf("filters %s don't hold %s", f, want)
		}
	}
	if _, err := FindWorkPackages(Search{Open: true}); err != nil {
		t.Fatal(err)
	}
	last = (*calls)[len(*calls)-1].path
	if q, _ := url.ParseQuery(strings.TrimPrefix(last, "/work_packages?")); q.Get("filters") != `[{"status":{"operator":"o","values":[]}}]` {
		t.Fatalf("open search = %s", q.Get("filters"))
	}
}

func TestProjectsAreListedByNameWithTheirParent(t *testing.T) {
	fakeWorkPackages(t, map[string]string{"GET /projects?pageSize=1000": projectList})
	all, err := ListProjects()
	if err != nil {
		t.Fatal(err)
	}
	if len(all) != 3 || all[0].Identifier != "AGT" || all[1].Parent != "EA" || all[2].Name != "Sessions" {
		t.Fatalf("%+v", all)
	}
}

func TestCreateProjectAndEditComment(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{"POST /projects": `{"identifier":"NB","name":"nas-backup"}`})
	p, err := CreateProject(" nas-backup ", "NB", "")
	if err != nil || p.Identifier != "NB" {
		t.Fatalf("%+v %v", p, err)
	}
	b, _ := json.Marshal((*calls)[0].body)
	if string(b) != `{"identifier":"NB","name":"nas-backup"}` {
		t.Fatalf("project body %s", b)
	}
	if _, err := CreateProject(" ", "", ""); err == nil {
		t.Fatal("a project with no name was made")
	}
	if err := EditComment(6730, "Fixed."); err != nil {
		t.Fatal(err)
	}
	c := (*calls)[len(*calls)-1]
	b, _ = json.Marshal(c.body)
	if c.method != "PATCH" || c.path != "/activities/6730" || string(b) != `{"comment":"Fixed."}` {
		t.Fatalf("%s %s %s", c.method, c.path, b)
	}
	if err := EditComment(0, "x"); err == nil {
		t.Fatal("a comment with no number was edited")
	}
}

func TestRenameProjectRefusesANameAnotherProjectHas(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /projects?pageSize=1000": projectList,
		"PATCH /projects/7":           `{"identifier":"AGT","name":"agents"}`,
	})
	p, err := RenameProject("AGT", " agents ")
	if err != nil || p.Name != "agents" || p.Identifier != "AGT" {
		t.Fatalf("%+v %v", p, err)
	}
	c := (*calls)[len(*calls)-1]
	b, _ := json.Marshal(c.body)
	if c.method != "PATCH" || c.path != "/projects/7" || string(b) != `{"name":"agents"}` {
		t.Fatalf("%s %s %s", c.method, c.path, b)
	}
	// its own name in another case is a rename, not a clash
	if _, err := RenameProject("agent-tools", "Agent-Tools"); err != nil {
		t.Fatal(err)
	}
	if _, err := RenameProject("AGT", "sessions"); err == nil || !strings.Contains(err.Error(), "SES") {
		t.Fatalf("took the name of project SES: %v", err)
	}
	// ANS has a parent, and the strip only matches top-level projects
	if _, err := RenameProject("AGT", "ansible"); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{" ", "two\nlines"} {
		if _, err := RenameProject("AGT", name); err == nil {
			t.Fatalf("renamed to %q", name)
		}
	}
	if _, err := RenameProject("NOPE", "x"); err == nil {
		t.Fatal("renamed a project that isn't there")
	}
}
