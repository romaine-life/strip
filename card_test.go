package strip

import (
	"errors"
	"testing"
)

func TestOnlyWhatTheReplySaidReachesTheCard(t *testing.T) {
	reply := "Merged.\n\nI haven't tried it\nfrom a panel row. The rest works."
	for name, c := range map[string]struct {
		answer  string
		lines   int
		dropped int
		bad     bool
	}{
		"a quote across a line break": {`["I haven't tried it from a panel row."]`, 1, 0, false},
		"wrapped in a code fence":     {"```json\n[\"Merged.\"]\n```", 1, 0, false},
		"an invented line":            {`["Merged.", "I skipped the tests."]`, 1, 1, false},
		"an empty line":               {`[""]`, 0, 1, false},
		"nothing picked":              {`[]`, 0, 0, false},
		"no list":                     {`I found nothing.`, 0, 0, true},
		"a broken list":               {`["Merged.]`, 0, 0, true},
	} {
		lines, dropped, err := pickedLines(c.answer, reply)
		if len(lines) != c.lines || dropped != c.dropped || (err != nil) != c.bad {
			t.Errorf("%s: %q %d %v", name, lines, dropped, err)
		}
	}
}

func TestACardFollowsItsTurns(t *testing.T) {
	useRecords(t)
	s := Store{t.TempDir(), "one", "claude"}
	first, err := s.StartCard()
	if err != nil {
		t.Fatal(err)
	}
	if c := s.Load().Card; !c.Reading {
		t.Fatal(c)
	}
	second, _ := s.StartCard()
	if err := s.FinishCard(second, CardRead{Lines: []string{"I haven't."}, Send: "Look at: {sentence}"}, nil); err != nil {
		t.Fatal(err)
	}
	// A slower read of the turn before must not replace it.
	s.FinishCard(first, CardRead{Lines: []string{"old"}}, nil)
	c := s.Load().Card
	if c.Reading || len(c.Lines) != 1 || c.Lines[0].Text != "I haven't." {
		t.Fatal(c)
	}

	text, err := s.AskLine(0, true)
	if err != nil || text != "Look at: I haven't." {
		t.Fatal(text, err)
	}
	s.CardWorking()
	s.CardSent()
	c = s.Load().Card
	if !c.Working || !c.Lines[0].Sent {
		t.Fatal(c)
	}
	if _, err := s.AskLine(1, true); err == nil {
		t.Fatal("asked for a line that isn't there")
	}
}

func TestAFailedReadSaysSo(t *testing.T) {
	useRecords(t)
	s := Store{t.TempDir(), "one", "claude"}
	seq, _ := s.StartCard()
	s.FinishCard(seq, CardRead{}, errors.New("guidance.md is missing"))
	if c := s.Load().Card; c.Reading || c.Error != "guidance.md is missing" {
		t.Fatal(c)
	}
}
