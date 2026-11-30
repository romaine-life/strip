package strip

// WindowStrip is the strip as an at-claude window draws it (`at-claude strip`, AGT-49):
// the window's last row, which at-claude fits to its width. Who, PR, Ticket and More are
// plain text; Plan, FollowUps, Reviews, Agents, Usage and CI are in tmux's style syntax, each
// click target a range=user|<name>. PRURL and TicketURL are what the row's copy buttons
// copy, empty for none. The JSON is at-claude's host.Strip.
type WindowStrip struct {
	Who       string `json:"who,omitempty"`
	Plan      string `json:"plan,omitempty"`
	PR        string `json:"pr,omitempty"`
	PRColour  string `json:"pr_colour,omitempty"`
	Ticket    string `json:"ticket,omitempty"`
	More      string `json:"more,omitempty"`
	FollowUps string `json:"followups,omitempty"`
	Reviews   string `json:"reviews,omitempty"`
	Agents    string `json:"agents,omitempty"`
	Usage     string `json:"usage,omitempty"`
	CI        string `json:"ci,omitempty"`
	PRURL     string `json:"pr_url,omitempty"`
	TicketURL string `json:"ticket_url,omitempty"`
}

// Links are the links the strip's copy buttons copy: the PR it names and its work
// package, empty for none.
func (m Model) Links() (pr, ticket string) {
	if p := m.InHand(); p != nil {
		pr = p.URL
	}
	for _, t := range m.Tickets {
		if !t.IsCleared && (t.ID == m.Focus.Ticket || t.Key == m.Focus.Ticket) {
			ticket = TicketURL(t)
			break
		}
	}
	return pr, ticket
}

// ForWindow is the parts as an at-claude window takes them, with the links its copy
// buttons copy. The plain parts are cleaned of control characters, since they hold
// names and titles from outside (a PR's, a person's) that the window draws as they are.
func (p Parts) ForWindow(prURL, ticketURL string) WindowStrip {
	return WindowStrip{Who: clean(p.Who), Plan: p.Plan, PR: clean(p.PR), PRColour: p.PRColour, Ticket: clean(p.Ticket),
		More: clean(p.More), FollowUps: p.FollowUps, Reviews: p.Reviews, Agents: p.Agents, Usage: p.Usage, CI: p.CI,
		PRURL: prURL, TicketURL: ticketURL}
}
