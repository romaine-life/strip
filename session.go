package strip

import (
	"fmt"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"time"

	authclient "forgejo.romaine.life/romaine-life/auth-client"
	"forgejo.romaine.life/romaine-life/transcript"
)

// Where a session opened outside any repo files its work package (OPADMIN-12).
const catchAll = "Sessions"

// A work package link; a bare #42 is left alone, since PR numbers look the same.
var linkRE = regexp.MustCompile(regexp.QuoteMeta(strings.TrimPrefix(authclient.OpenProjectURL, "https://")) + `/(?:projects/[^/\s]+/)?(?:work_packages|wp)/([0-9]{1,7}|[A-Z][A-Z0-9_]{0,9}-[0-9]{1,7})\b`)

// A Linear issue link, on a work machine (LinearTickets); a bare key is left alone, since
// the chat names repos' keys and notes that aren't its tickets.
var linearLinkRE = regexp.MustCompile(`linear\.app/[a-z0-9-]+/issue/([A-Z][A-Z0-9]{0,9}-[0-9]{1,7})\b`)

func limit(s string, n int) string {
	r := []rune(s)
	if len(r) <= n {
		return s
	}
	return string(r[:n-1]) + "…"
}

// repoName is the repo a folder is in, by its origin's name (a workspace clone's folder
// is its branch), else its top folder; "" outside a repo.
func repoName(cwd string) string {
	git := func(args ...string) string {
		out, err := exec.Command("git", append([]string{"-c", "safe.directory=*", "-C", cwd}, args...)...).Output()
		if err != nil {
			return ""
		}
		return strings.TrimSpace(string(out))
	}
	if origin := strings.TrimRight(git("remote", "get-url", "origin"), "/"); origin != "" {
		return strings.TrimSuffix(origin[strings.LastIndexAny(origin, `/:\`)+1:], ".git")
	}
	if top := git("rev-parse", "--show-toplevel"); top != "" {
		return filepath.Base(top)
	}
	return ""
}

// projectFor is the top-level project named for the repo (OPADMIN-12: one flat project
// per repo), made the first time a session opens in a repo without one.
func projectFor(repo string) (int, string, error) {
	name := repo
	if name == "" {
		name = catchAll
	}
	var all struct {
		Embedded struct {
			Elements []struct {
				ID    int    `json:"id"`
				Name  string `json:"name"`
				Links struct {
					Parent struct {
						Href string `json:"href"`
					} `json:"parent"`
				} `json:"_links"`
			} `json:"elements"`
		} `json:"_embedded"`
	}
	if err := openProject("GET", "/projects?pageSize=1000", nil, &all); err != nil {
		return 0, "", err
	}
	for _, p := range all.Embedded.Elements {
		if p.Links.Parent.Href == "" && strings.EqualFold(p.Name, name) {
			return p.ID, p.Name, nil
		}
	}
	about := "Claude sessions opened outside any repo, until a session moves its work package to the project it belongs in (OPADMIN-12)."
	if repo != "" {
		about = fmt.Sprintf("Work in the %s repo. Made by a Claude session that opened there with no project for it (OPADMIN-12).", repo)
	}
	var made struct {
		ID int `json:"id"`
	}
	if err := openProject("POST", "/projects", map[string]any{"name": name, "description": map[string]string{"raw": about}}, &made); err != nil {
		return 0, "", err
	}
	return made.ID, name, nil
}

// A session's facts are its window's, never its environment's (ATT-55): at-claude's host
// marks the pane its claude runs on with them before claude starts, as it marks its session,
// and the session hook reads them from the world, or from its own host when it can't reach
// the world.

// SessionProjectOption is the pane option naming the project, by identifier or name, a
// session's work package is filed in instead of its repo's: at-claude sets it on a session it
// opens for a journal, whose work package is the entry, in the journal's project (SES-453).
const SessionProjectOption = "@at-claude-project"

// SessionWorkPackageOption is the pane option naming, by its project-based ID, the open work
// package a session was started to go on with: at-claude sets it on a session started from an
// item in its picker (ATC-277), and the session hook makes that the session's work package in
// place of filing one from its first message.
const SessionWorkPackageOption = "@at-claude-work-package"

// sessionProject is the project a session's work package goes in: named (the session's
// SessionProjectOption), at any level and never the repo's in its place, else the repo's
// (projectFor).
func sessionProject(cwd, named string) (int, string, error) {
	named = strings.TrimSpace(named)
	if named == "" {
		return projectFor(repoName(cwd))
	}
	all, err := projects()
	if err != nil {
		return 0, "", err
	}
	p, err := pickProject(all, named)
	if err != nil {
		return 0, "", fmt.Errorf("%s names a project OpenProject doesn't have: %w", SessionProjectOption, err)
	}
	return p.ID, p.Name, nil
}

// OpenSessionTicket files the work package a session goes towards (HOMECFG-71), from its
// first message, in the project named (its SessionProjectOption, "" for none) or else the
// one named for its repo, and says which project that is.
func OpenSessionTicket(session, cwd, message, named string) (*Ticket, string, error) {
	project, name, err := sessionProject(cwd, named)
	if err != nil {
		return nil, "", err
	}
	message = strings.TrimSpace(message)
	first, _, _ := strings.Cut(message, "\n")
	quoted := "> " + strings.ReplaceAll(limit(message, 4000), "\n", "\n> ")
	var wp workPackage
	err = openProject("POST", fmt.Sprintf("/projects/%d/work_packages", project), map[string]any{
		"subject": limit(strings.TrimSpace(first), 120),
		"description": map[string]string{
			"format": "markdown",
			"raw":    fmt.Sprintf("Opened when a Claude session started, in `%s` (session %s). Its first message:\n\n%s", cwd, session, quoted),
		},
		"_links": map[string]any{"type": map[string]string{"href": "/api/v3/types/1"}},
	}, &wp)
	if err != nil {
		return nil, "", err
	}
	return wp.ticket(), name, nil
}

// putTicket files got in place of the row it was asked for by and any row already
// holding its number or project-based ID, so one named both ways is listed once.
func (st *State) putTicket(asked string, got Ticket) {
	kept := st.Tickets[:0]
	found := false
	for _, t := range st.Tickets {
		if t.ID != asked && t.ID != got.ID && (got.Key == "" || t.Key != got.Key) {
			kept = append(kept, t)
		} else if !found {
			kept = append(kept, got)
			found = true
		}
	}
	if !found {
		kept = append(kept, got)
	}
	st.Tickets = kept
	if st.Focus.Ticket == asked {
		st.Focus.Ticket = got.ID
	}
}

// noteNamed lists the work packages the transcript has named since the last read, and
// returns those OpenProject hasn't described yet.
func (s Store) noteNamed(path string) ([]string, error) {
	var unknown []string
	err := s.update(func(m *Model) error {
		unknown = nil
		var named []string
		next, err := transcript.Read(path, m.TranscriptRead, func(text string) {
			links := linkRE
			if LinearTickets() {
				links = linearLinkRE
			}
			for _, found := range links.FindAllStringSubmatch(text, -1) {
				named = append(named, found[1])
			}
		})
		if err != nil {
			return err
		}
		now := time.Now().Unix()
	next:
		for _, id := range named {
			for i, t := range m.Tickets {
				if t.ID == id || t.Key == id {
					m.Tickets[i].Seen, m.Tickets[i].IsCleared = now, false
					if t.Title == "" {
						unknown = append(unknown, id)
					}
					continue next
				}
			}
			m.Tickets = append(m.Tickets, Ticket{ID: id, Seen: now})
			m.History = append([]Entry{{At: now, Text: id + " named in the chat", URL: TicketURL(Ticket{ID: id})}}, m.History...)
			unknown = append(unknown, id)
		}
		m.TranscriptRead = next
		return nil
	})
	return unknown, err
}

// NoteTranscript keeps the list of work packages in step with the conversation, and says
// whether it changed. OpenProject not answering leaves a row as named, a link without a
// title, until a later mention.
func (s Store) NoteTranscript(home, path string) (bool, error) {
	unknown, err := s.noteNamed(path)
	if err != nil {
		return false, err
	}
	for _, id := range unknown {
		t, err := ReadTicket(home, id)
		if err != nil {
			continue
		}
		if err := s.learn(id, *t); err != nil {
			return true, err
		}
	}
	return len(unknown) > 0, nil
}

// NoteStatus records a status work-item-management set gave t from this conversation. Its own work package
// closing marks the conversation closed until the person's next message, and moving it
// to an open status takes that back; any other work package leaves it as it is.
func (s Store) NoteStatus(t Ticket, closed bool) error {
	own := func(m *Model) bool {
		return m.Focus.Ticket != "" && (m.Focus.Ticket == t.ID || m.Focus.Ticket == t.Key)
	}
	if now := s.Load(); !own(&now) {
		return nil
	}
	return s.update(func(m *Model) error {
		if own(m) {
			m.Closed = ""
			if closed {
				m.Closed = TicketName(t)
			}
		}
		return nil
	})
}

// ClearClosed takes the closed mark off as the person sends a message.
func (s Store) ClearClosed() error {
	if s.Load().Closed == "" {
		return nil
	}
	return s.update(func(m *Model) error {
		m.Closed = ""
		return nil
	})
}

// learn records OpenProject's answer for the row listed as asked, leaving a row
// dismissed while the request ran dismissed.
func (s Store) learn(asked string, got Ticket) error {
	return s.update(func(m *Model) error {
		next := got
		for _, t := range m.Tickets {
			if t.ID == asked {
				next.IsCleared = t.IsCleared
			}
		}
		m.putTicket(asked, next)
		return nil
	})
}
