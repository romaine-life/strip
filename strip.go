// Package strip is what tmux's conversation footer shows, built from the records
// strip-owner holds. Drawing never waits on a network request.
package strip

import (
	"encoding/json"
	"fmt"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
	"time"
	"unicode"

	authclient "forgejo.romaine.life/romaine-life/auth-client"
	"forgejo.romaine.life/romaine-life/strip-protocol"
)

type Focus struct {
	Person string `json:"person,omitempty"`
	Team   string `json:"team,omitempty"`
	Ticket string `json:"ticket,omitempty"`
}
type Ticket struct {
	ID        string `json:"id"`
	Key       string `json:"key,omitempty"`
	Title     string `json:"title,omitempty"`
	URL       string `json:"url,omitempty"`
	Seen      int64  `json:"seen"`
	IsCleared bool   `json:"isCleared,omitempty"`
	Info      struct {
		Status      string `json:"status"`
		Priority    string `json:"priority,omitempty"`
		Project     string `json:"project,omitempty"`
		Assignee    string `json:"assignee"`
		Description string `json:"description"`
	} `json:"info,omitempty"`
}
type Entry struct {
	At   int64  `json:"at"`
	Text string `json:"text"`
	URL  string `json:"url,omitempty"`
}
type State struct {
	Focus          Focus            `json:"focus"`
	Tickets        []Ticket         `json:"tickets,omitempty"`
	History        []Entry          `json:"history,omitempty"`
	Cleared        map[string]int64 `json:"cleared,omitempty"`
	TranscriptRead int64            `json:"transcriptRead,omitempty"`
	Card           Card             `json:"card,omitzero"`
	Plan           *Plan            `json:"plan,omitempty"`
	FollowUps      []FollowUp       `json:"followUps,omitempty"`
	Usage          *Usage           `json:"usage,omitempty"`
	// Closed is the conversation's own work package, by key, when work-item-management set closed it since
	// the person's last message; strip-owner puts it on the window as @claude-closed,
	// which at-claude reads as a turn ends to say the job is done (ATC-106).
	Closed string `json:"closed,omitempty"`
	Check  *Check `json:"check,omitempty"`
	// Reviews are the proposed architecture reviews the agent ran (AGT-56),
	// oldest first.
	Reviews []Review `json:"reviews,omitempty"`
}
type Model struct {
	State
	PRs []records.Note
	all []records.Note // every PR of the conversation, dismissed included
	// Others are PRs outside the conversation that its side panel shows: one opened from
	// merge-queue's line, and those ahead of the shown PR in it (Beyond).
	Others []records.Note
	// Limits are the account's usage windows, from strip-owner's newest reading, never the
	// conversation's records (ATC-96).
	Limits *Limits
	// CI is Forgejo's CI load, from strip-owner's newest reading, never the conversation's
	// records (AGT-43).
	CI *records.CILoad
	// Balance is the API key's prepaid credit, from strip-owner's newest reading, never the
	// conversation's records (SES-397).
	Balance *Balance
}
type Store struct{ Home, Session, Agent string }

var sessionRE = regexp.MustCompile(`^[a-zA-Z0-9_-]{1,128}$`)

// ID is the conversation's key in the records.
func (s Store) ID() (string, error) {
	if !sessionRE.MatchString(s.Session) || (s.Agent != "claude" && s.Agent != "codex") {
		return "", fmt.Errorf("a Claude or Codex conversation id is required")
	}
	return s.Agent + "-" + s.Session, nil
}

// Build is the model of a conversation as the records hold it.
func Build(c records.Conversation) Model {
	m := Model{State: State{Focus: Focus{Person: "nelson"}}}
	if c.State != nil {
		var saved State
		if json.Unmarshal(c.State, &saved) == nil {
			m.State = saved
		}
	}
	m.all = c.PRs
	for _, n := range c.PRs {
		if m.Cleared[n.URL] < n.Updated {
			m.PRs = append(m.PRs, n)
		}
	}
	for _, n := range c.History {
		m.History = append(m.History, Entry{At: n.Updated, Text: PRName(n) + " · " + n.State + " · " + n.Detail, URL: n.URL})
	}
	sort.SliceStable(m.History, func(i, j int) bool { return m.History[i].At > m.History[j].At })
	seen := map[Entry]bool{}
	history := m.History[:0]
	for _, e := range m.History {
		if !seen[e] {
			seen[e] = true
			history = append(history, e)
		}
	}
	m.History = history
	if len(m.History) > 300 {
		m.History = m.History[:300]
	}
	return m
}

// Find is the PR at url among the conversation's and Others.
func (m Model) Find(url string) (records.Note, bool) {
	for _, list := range [][]records.Note{m.PRs, m.Others} {
		for _, n := range list {
			if n.URL == url {
				return n, true
			}
		}
	}
	return records.Note{}, false
}

// lineLimit bounds how far Beyond follows merge-queue's links, should they ever loop.
const lineLimit = 50

// Beyond is what the side panel's view of the PR at link needs from outside the
// conversation, looked up in the records: that PR, if the conversation doesn't hold it, and
// each PR ahead of it in merge-queue's line, following the PR each one's status links.
// missing are those with no read of their checks yet, the first one the records lack
// ending the line there.
func (m Model) Beyond(link string, lookup func(url string) (records.Note, bool)) (others []records.Note, missing []string) {
	seen := map[string]bool{}
	for url := link; url != "" && !seen[url] && len(seen) < lineLimit; {
		seen[url] = true
		n, ok := records.Note{}, false
		for _, p := range m.PRs {
			if p.URL == url {
				n, ok = p, true
			}
		}
		if !ok {
			if n, ok = lookup(url); ok {
				others = append(others, n)
			}
		}
		if !ok || n.Head == "" {
			missing = append(missing, url)
		}
		if !ok {
			break
		}
		url = n.Ahead
	}
	return others, missing
}

func (s Store) read() (records.Conversation, error) {
	var c records.Conversation
	id, err := s.ID()
	if err != nil {
		return c, err
	}
	return c, records.Call("conversation", records.ConversationRef{ID: id, Session: s.Session}, &c)
}

// Load is the conversation as the owner holds it; with no conversation or no answer,
// an empty one.
func (s Store) Load() Model {
	c, err := s.read()
	if err != nil {
		return Build(records.Conversation{})
	}
	return Build(c)
}

// update changes the conversation against what it holds now, starting again if someone
// else saved first, so two tools can't undo each other.
func (s Store) update(change func(*Model) error) error {
	id, err := s.ID()
	if err != nil {
		return err
	}
	for range 50 {
		c, err := s.read()
		if err != nil {
			return err
		}
		m := Build(c)
		if err := change(&m); err != nil {
			return err
		}
		state, err := json.Marshal(m.State)
		if err != nil {
			return err
		}
		var saved bool
		if err := records.Call("save", records.SaveRequest{ID: id, Version: c.Version, State: state}, &saved); err != nil {
			return err
		}
		if saved {
			return nil
		}
	}
	return fmt.Errorf("conversation %s kept changing", id)
}

// A details request may finish after the agent has changed focus. Cache only
// its ticket data against the current state, not the pre-request snapshot.
func (s Store) CacheTicket(ticket Ticket) error {
	return s.update(func(m *Model) error {
		for i, current := range m.Tickets {
			if current.ID == ticket.ID {
				current.Key, current.Title, current.Info = ticket.Key, ticket.Title, ticket.Info
				m.Tickets[i] = current
			}
		}
		return nil
	})
}

func TicketName(t Ticket) string {
	if t.Key != "" {
		return t.Key
	}
	if t.ID != "" && t.ID[0] >= '0' && t.ID[0] <= '9' {
		return "#" + t.ID
	}
	return t.ID
}
func TicketURL(t Ticket) string {
	if t.URL != "" {
		return t.URL
	}
	if t.Key == "" {
		return authclient.OpenProjectURL + "/work_packages/" + t.ID
	}
	return authclient.OpenProjectURL + "/wp/" + t.Key
}
func PRName(p records.Note) string { return filepath.Base(p.Repo) + " " + p.Ref() }

func clean(s string) string {
	return strings.Map(func(r rune) rune {
		if unicode.IsControl(r) {
			return ' '
		}
		return r
	}, s)
}

// StateColour is a PR state's colour on the strip and the panel.
func StateColour(state string) string {
	switch state {
	case "CI failed":
		return "#F07178"
	case "APPROVED":
		return "#AAD94C"
	case "changes req.", "conflict":
		return "#D2A6FF"
	case "merged", "closed", "draft":
		return "#8A9199"
	default:
		return "#FFB454"
	}
}

// Parts is what a conversation's strip says. tmux's footer format fits it to the pane.
type Parts struct {
	Who, Plan, PR, PRColour, Ticket, More, FollowUps, Reviews, Usage, CI string
	HasPR, HasFocus                                                      bool
	// Tips are each part's tooltip, by the name of its range (Model.Tips).
	Tips map[string]string
}

// Parts says what the strip shows; offline marks a PR whose state may be behind, because
// the owner can't hear Forgejo.
func (m Model) Parts(offline bool) Parts {
	who := m.Focus.Person
	if who == "" {
		who = "nelson"
	}
	if m.Focus.Team != "" {
		who = m.Focus.Team + " · " + who
	}
	who = whoIcon + " " + who
	prLabel, prColour := prIcon+" —", "#8A9199"
	if m.Plan != nil {
		// A plan with nothing opened yet says so with its glyphs alone.
		prLabel = ""
	}
	inHand := m.InHand()
	if p := inHand; p != nil {
		prLabel = prIcon + " " + PRName(*p) + " " + StateIcon(p.State)
		prColour = StateColour(p.State)
		if p.Delivery != "" {
			prLabel, prColour = prIcon+" "+PRName(*p)+" "+DeliveryLabel(*p), StateColour("delivering")
		}
		if offline && p.Host != "" && !p.Done() {
			prLabel += " " + offlineIcon
		}
	}
	ticketLabel := "—"
	if t, ok := m.focusTicket(); ok {
		ticketLabel = TicketName(t)
	}
	if ticketLabel == "—" && m.Focus.Ticket != "" {
		ticketLabel = m.Focus.Ticket
	}
	ticketLabel = ticketIcon + " " + ticketLabel
	extra := len(m.PRs)
	for _, t := range m.Tickets {
		if !t.IsCleared {
			extra++
		}
	}
	more := "›"
	if extra > 2 {
		more = fmt.Sprintf("+%d ›", extra-2)
	}
	now := time.Now()
	return Parts{who, m.PlanLine(), prLabel, prColour, ticketLabel, more, m.FollowUpLine(), m.ReviewLine(), UsageLine(m.Usage, m.Limits, m.Balance, now), CILine(m.CI, now, offline), inHand != nil, m.Focus.Ticket != "", m.Tips(offline, now)}
}

// focusTicket is the work package the strip names, when the conversation has read it.
func (m Model) focusTicket() (Ticket, bool) {
	for _, t := range m.Tickets {
		if !t.IsCleared && (t.ID == m.Focus.Ticket || t.Key == m.Focus.Ticket) {
			return t, true
		}
	}
	return Ticket{}, false
}

// prTip is the PR in hand's tip, or that there is none.
func (m Model) prTip(offline bool) string {
	if p := m.InHand(); p != nil {
		return Tip(PRTipLines(*p, offline)...)
	}
	return Tip("No PR in hand")
}

// PRTipLines are what a PR's tip says of it: its name and state, its title, what stops
// it, its delivery, its checks and its place in merge-queue's line. offline marks a state
// that may be behind, as the PR part does.
func PRTipLines(n records.Note, offline bool) []string {
	head := PRName(n) + " · " + StateWords(n)
	if offline && n.Host != "" && !n.Done() {
		head += " · may be behind"
	}
	lines := append([]string{head}, wrapped(n.Title, 2)...)
	if n.Problem != "" {
		lines = append(lines, "Problem: "+n.Problem)
	}
	if n.Delivery != "" {
		lines = append(lines, deliveryWords(n))
	}
	lines = append(lines, checkWords(n.Checks)...)
	if n.Queue != "" {
		lines = append(lines, "Merge queue: "+n.Queue)
	}
	return lines
}

// StateWords is a PR's state as a tip says it.
func StateWords(n records.Note) string {
	switch {
	case n.State == "merged" && n.Delivered:
		return "merged and delivered"
	case n.State == "merged" && n.Release == records.CheckFailed && n.Delivery == "":
		return "merged, release failed"
	case n.State == "merged" && (n.Delivery != "" || n.Releasing()):
		return "merged, delivering"
	}
	switch n.State {
	case "awaiting":
		return "awaiting review"
	case "APPROVED":
		return "approved"
	case "changes req.":
		return "changes requested"
	case "conflict":
		return "conflicts with its base"
	case "closed":
		return "closed without merging"
	}
	return n.State
}

// deliveryWords is what a merged PR's delivery waits for, how late it is and how long it
// usually takes.
func deliveryWords(n records.Note) string {
	text := "Delivering"
	if n.Delivery != "delivering" {
		text += ": " + n.Delivery
	}
	if n.DeliveryLate > 0 {
		text += " · late, past " + records.Took(n.DeliveryLate)
	}
	if n.DeliveryUsual > 0 {
		text += " · usually " + records.Took(n.DeliveryUsual)
	}
	return text
}

// checkStates are the checks' states in the order a tip counts them.
var checkStates = []string{records.CheckFailed, records.CheckWarning, records.CheckRunning, records.CheckWaiting, records.CheckPassed, records.CheckSkipped}

// checkWords are a PR's checks as its tip says them: how many are in each state, then
// the failed ones by name, or with none failed the running ones.
func checkWords(checks []records.Check) []string {
	if len(checks) == 0 {
		return nil
	}
	var counts []string
	names := map[string][]string{}
	for _, state := range checkStates {
		n := 0
		for _, c := range checks {
			if c.State == state {
				n++
				names[state] = append(names[state], c.Name)
			}
		}
		if n > 0 {
			counts = append(counts, fmt.Sprintf("%d %s", n, state))
		}
	}
	lines := []string{"CI: " + strings.Join(counts, ", ")}
	switch {
	case len(names[records.CheckFailed]) > 0:
		lines = append(lines, "Failed: "+strings.Join(names[records.CheckFailed], ", "))
	case len(names[records.CheckRunning]) > 0:
		lines = append(lines, "Running: "+strings.Join(names[records.CheckRunning], ", "))
	}
	return lines
}

func (s Store) Set(fields map[string]string, ticket *Ticket) error {
	return s.update(func(m *Model) error {
		before := m.Focus
		for key, value := range fields {
			switch key {
			case "person":
				m.Focus.Person = value
			case "team":
				m.Focus.Team = value
			case "ticket":
				m.Focus.Ticket = value
			}
		}
		if ticket != nil {
			m.Focus.Ticket = ticket.ID
			m.putTicket(fields["ticket"], *ticket)
		}
		if before != m.Focus {
			m.History = append([]Entry{{At: time.Now().Unix(), Text: "Focus: " + m.Focus.Team + " · " + m.Focus.Person + " · " + m.Focus.Ticket}}, m.History...)
		}
		if len(m.History) > 300 {
			m.History = m.History[:300]
		}
		return nil
	})
}

func (s Store) Clear(part, url string) error {
	return s.update(func(m *Model) error {
		if m.Cleared == nil {
			m.Cleared = map[string]int64{}
		}
		if part == "ticket" {
			for i, t := range m.Tickets {
				if t.ID == url || t.Key == url || TicketURL(t) == url {
					m.Tickets[i].IsCleared = true
					if m.Focus.Ticket == t.ID || m.Focus.Ticket == t.Key {
						m.Focus.Ticket = ""
					}
				}
			}
		} else {
			m.Cleared[url] = time.Now().Unix()
		}
		m.History = append([]Entry{{At: time.Now().Unix(), Text: "Cleared " + url}}, m.History...)
		return nil
	})
}

// Options are the pane options tmux's footer format reads, for a Claude with no at-claude
// window around it. Values keep # escaped, since the format expands them, except the
// plan, follow-up, usage and CI lines', which are style, fixed words and glyphs.
func (p Parts) Options() [][2]string {
	flag := func(on bool) string {
		if on {
			return "1"
		}
		return ""
	}
	return [][2]string{
		{"@strip-who", escaped(p.Who)},
		{"@strip-plan", p.Plan},
		{"@strip-pr", escaped(p.PR)},
		{"@strip-pr-colour", p.PRColour},
		{"@strip-ticket", escaped(p.Ticket)},
		{"@strip-more", escaped(p.More)},
		{"@strip-pr-url", flag(p.HasPR)},
		{"@strip-focus-ticket", flag(p.HasFocus)},
		{"@strip-followups", p.FollowUps},
		{"@strip-reviews", p.Reviews},
		{"@strip-usage", p.Usage},
		{"@strip-ci", p.CI},
	}
}

func escaped(s string) string { return strings.ReplaceAll(clean(s), "#", "##") }
