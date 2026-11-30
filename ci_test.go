package strip

import (
	"strings"
	"testing"
	"time"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

func ciAt(now time.Time, waited time.Duration) *records.CILoad {
	return &records.CILoad{
		Observed: now.Unix(),
		Jobs: []records.CIJob{
			{ID: 1, Status: "running"}, {ID: 2, Status: "running"}, {ID: 3, Status: "running"}, {ID: 4, Status: "running"},
			{ID: 5, Status: "waiting", Seen: now.Add(-waited).Unix()},
			{ID: 6, Status: "waiting", Seen: now.Add(-time.Minute).Unix()},
		},
		Queue: []records.QueuedPR{{Repo: "o/a", Number: 1}, {Repo: "o/b", Number: 2}, {Repo: "o/b", Number: 3}},
	}
}

func TestTheCILineSaysWhatRunsWaitsAndIsQueued(t *testing.T) {
	now := time.Unix(100000, 0)
	got := CILine(ciAt(now, 2*time.Minute), now, false)
	want := "#[range=user|ci]" + ciIcon + " " + ciRunningIcon + " 4 · " + ciWaitingIcon + " 2 · " + ciQueuedIcon + " 3" + "#[norange]"
	if got != want {
		t.Fatalf("CILine = %q, want %q", got, want)
	}
}

func TestALongWaitTurnsTheWaitingCountAmberWithItsAge(t *testing.T) {
	now := time.Unix(100000, 0)
	if got := CILine(ciAt(now, LongWait), now, false); strings.Contains(got, ciLongColour) {
		t.Fatalf("a wait of exactly LongWait is already amber: %q", got)
	}
	got := CILine(ciAt(now, 25*time.Minute), now, false)
	if !strings.Contains(got, "#[fg="+ciLongColour+"]"+ciWaitingIcon+" 2 "+ciOldestIcon+" 25m#[fg=default]") {
		t.Fatalf("a 25-minute wait: %q", got)
	}
	if got := CILine(ciAt(now, 95*time.Minute), now, false); !strings.Contains(got, ciOldestIcon+" 1h 35m") {
		t.Fatalf("a wait over an hour: %q", got)
	}
}

func TestNothingRunningWaitingOrQueuedShowsNothing(t *testing.T) {
	now := time.Unix(100000, 0)
	if got := CILine(&records.CILoad{Observed: now.Unix()}, now, false); got != "" {
		t.Fatalf("an idle CI shows %q", got)
	}
	if got := CILine(nil, now, false); got != "" {
		t.Fatalf("no reading shows %q", got)
	}
}

func TestAFailingReadDrawsWhatWasKnownDimWithItsAge(t *testing.T) {
	now := time.Unix(100000, 0)
	l := ciAt(now.Add(-12*time.Minute), 25*time.Minute)
	l.Failed, l.Error = now.Add(-11*time.Minute).Unix(), "Forgejo isn't answering"
	got := CILine(l, now, false)
	if !strings.HasPrefix(got, "#[range=user|ci]#[fg="+ciDimColour+"]"+ciIcon+" "+ciRunningIcon+" 4 · "+ciWaitingIcon+" 2 · "+ciQueuedIcon+" 3"+" · "+ciReadFailIcon+" 12m") {
		t.Fatalf("a failing read: %q", got)
	}
	if strings.Contains(got, ciLongColour) {
		t.Fatalf("a stale reading's wait is amber: %q", got)
	}
	idle := &records.CILoad{Observed: now.Add(-3 * time.Minute).Unix(), Failed: now.Unix()}
	if got := CILine(idle, now, false); !strings.Contains(got, ciIcon+" "+ciIdleIcon+" · "+ciReadFailIcon+" 3m") {
		t.Fatalf("a failing read after an idle one: %q", got)
	}
	never := &records.CILoad{Failed: now.Unix(), Error: "no sign-in"}
	if got := CILine(never, now, false); !strings.Contains(got, ciIcon+" "+ciReadFailIcon) {
		t.Fatalf("never read: %q", got)
	}
}

func TestJobsGroupByTheRunnersTheyNeed(t *testing.T) {
	l := records.CILoad{Jobs: []records.CIJob{
		{ID: 1, Status: "waiting", RunsOn: []string{"windows-latest"}, Seen: 50},
		{ID: 2, Status: "waiting", RunsOn: []string{"ubuntu-latest"}, Seen: 30},
		{ID: 3, Status: "running", RunsOn: []string{"linux", "nas"}},
		{ID: 4, Status: "waiting", RunsOn: []string{"ubuntu-latest"}, Seen: 10},
		{ID: 5, Status: "running", RunsOn: []string{"windows"}},
		{ID: 6, Status: "waiting", RunsOn: []string{"gpu"}, Seen: 5},
	}}
	groups := Groups(l)
	var got []string
	for _, g := range groups {
		ids := []string{}
		for _, j := range g.Jobs {
			ids = append(ids, string(rune('0'+j.ID)))
		}
		got = append(got, g.Platform+":"+strings.Join(ids, ""))
	}
	if want := "Linux:342 Windows:51 gpu:6"; strings.Join(got, " ") != want {
		t.Fatalf("groups = %v, want %s", got, want)
	}
	if groups[0].Running != 1 || groups[0].Waiting != 2 {
		t.Fatalf("Linux counts: %+v", groups[0])
	}
}

func TestUnheardCIIsDimWithTheOfflineIconAndNeverAmber(t *testing.T) {
	now := time.Unix(100000, 0)
	got := CILine(ciAt(now, 25*time.Minute), now, true)
	if !strings.HasPrefix(got, "#[range=user|ci]#[fg="+ciDimColour+"]"+ciIcon+" "+ciRunningIcon+" 4 · "+ciWaitingIcon+" 2 · "+ciQueuedIcon+" 3"+" "+offlineIcon) {
		t.Fatalf("offline: %q", got)
	}
	if strings.Contains(got, ciLongColour) {
		t.Fatalf("an unheard wait is amber: %q", got)
	}
	if got := CILine(&records.CILoad{Observed: now.Unix()}, now, true); got != "" {
		t.Fatalf("offline with nothing kept shows %q", got)
	}
}
