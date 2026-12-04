package strip

import (
	"encoding/json"
	"fmt"
	"net/url"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"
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

// openWorkReply is a page of OpenWork's answer: n work packages in agent-tools, from AGT-from,
// of total in all.
func openWorkReply(from, n, total int) string {
	var els []string
	for i := from; i < from+n; i++ {
		els = append(els, fmt.Sprintf(`{"displayId":"AGT-%d","subject":"Work %d","_links":{"status":{"title":"New"},"project":{"href":"/api/v3/projects/7"}}}`, i, i))
	}
	return fmt.Sprintf(`{"total":%d,"_embedded":{"elements":[%s]}}`, total, strings.Join(els, ","))
}

// findPath is the call FindWorkPackages makes for a page of every open work package.
func findPath(page int) string {
	f := `[{"status":{"operator":"o","values":[]}}]`
	return "/work_packages?" + url.Values{"pageSize": {"500"}, "offset": {fmt.Sprint(page)}, "filters": {f}, "sortBy": {`[["id","desc"]]`}}.Encode()
}

func TestFindReadsEveryPage(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET " + findPath(1): openWorkReply(0, 500, 502),
		"GET " + findPath(2): openWorkReply(500, 2, 502),
	})
	got, err := FindWorkPackages(Search{Open: true})
	if err != nil {
		t.Fatal(err)
	}
	if len(*calls) != 2 || len(got) != 502 || got[501].Key != "AGT-501" {
		t.Fatalf("%d calls, %d work packages", len(*calls), len(got))
	}
}

// openWorkPath is the call OpenWork makes for a page.
func openWorkPath(page int) string {
	f := `[{"status":{"operator":"o","values":[]}}]`
	return "/work_packages?" + url.Values{"pageSize": {"500"}, "offset": {fmt.Sprint(page)}, "filters": {f},
		"sortBy": {`[["updatedAt","desc"]]`}, "select": {"total,elements/displayId,elements/subject,elements/status,elements/project"}}.Encode()
}

func TestOpenWorkGivesEachItsProjectAndReadsEveryPage(t *testing.T) {
	last := `{"total":502,"_embedded":{"elements":[
		{"displayId":"AGT-500","subject":"Work 500","_links":{"status":{"title":"In progress"},"project":{"href":"/api/v3/projects/7"}}},
		{"displayId":"ANS-1","subject":"Playbook","_links":{"status":{"title":"New"},"project":{"href":"/api/v3/projects/9"}}}]}}`
	calls := fakeWorkPackages(t, map[string]string{
		"GET /projects?pageSize=1000": projectList,
		"GET " + openWorkPath(1):      openWorkReply(0, 500, 502),
		"GET " + openWorkPath(2):      last,
	})
	got, err := OpenWork()
	if err != nil {
		t.Fatal(err)
	}
	if len(*calls) != 3 || len(got) != 502 {
		t.Fatalf("%d calls, %d work packages", len(*calls), len(got))
	}
	if w := got[0]; w.Key != "AGT-0" || w.Subject != "Work 0" || w.Status != "New" || w.Project.Name != "agent-tools" || w.Project.ParentIdentifier != "" {
		t.Fatalf("first: %+v", w)
	}
	if w := got[500]; w.Status != "In progress" {
		t.Fatalf("second page's first: %+v", w)
	}
	if w := got[501]; w.Project.Identifier != "ANS" || w.Project.Parent != "EA" {
		t.Fatalf("a child project's: %+v", w)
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

// Journals, each a project under one top-level project (SES-453), and a top-level
// Agent-Tools that a journal of the same name would clash with at the top.
const journalList = `{"_embedded":{"elements":[
	{"id":20,"identifier":"JOURNALS","name":"Journals","_links":{"parent":{"href":null}}},
	{"id":21,"identifier":"JPP","name":"Pocket","_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}},
	{"id":7,"identifier":"AGT","name":"agent-tools","_links":{"parent":{"href":null}}},
	{"id":22,"identifier":"AGT2","name":"Agent-Tools","_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}]}}`

func TestListedProjectsNameTheirParentAndItsIdentifier(t *testing.T) {
	fakeWorkPackages(t, map[string]string{"GET /projects?pageSize=1000": journalList})
	all, err := ListProjects()
	if err != nil {
		t.Fatal(err)
	}
	got := fmt.Sprint(all)
	if got != "[{AGT agent-tools  } {AGT2 Agent-Tools Journals JOURNALS} {JOURNALS Journals  } {JPP Pocket Journals JOURNALS}]" {
		t.Fatal(got)
	}
}

func TestCreateProjectUnderAParent(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /projects?pageSize=1000": journalList,
		"POST /projects":              `{"identifier":"JTR","name":"Travel"}`,
	})
	p, err := CreateProjectFrom(NewProject{Name: "Travel", Identifier: "JTR", Description: " Trips. ", Parent: "journals"})
	if err != nil || p != (ProjectRow{"JTR", "Travel", "Journals", "JOURNALS"}) {
		t.Fatalf("%+v %v", p, err)
	}
	b, _ := json.Marshal((*calls)[len(*calls)-1].body)
	if string(b) != `{"_links":{"parent":{"href":"/api/v3/projects/20"}},"description":{"format":"markdown","raw":"Trips."},"identifier":"JTR","name":"Travel"}` {
		t.Fatalf("project body %s", b)
	}
	if _, err := CreateProjectFrom(NewProject{Name: "Travel", Parent: "nowhere"}); err == nil || !strings.Contains(err.Error(), `no project "nowhere"`) {
		t.Fatalf("made a project under a parent that isn't there: %v", err)
	}
	if n := len(*calls); (*calls)[n-1].method != "GET" {
		t.Fatal("asked OpenProject to make it anyway")
	}
}

func TestSetProjectMovesItAndChangesItsDescription(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /projects?pageSize=1000": journalList,
		"PATCH /projects/7":           `{"identifier":"AGT","name":"agent-tools"}`,
		"PATCH /projects/21":          `{"identifier":"JPP","name":"Pocket"}`,
		"PATCH /projects/22":          `{"identifier":"AGT2","name":"Agent-Tools"}`,
	})
	last := func() string {
		c := (*calls)[len(*calls)-1]
		b, _ := json.Marshal(c.body)
		return c.method + " " + c.path + " " + string(b)
	}
	p, err := SetProject("agt", ProjectChange{Parent: "Journals", Description: " A journal. "})
	if err != nil || p != (ProjectRow{"AGT", "agent-tools", "Journals", "JOURNALS"}) {
		t.Fatalf("%+v %v", p, err)
	}
	if got := last(); got != `PATCH /projects/7 {"_links":{"parent":{"href":"/api/v3/projects/20"}},"description":{"format":"markdown","raw":"A journal."}}` {
		t.Fatal(got)
	}
	// a description alone leaves the parent where it is, and says it
	p, err = SetProject("JPP", ProjectChange{Description: "Pocket notes."})
	if err != nil || p != (ProjectRow{"JPP", "Pocket", "Journals", "JOURNALS"}) {
		t.Fatalf("%+v %v", p, err)
	}
	if got := last(); got != `PATCH /projects/21 {"description":{"format":"markdown","raw":"Pocket notes."}}` {
		t.Fatal(got)
	}
	p, err = SetProject("JPP", ProjectChange{TopLevel: true})
	if err != nil || p != (ProjectRow{"JPP", "Pocket", "", ""}) {
		t.Fatalf("%+v %v", p, err)
	}
	if got := last(); got != `PATCH /projects/21 {"_links":{"parent":{"href":null}}}` {
		t.Fatal(got)
	}
	// at the top it would share agent-tools' name, which the strip finds a repo's project by
	if _, err := SetProject("AGT2", ProjectChange{TopLevel: true}); err == nil || !strings.Contains(err.Error(), "project AGT,") {
		t.Fatalf("moved to the top beside a project of its name: %v", err)
	}
	for _, c := range []ProjectChange{{}, {Description: " "}, {Parent: "AGT", TopLevel: true}} {
		if _, err := SetProject("JPP", c); err == nil {
			t.Fatalf("changed it with %+v", c)
		}
	}
	for _, c := range []ProjectChange{{Parent: "nowhere"}} {
		if _, err := SetProject("JPP", c); err == nil || !strings.Contains(err.Error(), `no project "nowhere"`) {
			t.Fatalf("moved it under a project that isn't there: %v", err)
		}
	}
	if _, err := SetProject("NOPE", ProjectChange{TopLevel: true}); err == nil {
		t.Fatal("changed a project that isn't there")
	}
}

func TestShowProjectGivesItsParentAndDescription(t *testing.T) {
	calls := fakeWorkPackages(t, map[string]string{
		"GET /projects?pageSize=1000": journalList,
		"GET /projects/21":            `{"identifier":"JPP","name":"Pocket","description":{"format":"markdown","raw":"# Pocket\n\nWhat I carry.\n","html":"<h1>Pocket</h1>"},"_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}`,
		"GET /projects/7":             `{"identifier":"AGT","name":"agent-tools","description":{"raw":null},"_links":{"parent":{"href":null}}}`,
	})
	p, err := ShowProject("pocket")
	if err != nil || p != (ProjectView{"JPP", "Pocket", "Journals", "JOURNALS", "# Pocket\n\nWhat I carry.\n"}) {
		t.Fatalf("%+v %v", p, err)
	}
	if c := (*calls)[len(*calls)-1]; c.method != "GET" || c.path != "/projects/21" {
		t.Fatal(c)
	}
	if p, err := ShowProject("AGT"); err != nil || p != (ProjectView{Identifier: "AGT", Name: "agent-tools"}) {
		t.Fatalf("%+v %v", p, err)
	}
	if _, err := ShowProject("nowhere"); err == nil || !strings.Contains(err.Error(), `no project "nowhere"`) {
		t.Fatal(err)
	}
}

func TestOpenWorkChangedReadsEveryPageAndAsksOnlyForWhatChanged(t *testing.T) {
	t.Setenv("STRIP_TICKETS", "")
	old := openProject
	t.Cleanup(func() { openProject = old })
	var mu sync.Mutex
	var paths []string
	openProject = func(method, path string, body, out any) error {
		mu.Lock()
		paths = append(paths, path)
		mu.Unlock()
		u, _ := url.Parse(path)
		page, _ := strconv.Atoi(u.Query().Get("offset"))
		var els []string
		for i := (page - 1) * 100; i < min(page*100, 250); i++ {
			els = append(els, fmt.Sprintf(`{"displayId":"AGT-%d","updatedAt":"2026-12-0%dT17:04:05Z"}`, i, 1+i%3))
		}
		return json.Unmarshal([]byte(fmt.Sprintf(`{"total":250,"_embedded":{"elements":[%s]}}`, strings.Join(els, ","))), out)
	}
	got, err := OpenWorkChanged(time.Time{})
	if err != nil {
		t.Fatal(err)
	}
	if len(paths) != 3 || len(got) != 250 || !got["AGT-249"].Equal(time.Date(2026, 12, 1, 17, 4, 5, 0, time.UTC)) {
		t.Fatalf("%d calls, %d work packages, AGT-249 %v", len(paths), len(got), got["AGT-249"])
	}
	if f, _ := url.Parse(paths[0]); strings.Contains(f.Query().Get("filters"), "updatedAt") {
		t.Fatalf("with no since, it asked for only some: %s", f.Query().Get("filters"))
	}
	paths = nil
	since := time.Date(2026, 12, 3, 9, 30, 0, 0, time.FixedZone("PST", -8*3600))
	if _, err := OpenWorkChanged(since); err != nil {
		t.Fatal(err)
	}
	f, _ := url.Parse(paths[0])
	var filters []map[string]struct {
		Operator string   `json:"operator"`
		Values   []string `json:"values"`
	}
	json.Unmarshal([]byte(f.Query().Get("filters")), &filters)
	if len(filters) != 2 || filters[1]["updatedAt"].Operator != "<>d" || fmt.Sprint(filters[1]["updatedAt"].Values) != "[2026-12-03T17:30:00Z ]" {
		t.Fatalf("filters %+v", filters)
	}
}
