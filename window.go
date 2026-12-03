package strip

import "strings"

// WindowStrip is the strip as an at-claude window draws it (`at-claude strip`, AGT-49):
// the window's last row, which at-claude fits to its width. Who, PR, Ticket and More are
// plain text; Plan, FollowUps, Reviews, Usage and CI are in tmux's style syntax, each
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
	Usage     string `json:"usage,omitempty"`
	CI        string `json:"ci,omitempty"`
	PRURL     string `json:"pr_url,omitempty"`
	TicketURL string `json:"ticket_url,omitempty"`
	// Tips are each part's tooltip, by the name of its range (ATC-271): plain text, lines
	// split by \n, which at-claude shows above the strip while the mouse is over the part.
	Tips map[string]string `json:"tips,omitempty"`
}

// Links are the links the strip's copy buttons copy: the PR it names and its work
// package, empty for none.
func (m Model) Links() (pr, ticket string) {
	if p := m.InHand(); p != nil {
		pr = p.URL
	}
	if t, ok := m.focusTicket(); ok {
		ticket = TicketURL(t)
	}
	return pr, ticket
}

// ForWindow is the parts as an at-claude window takes them, with the links its copy
// buttons copy. The plain parts are cleaned of control characters, since they hold
// names and titles from outside (a PR's, a person's) that the window draws as they are;
// so are the tips, line by line.
func (p Parts) ForWindow(prURL, ticketURL string) WindowStrip {
	return WindowStrip{Who: clean(p.Who), Plan: p.Plan, PR: clean(p.PR), PRColour: p.PRColour, Ticket: clean(p.Ticket),
		More: clean(p.More), FollowUps: p.FollowUps, Reviews: p.Reviews, Usage: p.Usage, CI: p.CI,
		PRURL: prURL, TicketURL: ticketURL, Tips: cleanTips(p.Tips)}
}

// cleanTips are the tips with each line cleaned of control characters; nil for none.
func cleanTips(tips map[string]string) map[string]string {
	if len(tips) == 0 {
		return nil
	}
	out := make(map[string]string, len(tips))
	for name, tip := range tips {
		lines := strings.Split(tip, "\n")
		for i := range lines {
			lines[i] = clean(lines[i])
		}
		out[name] = strings.Join(lines, "\n")
	}
	return out
}
