package strip

import (
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

type call struct {
	method, path string
	body         map[string]any
}

// fakeOpenProject answers as OpenProject would, with the given top-level projects. A
// work machine's STRIP_TICKETS=linear would send the strip to Linear instead.
func fakeOpenProject(t *testing.T, projects string) *[]call {
	t.Setenv("STRIP_TICKETS", "")
	t.Setenv(SessionProjectEnv, "")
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
		reply := `{"id":2718,"displayId":"HOMECFG-199","subject":"Told by OpenProject"}`
		if path == "/projects?pageSize=1000" {
			reply = projects
		} else if path == "/projects" {
			reply = `{"id":77}`
		}
		return json.Unmarshal([]byte(reply), out)
	}
	return calls
}

// repo is a clone of a repo called agent-tools, in a folder called something else.
func repo(t *testing.T) string {
	dir := t.TempDir()
	for _, args := range [][]string{{"init", "-q"}, {"remote", "add", "origin", "https://example.test/owner/agent-tools.git"}} {
		if out, err := exec.Command("git", append([]string{"-C", dir}, args...)...).CombinedOutput(); err != nil {
			t.Fatal(err, string(out))
		}
	}
	return dir
}

func TestSessionTicketGoesInTheRepoProjectNotASubprojectOfTheName(t *testing.T) {
	calls := fakeOpenProject(t, `{"_embedded":{"elements":[
		{"id":1,"name":"agent-tools","_links":{"parent":{"href":"/api/v3/projects/9"}}},
		{"id":2,"name":"Agent-Tools","_links":{"parent":{"href":null}}}]}}`)
	cwd := repo(t)
	message := strings.Repeat("x", 130) + "\nsecond line"
	ticket, project, err := OpenSessionTicket("session-1", cwd, "  "+message+"  ")
	if err != nil {
		t.Fatal(err)
	}
	if ticket.Key != "HOMECFG-199" || project != "Agent-Tools" {
		t.Fatal(ticket, project)
	}
	last := (*calls)[len(*calls)-1]
	if last.path != "/projects/2/work_packages" || len([]rune(last.body["subject"].(string))) != 120 {
		t.Fatal(last)
	}
	raw := last.body["description"].(map[string]any)["raw"].(string)
	if !strings.Contains(raw, "session session-1") || !strings.Contains(raw, "\n> second line") {
		t.Fatal(raw)
	}
}

func TestSessionWithNoProjectMakesOne(t *testing.T) {
	calls := fakeOpenProject(t, `{"_embedded":{"elements":[]}}`)
	if _, _, err := OpenSessionTicket("session-1", repo(t), "hello"); err != nil {
		t.Fatal(err)
	}
	if len(*calls) != 3 || (*calls)[1].body["name"] != "agent-tools" || (*calls)[2].path != "/projects/77/work_packages" {
		t.Fatal(*calls)
	}
	if got := repoName(t.TempDir()); got != "" {
		t.Fatalf("a folder outside any repo got a repo name: %q", got)
	}
}

func TestNamedWorkPackagesAreListedOnce(t *testing.T) {
	fakeOpenProject(t, "")
	useRecords(t)
	s := Store{t.TempDir(), "one", "claude"}
	line := func(role, text string) string {
		b, _ := json.Marshal(map[string]any{"type": role, "message": map[string]any{"content": text}})
		return string(b) + "\n"
	}
	file := filepath.Join(t.TempDir(), "t.jsonl")
	os.WriteFile(file, []byte(line("user", "see https://openproject.home.romaine.life/work_packages/2718, #42 and https://openproject.romaine.life/wp/AGT-1")+
		line("assistant", "that is https://openproject.home.romaine.life/wp/HOMECFG-199")), 0600)
	if changed, err := s.NoteTranscript("", file); err != nil || !changed {
		t.Fatal(changed, err)
	}
	m := s.Load()
	if len(m.Tickets) != 1 || m.Tickets[0].ID != "2718" || m.Tickets[0].Key != "HOMECFG-199" || m.Tickets[0].Title != "Told by OpenProject" {
		t.Fatalf("%+v", m.Tickets)
	}
	if changed, err := s.NoteTranscript("", file); err != nil || changed {
		t.Fatal("read the same text twice", changed, err)
	}
	if err := s.Clear("ticket", "2718"); err != nil {
		t.Fatal(err)
	}
	f, _ := os.OpenFile(file, os.O_APPEND|os.O_WRONLY, 0600)
	fmt.Fprint(f, line("assistant", "back to https://openproject.home.romaine.life/wp/HOMECFG-199"))
	f.Close()
	if _, err := s.NoteTranscript("", file); err != nil {
		t.Fatal(err)
	}
	if s.Load().Tickets[0].IsCleared {
		t.Fatal("naming a cleared work package again did not list it")
	}
}

// A work machine lists the Linear issues the chat links, and no work package link.
func TestAWorkMachineListsLinearIssuesNamedInTheChat(t *testing.T) {
	useRecords(t)
	t.Setenv("STRIP_TICKETS", "linear")
	defer func(old func(string) (*Ticket, error)) { ReadLinearTicket = old }(ReadLinearTicket)
	var asked []string
	ReadLinearTicket = func(id string) (*Ticket, error) {
		asked = append(asked, id)
		return &Ticket{ID: id, Title: "Told by Linear"}, nil
	}
	s := Store{t.TempDir(), "one", "claude"}
	b, _ := json.Marshal(map[string]any{"type": "user", "message": map[string]any{"content": "see https://linear.app/stellarus/issue/PE-1234/some-title, PE-99 and https://openproject.home.romaine.life/work_packages/2718"}})
	file := filepath.Join(t.TempDir(), "t.jsonl")
	os.WriteFile(file, append(b, '\n'), 0600)
	if changed, err := s.NoteTranscript("", file); err != nil || !changed {
		t.Fatal(changed, err)
	}
	if m := s.Load(); len(m.Tickets) != 1 || m.Tickets[0].ID != "PE-1234" || m.Tickets[0].Title != "Told by Linear" || len(asked) != 1 {
		t.Fatalf("%+v asked %v", m.Tickets, asked)
	}
}

func TestSetByProjectIDMergesTheRowNamedThatWay(t *testing.T) {
	useRecords(t)
	s := Store{t.TempDir(), "one", "claude"}
	if err := s.update(func(m *Model) error {
		m.State = State{Tickets: []Ticket{{ID: "HOMECFG-199", Seen: 5}, {ID: "9", Seen: 6}}}
		return nil
	}); err != nil {
		t.Fatal(err)
	}
	got := Ticket{ID: "2718", Key: "HOMECFG-199", Seen: 7}
	if err := s.Set(map[string]string{"ticket": "HOMECFG-199"}, &got); err != nil {
		t.Fatal(err)
	}
	m := s.Load()
	if len(m.Tickets) != 2 || m.Tickets[0].ID != "2718" || m.Tickets[1].ID != "9" || m.Focus.Ticket != "2718" {
		t.Fatalf("%+v %+v", m.Tickets, m.Focus)
	}
}

// Only the conversation's own work package closing marks it closed, and the person's next
// message or the work package reopening takes the mark off.
func TestOwnWorkPackageClosingMarksTheConversationUntilTheNextMessage(t *testing.T) {
	useRecords(t)
	s := Store{t.TempDir(), "one", "claude"}
	own := Ticket{ID: "77", Key: "ATC-106"}
	if err := s.NoteStatus(own, true); err != nil || s.Load().Closed != "" {
		t.Fatalf("a conversation with no work package was marked: %v %q", err, s.Load().Closed)
	}
	if err := s.Set(map[string]string{"ticket": own.ID}, &own); err != nil {
		t.Fatal(err)
	}
	if s.NoteStatus(Ticket{ID: "78", Key: "AGT-26"}, true); s.Load().Closed != "" {
		t.Fatalf("another work package closing marked it: %q", s.Load().Closed)
	}
	if s.NoteStatus(own, true); s.Load().Closed != "ATC-106" {
		t.Fatalf("its own closing: %q", s.Load().Closed)
	}
	if s.NoteStatus(own, false); s.Load().Closed != "" {
		t.Fatalf("reopened: %q", s.Load().Closed)
	}
	s.NoteStatus(own, true)
	if err := s.ClearClosed(); err != nil || s.Load().Closed != "" {
		t.Fatalf("the next message: %v %q", err, s.Load().Closed)
	}
}

// A session at-claude opens for a journal files its entry in the journal's project, a
// child of Journals, wherever the repo it runs in (SES-453).
func TestSessionProjectEnvFilesInTheNamedProject(t *testing.T) {
	calls := fakeOpenProject(t, `{"_embedded":{"elements":[
		{"id":2,"identifier":"AGT","name":"agent-tools","_links":{"parent":{"href":null}}},
		{"id":20,"identifier":"JOURNALS","name":"Journals","_links":{"parent":{"href":null}}},
		{"id":21,"identifier":"JPP","name":"Pocket","_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}]}}`)
	for _, named := range []string{"JPP", " jpp ", "pocket"} {
		t.Setenv(SessionProjectEnv, named)
		ticket, project, err := OpenSessionTicket("session-1", repo(t), "today")
		if err != nil || ticket.Key != "HOMECFG-199" || project != "Pocket" {
			t.Fatal(named, ticket, project, err)
		}
		if last := (*calls)[len(*calls)-1]; last.path != "/projects/21/work_packages" {
			t.Fatal(named, last)
		}
	}
	// a project it doesn't have is an error, never the repo's project instead
	*calls = nil
	t.Setenv(SessionProjectEnv, "JNOPE")
	if _, _, err := OpenSessionTicket("session-1", repo(t), "today"); err == nil || !strings.Contains(err.Error(), SessionProjectEnv) || !strings.Contains(err.Error(), `"JNOPE"`) {
		t.Fatal(err)
	}
	if len(*calls) != 1 || (*calls)[0].method != "GET" {
		t.Fatal("filed or made a project anyway", *calls)
	}
	// set but blank is not set
	t.Setenv(SessionProjectEnv, "  ")
	if _, project, err := OpenSessionTicket("session-1", repo(t), "today"); err != nil || project != "agent-tools" {
		t.Fatal(project, err)
	}
}
