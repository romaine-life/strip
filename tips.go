package strip

import (
	"fmt"
	"strings"
	"time"
	"unicode/utf8"
)

// The strip's tooltips (ATC-271): at-claude shows a part's tip above the strip while the
// mouse is over it, and a click keeps it there. A tip is plain text, its lines split by
// \n, saying what the part is and its detail; it never says what a click does, which
// at-claude adds itself. Parts carries them by the name of the range each part is drawn
// in, and ForWindow passes them on.

// TipLines and TipWidth bound a tip: at most TipLines lines of at most TipWidth characters.
const (
	TipLines = 6
	TipWidth = 60
)

// The ranges at-claude draws the plain parts in, whose tips Parts carries under these
// names; the PR part's range is the plan line's too.
const (
	WhoRange    = "who"
	PRRange     = "pr"
	TicketRange = "ticket"
)

// Tip is a tooltip made of lines: each cleaned of control characters, since titles and
// names come from outside, with its spaces run together and cut to TipWidth, empty lines
// left out, and nothing past TipLines.
func Tip(lines ...string) string {
	var kept []string
	for _, l := range lines {
		l = strings.Join(strings.Fields(clean(l)), " ")
		if l == "" {
			continue
		}
		if len(kept) == TipLines {
			break
		}
		kept = append(kept, cutTo(l, TipWidth))
	}
	return strings.Join(kept, "\n")
}

// cutTo is s in at most n characters, ending in … when it was longer.
func cutTo(s string, n int) string {
	if utf8.RuneCountInString(s) <= n {
		return s
	}
	return string([]rune(s)[:n-1]) + "…"
}

// wrapped is s as at most most lines of TipWidth, broken between words, the last cut when
// s doesn't fit.
func wrapped(s string, most int) []string {
	words := strings.Fields(clean(s))
	var lines []string
	line := ""
	for i, w := range words {
		switch {
		case line == "":
			line = w
		case utf8.RuneCountInString(line)+1+utf8.RuneCountInString(w) <= TipWidth:
			line += " " + w
		case len(lines) == most-1:
			return append(lines, cutTo(line+" "+strings.Join(words[i:], " "), TipWidth))
		default:
			lines = append(lines, line)
			line = w
		}
	}
	if line != "" {
		lines = append(lines, line)
	}
	return lines
}

// plural is n of a thing: "1 call", "3 calls".
func plural(n int, thing string) string {
	if n == 1 {
		return "1 " + thing
	}
	return fmt.Sprintf("%d %ss", n, thing)
}

// clockAt is a moment as a tip says it, in local time: the time alone within a day of
// now, else the weekday too; on the hour, the hour alone (3pm).
func clockAt(at, now time.Time) string {
	at = at.In(now.Location())
	clock := strings.Replace(strings.ToLower(at.Format("3:04PM")), ":00", "", 1)
	if d := at.Sub(now); d < 24*time.Hour && d > -24*time.Hour {
		return clock
	}
	return at.Format("Mon") + " " + clock
}

// Tips are the tooltip of each part the strip draws, by its range's name: who, the PR in
// hand, the work package, each plan slot and follow-up, and the reviews, usage, balance
// and CI parts when the strip draws them.
func (m Model) Tips(offline bool, now time.Time) map[string]string {
	tips := map[string]string{
		WhoRange:    m.whoTip(),
		PRRange:     m.prTip(offline),
		TicketRange: m.ticketTip(),
	}
	m.slotTips(tips, offline)
	m.followUpTips(tips, now)
	if len(m.Reviews) > 0 {
		tips[ReviewsRange] = m.reviewTip()
	}
	if tip := UsageTip(m.Usage, m.Limits, now); tip != "" {
		tips[UsageRange] = tip
	}
	if m.Usage != nil && m.Usage.APIKey {
		tips[BalanceRange] = BalanceTip(m.Balance)
	}
	if CILine(m.CI, now, offline) != "" {
		tips[CIRange] = CITip(m.CI, now, offline)
	}
	return tips
}

// whoTip says who the conversation is for, and its theme.
func (m Model) whoTip() string {
	who := m.Focus.Person
	if who == "" {
		who = "nelson"
	}
	theme := ""
	if m.Focus.Team != "" {
		theme = "Theme: " + m.Focus.Team
	}
	return Tip("The conversation is for "+who, theme)
}

// ticketTip is the work package the strip names: its ID, status, title and project.
func (m Model) ticketTip() string {
	t, ok := m.focusTicket()
	if !ok {
		if m.Focus.Ticket != "" {
			return Tip("Work package " + m.Focus.Ticket)
		}
		return Tip("No work package")
	}
	head := "Work package " + TicketName(t)
	if t.Info.Status != "" {
		head += " · " + t.Info.Status
	}
	lines := append([]string{head}, wrapped(t.Title, 3)...)
	if t.Info.Project != "" {
		lines = append(lines, "Project: "+t.Info.Project)
	}
	return Tip(lines...)
}
