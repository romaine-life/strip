package strip

import "testing"

// The legend lists every icon the strip draws, so none goes undecoded (ATC-152).
func TestLegendListsEveryIcon(t *testing.T) {
	listed := map[string]bool{}
	meaning := map[string]string{}
	for _, section := range Legend() {
		for _, e := range section.Icons {
			if e.Icon == "" || e.Name == "" || e.Meaning == "" {
				t.Errorf("%s: an entry without an icon or meaning: %+v", section.Name, e)
			}
			// One icon, one meaning: the CI part's waiting once drew a background shell's
			// hourglass (ATC-168).
			if other, ok := meaning[e.Icon]; ok {
				t.Errorf("%s/%s draws %q, which %s already means", section.Name, e.Name, e.Icon, other)
			}
			meaning[e.Icon] = section.Name + "/" + e.Name
			listed[e.Icon] = true
		}
	}
	var drawn []string
	for _, icon := range stateIcons {
		drawn = append(drawn, icon)
	}
	for _, icon := range stepIcons {
		drawn = append(drawn, icon)
	}
	for _, icon := range waitIcons {
		drawn = append(drawn, icon)
	}
	drawn = append(drawn, whoIcon, prIcon, ticketIcon, deliveringIcon, usuallyIcon, lateIcon, offlineIcon,
		contextIcon, compactedIcon, fiveHourIcon, weekIcon,
		followUpWaiting, followUpSpawned, followUpClosed,
		ciIcon, ciRunningIcon, ciWaitingIcon, ciOldestIcon, ciQueuedIcon, ciIdleIcon, ciReadFailIcon)
	for _, icon := range drawn {
		if !listed[icon] {
			t.Errorf("the strip draws %q, which the legend doesn't list", icon)
		}
	}
	if len(stateOrder) != len(stateIcons) {
		t.Errorf("stateOrder has %d states, stateIcons %d", len(stateOrder), len(stateIcons))
	}
}

// Each part of the strip leads with its icon (ATC-152).
func TestPartsLeadWithIcons(t *testing.T) {
	m := Model{State: State{Focus: Focus{Person: "nelson", Ticket: "TUI-16"}}}
	p := m.Parts(false)
	if p.Who != whoIcon+" nelson" {
		t.Errorf("who = %q", p.Who)
	}
	if p.PR != prIcon+" —" {
		t.Errorf("pr = %q", p.PR)
	}
	if p.Ticket != ticketIcon+" TUI-16" {
		t.Errorf("ticket = %q", p.Ticket)
	}
	if p := (Model{}).Parts(false); p.Ticket != ticketIcon+" —" {
		t.Errorf("no ticket = %q", p.Ticket)
	}
}

// Every icon is a color emoji or a plain mark, never a Nerd Font glyph (AGT-50, Nelson:
// "there was never any real reason to use dull, dead icons"), and none needs a
// variation selector to show as an emoji: tmux's format width counts one of those as
// one cell while it draws two, and the strip's budget would come up short.
func TestIconsAreEmojiNotFontGlyphs(t *testing.T) {
	var all []string
	for _, section := range Legend() {
		for _, e := range section.Icons {
			all = append(all, section.Name+"/"+e.Name+" "+e.Icon)
		}
	}
	for _, icon := range agentIcons {
		all = append(all, "agent "+icon)
	}
	for _, entry := range all {
		for _, r := range entry {
			if r >= 0xE000 && r <= 0xF8FF || r >= 0xF0000 || r == 0xFE0F {
				t.Errorf("%s: %U is a Nerd Font glyph or a variation selector", entry, r)
			}
		}
	}
}
