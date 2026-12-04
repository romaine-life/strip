package strip

import (
	"fmt"
	"path"
	"slices"
	"strings"
	"time"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

// The strip's CI part (AGT-43): how much of Forgejo's CI runs and waits, and how many PRs
// wait in merge-queue's line, the same on every conversation's strip. A click opens the
// side panel on the jobs and the line.

// CIRange is the strip's range for the CI part, which opens its view.
const CIRange = "ci"

// LongWait is how long the oldest job may wait for a runner before the waiting count turns
// amber and says how long: past it, CI is behind enough to change what to expect.
const LongWait = 10 * time.Minute

const (
	ciLongColour = "#FFAD66"
	ciDimColour  = "#8A9199"
)

// The CI part's icons (ATC-168, Nelson: "more words here that should be icons"), which
// `tmux-strip icons` lists and the side panel's CI view names beside its words.
const (
	ciIcon         = "\U0001F9EA" // test tube: Forgejo's CI
	ciRunningIcon  = "\U0001F3C3" // runner: jobs running
	ciWaitingIcon  = "\U0001F68F" // bus stop: jobs waiting for a runner
	ciOldestIcon   = "\U0001F474" // old man: the longest wait, past LongWait
	ciQueuedIcon   = "\U0001F6A6" // traffic light: PRs in merge-queue's line
	ciIdleIcon     = "\U0001F4A4" // zzz: nothing running, waiting or queued
	ciReadFailIcon = "\U00002753" // question mark: the last read failed; how long ago one worked
)

// CIRunning, CIWaiting and CIQueued are the CI part's counts as the side panel's view
// heads them: the icon beside its word, so the view names what the strip's icons mean.
func CIRunning(n int) string { return fmt.Sprintf("%s %d running", ciRunningIcon, n) }
func CIWaiting(n int) string { return fmt.Sprintf("%s %d waiting", ciWaitingIcon, n) }
func CIQueued() string       { return ciQueuedIcon + " Merge queue" }

// CILine is the strip's CI part from the newest reading at now: the CI icon, then the
// jobs running, the jobs waiting and the PRs queued to merge, each its icon and count,
// with the waiting count amber and its oldest wait once that is past LongWait. Nothing when no reading is held, or nothing runs, waits or is queued. When the
// last read of it failed, the line is what it last knew, dim, with how long ago that was;
// while the owner can't hear Forgejo's events (offline), it is dim with the cloud-off icon
// the PR part shows then. Either way it is never amber, since what it says may be over.
// The part is its own range, CIRange.
func CILine(l *records.CILoad, now time.Time, offline bool) string {
	line := ciText(l, now, offline)
	if line == "" {
		return ""
	}
	if offline && !strings.HasPrefix(line, "#[fg="+ciDimColour+"]") {
		line = "#[fg=" + ciDimColour + "]" + line + " " + offlineIcon + "#[fg=default]"
	}
	return "#[range=user|" + CIRange + "]" + line + "#[norange]"
}

func ciText(l *records.CILoad, now time.Time, offline bool) string {
	if l == nil {
		return ""
	}
	failed := l.Failed > 0 || offline
	if l.Failed > 0 && l.Observed == 0 {
		return "#[fg=" + ciDimColour + "]" + ciIcon + " " + ciReadFailIcon + "#[fg=default]"
	}
	running, waiting := l.Count()
	var parts []string
	if running > 0 {
		parts = append(parts, fmt.Sprintf("%s %d", ciRunningIcon, running))
	}
	if waiting > 0 {
		text := fmt.Sprintf("%s %d", ciWaitingIcon, waiting)
		if oldest := l.OldestWait(); !failed && oldest > 0 && now.Sub(time.Unix(oldest, 0)) > LongWait {
			text = "#[fg=" + ciLongColour + "]" + text + " " + ciOldestIcon + " " + Span(now.Sub(time.Unix(oldest, 0))) + "#[fg=default]"
		}
		parts = append(parts, text)
	}
	if len(l.Queue) > 0 {
		parts = append(parts, fmt.Sprintf("%s %d", ciQueuedIcon, len(l.Queue)))
	}
	if len(parts) == 0 {
		if l.Failed == 0 {
			return ""
		}
		parts = append(parts, ciIdleIcon)
	}
	line := ciIcon + " " + strings.Join(parts, " · ")
	if l.Failed > 0 {
		return "#[fg=" + ciDimColour + "]" + line + " · " + ciReadFailIcon + " " + Span(now.Sub(time.Unix(l.Observed, 0))) + "#[fg=default]"
	}
	return line
}

// Span is a wait as the strip says it: minutes, then hours and minutes.
func Span(d time.Duration) string {
	m := int(d / time.Minute)
	if m < 60 {
		return fmt.Sprintf("%dm", max(m, 0))
	}
	if m%60 == 0 {
		return fmt.Sprintf("%dh", m/60)
	}
	return fmt.Sprintf("%dh %dm", m/60, m%60)
}

// Platform is which runners a job waits for or runs on, by the labels it runs on:
// "Linux" for the cluster's runner, "Windows" for upstairspc's, or its labels.
func Platform(j records.CIJob) string { return records.PlatformOf(j.RunsOn) }

// CIGroup is a platform's jobs, running first, then the longest waiting.
type CIGroup struct {
	Platform         string
	Running, Waiting int
	Jobs             []records.CIJob
}

// Groups are the reading's jobs by platform: Linux, then Windows, then any other.
func Groups(l records.CILoad) []CIGroup {
	byName := map[string]*CIGroup{}
	var order []string
	for _, j := range l.Jobs {
		p := Platform(j)
		g, ok := byName[p]
		if !ok {
			g = &CIGroup{Platform: p}
			byName[p] = g
			order = append(order, p)
		}
		g.Jobs = append(g.Jobs, j)
		if j.Status == "running" {
			g.Running++
		} else {
			g.Waiting++
		}
	}
	rank := func(p string) int {
		switch p {
		case "Linux":
			return 0
		case "Windows":
			return 1
		}
		return 2
	}
	slices.SortStableFunc(order, func(a, b string) int { return rank(a) - rank(b) })
	var groups []CIGroup
	for _, p := range order {
		g := byName[p]
		slices.SortStableFunc(g.Jobs, func(a, b records.CIJob) int {
			switch {
			case a.Status != b.Status:
				if a.Status == "running" {
					return -1
				}
				return 1
			case a.Seen != b.Seen:
				if a.Seen < b.Seen {
					return -1
				}
				return 1
			}
			return 0
		})
		groups = append(groups, *g)
	}
	return groups
}

// CITip is the CI part's tip: how many jobs run and wait, each job by platform, state and
// repo, as many as fit, merge-queue's line, and when the reading may be behind, why.
func CITip(l *records.CILoad, now time.Time, offline bool) string {
	if l == nil {
		return ""
	}
	if l.Failed > 0 && l.Observed == 0 {
		// l.Error is strip-owner's error, for its log: the person reads that the read failed.
		return Tip("Forgejo CI: not read yet, the read failed")
	}
	running, waiting := l.Count()
	head := "Forgejo CI: nothing running or waiting"
	if running+waiting > 0 {
		head = fmt.Sprintf("Forgejo CI: %d running, %d waiting", running, waiting)
	}
	var tail []string
	if len(l.Queue) > 0 {
		var names []string
		for _, q := range l.Queue {
			names = append(names, fmt.Sprintf("%s #%d", path.Base(q.Repo), q.Number))
		}
		tail = append(tail, "Merge queue: "+strings.Join(names, ", "))
	}
	switch {
	case l.Failed > 0:
		tail = append(tail, "As of "+Span(now.Sub(time.Unix(l.Observed, 0)))+" ago; reading it since failed")
	case offline:
		tail = append(tail, "May be behind: strip-owner can't hear Forgejo")
	}
	var jobs []string
	for _, g := range Groups(*l) {
		for _, j := range g.Jobs {
			state := j.Status
			if j.Status == "waiting" && j.Seen > 0 {
				state += " since " + clockAt(time.Unix(j.Seen, 0), now)
			}
			jobs = append(jobs, g.Platform+" · "+state+" · "+path.Base(j.Repo)+" "+j.Name)
		}
	}
	if room := TipLines - 1 - len(tail); len(jobs) > room {
		jobs = append(jobs[:room-1], fmt.Sprintf("and %d more", len(jobs)-room+1))
	}
	return Tip(append(append([]string{head}, jobs...), tail...)...)
}
