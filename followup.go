package strip

import (
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"strings"
	"time"
	"unicode/utf8"
)

// FollowUp is a work package this conversation filed for later (AGT-3). Its brief lives
// in OpenProject, in the work package's Brief field, apart from its description: the
// filing agent writes it once and the session spawned for it starts from it. The strip
// keeps only what says where the follow-up stands.
type FollowUp struct {
	ID    string `json:"id"`  // OpenProject's number
	Key   string `json:"key"` // its project-based ID
	Title string `json:"title"`
	// Name is what the session spawned for it is called, in its window and among
	// the other sessions, as the filing agent chose it (ATC-190); none leaves it to at-claude.
	Name string `json:"name,omitempty"`
	// Repo is the repo the work is in, where a session spawned for it opens; Dir is the
	// folder it was filed from, for a repo with no checkout where spawns look.
	Repo  string `json:"repo,omitempty"`
	Dir   string `json:"dir,omitempty"`
	Filed int64  `json:"filed"`
	// Spawned is when a session was started for it, in Window; Session is that
	// conversation's, once its first message arrives.
	Spawned int64  `json:"spawned,omitempty"`
	Window  string `json:"window,omitempty"`
	Session string `json:"session,omitempty"`
	// Status is OpenProject's, as last read or heard; Closed is whether it is a closed one.
	Status string `json:"status,omitempty"`
	Closed bool   `json:"closed,omitempty"`
	// Brief is the Brief field as last read, for the panel; OpenProject holds it.
	Brief string `json:"brief,omitempty"`
}

// The limits a follow-up's words are held to (HOMECFG-218): the filing agent leaves the
// symptom in plain words and nothing of its investigation, so the session that picks it
// up works the problem out itself.
const (
	titleMost       = 120
	descriptionMost = 1000
	briefMost       = 500
	nameMost        = 25
)

// FollowUpRequest is what `tmux-strip followup` asks the filing agent.
type FollowUpRequest struct {
	Title, Description, Brief, Name string
	Repo                            string // "" for the repo Dir is in
	Dir                             string
}

// FollowUpQuestions is what each of the request's words is for, as the tool asks them.
var FollowUpQuestions = [][2]string{
	{"--title", fmt.Sprintf("what's wrong or missing, in a few plain words: the work package's subject (one line, at most %d characters)", titleMost)},
	{"--description", fmt.Sprintf("the symptom as the person would notice it, for the work package's record: what's wrong, not why or how to fix it (at most %d characters)", descriptionMost)},
	{"--brief", fmt.Sprintf("what the session that picks this up reads first: the symptom in two or three plain sentences, written as this conversation speaking and naming the person in the third person, never in their voice (\"Nelson wants…\", not \"I'd like my…\"). No investigation, no proposed fix, no questions for it to settle, no shorthand from this conversation; it works the problem out itself and can look back at this conversation if it needs to (at most %d characters)", briefMost)},
	{"--name", fmt.Sprintf("what the session that picks this up is called, in its window and among the other sessions: lowercase words joined by hyphens, at most %d characters", nameMost)},
}

// Check says what the request is missing or holds too much of, as one message.
func (r FollowUpRequest) Check() error {
	var problems []string
	for _, f := range []struct {
		flag, value string
		most        int
	}{{"--title", r.Title, titleMost}, {"--description", r.Description, descriptionMost}, {"--brief", r.Brief, briefMost}} {
		value := strings.TrimSpace(f.value)
		switch {
		case value == "":
			problems = append(problems, f.flag+" is missing")
		case utf8.RuneCountInString(value) > f.most:
			problems = append(problems, fmt.Sprintf("%s is %d characters; at most %d", f.flag, utf8.RuneCountInString(value), f.most))
		}
	}
	if strings.ContainsAny(strings.TrimSpace(r.Title), "\r\n") {
		problems = append(problems, "--title is more than one line")
	}
	switch name := strings.TrimSpace(r.Name); {
	case name == "":
		problems = append(problems, "--name is missing")
	case len(name) > nameMost || !sessionNameRE.MatchString(name):
		problems = append(problems, fmt.Sprintf("--name %q is not lowercase words joined by hyphens, at most %d characters", name, nameMost))
	}
	if r.Repo != "" && !repoRE.MatchString(r.Repo) {
		problems = append(problems, fmt.Sprintf("--repo %q is not a repo name", r.Repo))
	}
	if len(problems) > 0 {
		return errors.New(strings.Join(problems, "; "))
	}
	return nil
}

// sessionNameRE is a session's name as at-claude takes it (-name).
var sessionNameRE = regexp.MustCompile(`^[a-z0-9]+(-[a-z0-9]+)*$`)

// FollowUpURL is the follow-up's work package.
func FollowUpURL(f FollowUp) string { return TicketURL(Ticket{ID: f.ID, Key: f.Key}) }

// FollowUpName is how the strip and panel name it.
func FollowUpName(f FollowUp) string { return TicketName(Ticket{ID: f.ID, Key: f.Key}) }

// briefField is the API's name for the Brief field on work packages of a schema, such
// as "customField1", looked up rather than written down, since OpenProject numbers its
// custom fields in the order they were made.
func briefField(schema string) (string, error) {
	var fields map[string]json.RawMessage
	if err := openProject("GET", strings.TrimPrefix(schema, "/api/v3"), nil, &fields); err != nil {
		return "", err
	}
	for name, raw := range fields {
		if !strings.HasPrefix(name, "customField") {
			continue
		}
		var field struct {
			Name string `json:"name"`
		}
		if json.Unmarshal(raw, &field) == nil && field.Name == "Brief" {
			return name, nil
		}
	}
	return "", fmt.Errorf("OpenProject has no Brief field on %s (OPADMIN-26)", schema)
}

// taskType is OpenProject's Task, the type every session's work package has.
const taskType = 1

// FileFollowUp files the follow-up in the project named for its repo, with its brief, and
// relates it to the work package the conversation is on, if any.
func FileFollowUp(r FollowUpRequest, parent string) (FollowUp, error) {
	if err := r.Check(); err != nil {
		return FollowUp{}, err
	}
	repo := r.Repo
	if repo == "" {
		repo = repoName(r.Dir)
	}
	project, _, err := projectFor(repo)
	if err != nil {
		return FollowUp{}, err
	}
	field, err := briefField(fmt.Sprintf("/work_packages/schemas/%d-%d", project, taskType))
	if err != nil {
		return FollowUp{}, err
	}
	var wp workPackage
	err = openProject("POST", fmt.Sprintf("/projects/%d/work_packages", project), map[string]any{
		"subject":     strings.TrimSpace(r.Title),
		"description": map[string]string{"format": "markdown", "raw": strings.TrimSpace(r.Description)},
		field:         map[string]string{"format": "markdown", "raw": strings.TrimSpace(r.Brief)},
		"_links":      map[string]any{"type": map[string]string{"href": fmt.Sprintf("/api/v3/types/%d", taskType)}},
	}, &wp)
	if err != nil {
		return FollowUp{}, err
	}
	f := FollowUp{ID: fmt.Sprint(wp.ID), Key: wp.DisplayID, Title: wp.Subject, Repo: repo, Dir: r.Dir, Filed: time.Now().Unix(), Status: wp.Links.Status.Title, Brief: strings.TrimSpace(r.Brief), Name: strings.TrimSpace(r.Name)}
	if parent != "" {
		var related struct{}
		err = openProject("POST", "/work_packages/"+parent+"/relations", map[string]any{
			"type":   "relates",
			"_links": map[string]any{"to": map[string]string{"href": "/api/v3/work_packages/" + f.ID}},
		}, &related)
		if err != nil {
			return f, fmt.Errorf("filed %s, but relating it to %s failed: %w", FollowUpName(f), parent, err)
		}
	}
	return f, nil
}

// FollowUpRead is a follow-up as OpenProject has it now.
type FollowUpRead struct {
	Key, Title, Status, Brief string
	Closed                    bool
}

// ReadFollowUp reads the follow-up's work package, its brief included.
func ReadFollowUp(id string) (FollowUpRead, error) {
	if !ticketRE.MatchString(id) {
		return FollowUpRead{}, notAnID(id, fmt.Errorf("invalid work package id %q", id))
	}
	var wp map[string]json.RawMessage
	if err := openProject("GET", "/work_packages/"+id, nil, &wp); err != nil {
		return FollowUpRead{}, err
	}
	var about struct {
		DisplayID string `json:"displayId"`
		Subject   string `json:"subject"`
		Links     struct {
			Schema struct {
				Href string `json:"href"`
			} `json:"schema"`
		} `json:"_links"`
		Embedded struct {
			Status struct {
				Name     string `json:"name"`
				IsClosed bool   `json:"isClosed"`
			} `json:"status"`
		} `json:"_embedded"`
	}
	raw, err := json.Marshal(wp)
	if err != nil {
		return FollowUpRead{}, err
	}
	if err := json.Unmarshal(raw, &about); err != nil {
		return FollowUpRead{}, err
	}
	read := FollowUpRead{Key: about.DisplayID, Title: about.Subject, Status: about.Embedded.Status.Name, Closed: about.Embedded.Status.IsClosed}
	field, err := briefField(about.Links.Schema.Href)
	if err != nil {
		return read, err
	}
	var brief struct {
		Raw string `json:"raw"`
	}
	if value, ok := wp[field]; ok && string(value) != "null" {
		if err := json.Unmarshal(value, &brief); err != nil {
			return read, err
		}
	}
	read.Brief = strings.TrimSpace(brief.Raw)
	return read, nil
}

// rejected is OpenProject's Rejected status, looked up by its name.
func rejected() (string, error) { return statusHref("Rejected") }

// DropFollowUp closes the follow-up as Rejected, saying it was dropped from the strip.
func DropFollowUp(id string) error {
	if !ticketRE.MatchString(id) {
		return notAnID(id, fmt.Errorf("invalid work package id %q", id))
	}
	status, err := rejected()
	if err != nil {
		return err
	}
	var wp struct {
		LockVersion int `json:"lockVersion"`
	}
	if err := openProject("GET", "/work_packages/"+id, nil, &wp); err != nil {
		return err
	}
	var done struct{}
	if err := openProject("POST", "/work_packages/"+id+"/activities", map[string]any{
		"comment": map[string]string{"raw": "Dropped from the strip: not wanted."},
	}, &done); err != nil {
		return err
	}
	return openProject("PATCH", "/work_packages/"+id, map[string]any{
		"lockVersion": wp.LockVersion,
		"_links":      map[string]any{"status": map[string]string{"href": status}},
	}, &done)
}

// AddFollowUp puts a follow-up the conversation filed on its strip.
func (s Store) AddFollowUp(f FollowUp) error {
	return s.update(func(m *Model) error {
		m.FollowUps = append(m.FollowUps, f)
		m.History = append([]Entry{{At: f.Filed, Text: "Follow-up " + FollowUpName(f) + " filed: " + f.Title, URL: FollowUpURL(f)}}, m.History...)
		return nil
	})
}

// ChangeFollowUp changes the follow-up with id, and says whether the conversation has it.
func (s Store) ChangeFollowUp(id string, change func(*FollowUp, *Model)) (bool, error) {
	found := false
	err := s.update(func(m *Model) error {
		found = false
		for i := range m.FollowUps {
			if m.FollowUps[i].ID == id || m.FollowUps[i].Key == id {
				change(&m.FollowUps[i], m)
				found = true
			}
		}
		return nil
	})
	return found, err
}

// FollowUp is the conversation's follow-up named by id, which can be its OpenProject
// id, its project-based key or its URL as items lists it.
func (m Model) FollowUp(id string) (FollowUp, bool) {
	for _, f := range m.FollowUps {
		if f.ID == id || f.Key == id || FollowUpURL(f) == id {
			return f, true
		}
	}
	return FollowUp{}, false
}

// Learn records where OpenProject says a follow-up stands, and says whether that changed.
func (f *FollowUp) Learn(read FollowUpRead) bool {
	before := *f
	if read.Key != "" {
		f.Key = read.Key
	}
	if read.Title != "" {
		f.Title = read.Title
	}
	f.Status, f.Closed, f.Brief = read.Status, read.Closed, read.Brief
	return *f != before
}

// HearClosed applies an OpenProject event about the work package key to a conversation's
// saved state, and returns the state with it and whether anything changed. The owner
// calls it for every conversation, so it reads only what it needs.
func HearClosed(state []byte, key string, closed bool) ([]byte, bool) {
	var st State
	if len(state) == 0 || json.Unmarshal(state, &st) != nil {
		return state, false
	}
	changed := false
	for i, f := range st.FollowUps {
		if f.Key == key && f.Closed != closed {
			st.FollowUps[i].Closed = closed
			// The event says closed or not, not the status's name; the panel reads it.
			st.FollowUps[i].Status = ""
			changed = true
		}
	}
	if !changed {
		return state, false
	}
	next, err := json.Marshal(st)
	if err != nil {
		return state, false
	}
	return next, true
}

// The follow-up glyphs: one waiting for a session, one a session was started for, and
// one closed. Colour says only that one waits for the person.
const (
	followUpWaiting = "◇"
	followUpSpawned = "◈"
	followUpClosed  = "◆"
	followUpColour  = "#FFB454"
)

// FollowUpRange is the tmux range a click on the nth follow-up reports.
func FollowUpRange(n int) string { return fmt.Sprintf("followup%d", n) }

// ParseFollowUpRange is the follow-up a click names, false for any other part of the strip.
func ParseFollowUpRange(part string) (int, bool) {
	var n int
	if _, err := fmt.Sscanf(part, "followup%d", &n); err != nil || n < 0 || FollowUpRange(n) != part {
		return 0, false
	}
	return n, true
}

// FollowUpLine is the conversation's follow-ups as the strip draws them, in tmux's style
// syntax, each glyph a range of its own so a click opens it; "" with none.
func (m Model) FollowUpLine() string {
	if len(m.FollowUps) == 0 {
		return ""
	}
	var b strings.Builder
	for i, f := range m.FollowUps {
		if i > 0 {
			b.WriteString(" ")
		}
		glyph, colour := followUpWaiting, followUpColour
		switch {
		case f.Closed:
			glyph, colour = followUpClosed, planLink
		case f.Spawned != 0:
			glyph, colour = followUpSpawned, "default"
		}
		b.WriteString("#[range=user|" + FollowUpRange(i) + ",fg=" + colour + "]" + glyph + "#[norange]")
	}
	b.WriteString("#[fg=default]")
	return b.String()
}

// followUpTips put each follow-up's tip in tips, under its range: its work package and
// status, its title, whether a session was started for it, and its repo.
func (m Model) followUpTips(tips map[string]string, now time.Time) {
	for i, f := range m.FollowUps {
		status := f.Status
		switch {
		case status != "":
		case f.Closed:
			status = "closed"
		default:
			status = "open"
		}
		lines := append([]string{"Follow-up " + FollowUpName(f) + " · " + status}, wrapped(f.Title, 3)...)
		switch {
		case f.Closed:
		case f.Spawned != 0 && f.Name != "":
			lines = append(lines, "Session "+f.Name+" started "+clockAt(time.Unix(f.Spawned, 0), now))
		case f.Spawned != 0:
			lines = append(lines, "Session started "+clockAt(time.Unix(f.Spawned, 0), now))
		default:
			lines = append(lines, "Waiting for a session")
		}
		if f.Repo != "" {
			lines = append(lines, "Repo: "+f.Repo)
		}
		tips[FollowUpRange(i)] = Tip(lines...)
	}
}
