package strip

import (
	"path"
	"strings"

	"forgejo.romaine.life/romaine-life/strip-protocol"
)

// stateIcons stand in for a PR state's word wherever a PR is one of many, the strip and
// the side panel's lists, since the same few words repeat there (AGT-34, Nelson: "i
// prefer icons for repeating information"). The PR's own view in the panel shows the
// icon beside its word, so a PR opened there names what its icon means. Each is a
// color emoji (AGT-50, Nelson: "there was never any real reason to use dull, dead
// icons"), one code point that shows as an emoji without a variation selector,
// since tmux's format width counts a selector's emoji as one cell while it draws
// two. A state with none (a work machine's scanner and review gates) keeps its word.
var stateIcons = map[string]string{
	"CI running":   "\U000023F3", // hourglass: CI running
	"CI failed":    "\U0000274C", // cross: CI failed
	"conflict":     "\U0001F4A5", // collision: rebase onto its base
	"draft":        "\U0001F4DD", // memo: a draft
	"changes req.": "\U0001F527", // wrench: changes requested
	"APPROVED":     "\U0001F44D", // thumbs up: approved
	"awaiting":     "\U0001F440", // eyes: waiting on a reviewer
	"merged":       "\U0001F7E3", // purple circle, as Forgejo and GitHub mark merged
	"closed":       "\U0001F6AB", // no entry: closed without merging
}

// stepIcons stand in for a delivery step's verb, followed by what it acts on.
var stepIcons = map[string]string{
	records.StepCopying:    "\U0001F504", // arrows: Forgejo copying a GitHub module
	records.StepTaking:     "\U0001F4E6", // package: a repo taking up a module's version
	records.StepReleasing:  "\U0001F516", // bookmark: releasing a tag
	records.StepRollingOut: "\U0001F6A2", // ship: on the cluster
	records.StepReading:    "\U0001F6A2", // ship: reading the cluster
	records.StepApplying:   "\U0001F4BE", // floppy disk: its applier applying it (homesvc on the NAS, avatars/home)
	records.StepInstalling: "\U0001F4E5", // inbox tray: at-update installing it here
}

const (
	deliveringIcon = "\U0001F69A" // truck: delivering, with no step to name
	usuallyIcon    = "\U0001F501" // repeat: how long the step usually takes
	lateIcon       = "\U000023F0" // alarm clock: the step is late, past this limit
	offlineIcon    = "\U0001F4F4" // phone off: the owner can't hear Forgejo
)

// StateIcon is a PR state as its icon, or its word when it has none.
func StateIcon(state string) string {
	if icon, ok := stateIcons[state]; ok {
		return icon
	}
	return state
}

// StateNamed is a PR state as its icon and its word, for the view that explains it.
func StateNamed(state string) string {
	if icon, ok := stateIcons[state]; ok {
		return icon + " " + state
	}
	return state
}

// DeliveryLabel is what a delivering PR waits for, as the strip draws it: the step's icon,
// what it acts on unless that is the PR's own repo, the limit it is late past once it is,
// and how long it usually takes. A late step is shown here and wakes nobody (AGT-83). A
// record from an owner that doesn't send the step keeps the words.
func DeliveryLabel(n records.Note) string {
	icon, ok := stepIcons[n.DeliveryStep]
	if !ok {
		if n.Delivery == "" || n.Delivery == "delivering" {
			return deliveringIcon
		}
		return deliveringIcon + " " + n.Delivery
	}
	label := icon
	if n.DeliverySubject != "" && n.DeliverySubject != path.Base(n.Repo) {
		label += " " + n.DeliverySubject
	}
	if n.DeliveryLate > 0 {
		label += " " + lateIcon + " " + records.Took(n.DeliveryLate)
	}
	if n.DeliveryUsual > 0 {
		label += " " + usuallyIcon + " " + records.Took(n.DeliveryUsual)
	}
	return label
}

// The strip's parts each lead with an icon for what they are (ATC-152, Nelson: "my
// name has no icon", "the strip has PR as letters instead of an icon"), and
// `tmux-strip icons` lists every icon it draws.
const (
	whoIcon    = "\U0001F464" // bust: who the conversation is for
	prIcon     = "\U0001F500" // shuffle arrows: the PR in hand
	ticketIcon = "\U0001F3AB" // ticket: the work package
)

// LegendEntry is one icon the strip draws, a word for it to be found by, and what it
// means.
type LegendEntry struct {
	Icon    string `json:"icon"`
	Name    string `json:"name"`
	Meaning string `json:"meaning"`
}

// LegendSection is a part of the strip and the icons it draws.
type LegendSection struct {
	Name  string        `json:"name"`
	Icons []LegendEntry `json:"icons"`
}

// Legend is every icon the strip draws and what it means, by the part it is in, from the
// values the strip draws with; a test holds that every one of them is listed.
func Legend() []LegendSection {
	pr := []LegendEntry{{prIcon, "pr", "the PR in hand; — when there is none"}}
	for _, s := range stateOrder {
		pr = append(pr, LegendEntry{stateIcons[s], strings.ToLower(strings.ReplaceAll(strings.TrimSuffix(s, "."), " ", "-")), "PR state: " + s})
	}
	pr = append(pr,
		LegendEntry{deliveringIcon, "delivering", "delivering, with no step to name"},
		LegendEntry{stepIcons[records.StepCopying], "copying", "delivering: Forgejo copying a GitHub module"},
		LegendEntry{stepIcons[records.StepTaking], "taking", "delivering: a repo taking up a module's version"},
		LegendEntry{stepIcons[records.StepReleasing], "releasing", "delivering: releasing"},
		LegendEntry{stepIcons[records.StepRollingOut], "rolling-out", "delivering: rolling out on the cluster, or reading it"},
		LegendEntry{stepIcons[records.StepApplying], "applying", "delivering: what runs it applying it (homesvc on the NAS, avatars/home)"},
		LegendEntry{stepIcons[records.StepInstalling], "installing", "delivering: at-update installing it here"},
		LegendEntry{lateIcon, "late", "the delivery step is late, past this limit: three times its usual time and at least 10m, or 30m with no usual time; strip-owner still follows it and wakes the session only if it fails"},
		LegendEntry{usuallyIcon, "usually", "how long the delivery step usually takes"},
		LegendEntry{offlineIcon, "offline", "the PR's state may be behind: the owner can't hear Forgejo"},
	)
	return []LegendSection{
		{"who", []LegendEntry{{whoIcon, "who", "who the conversation is for, after its theme when it has one"}}},
		{"plan", []LegendEntry{
			{"◌", "planned", "a planned PR, not opened yet"},
			{"○", "opened", "a PR opened"},
			{"◔", "in-review", "a PR awaiting review, or approved"},
			{"●", "merged", "merged"},
			{"◑", "releasing", "merged, releasing or delivering"},
			{"◕", "reaching", "merged, reaching its last places: downstream, the cluster, its applier, the install"},
			{"!", "attention", "a PR that needs someone: a conflict, changes requested, a problem"},
			{"×", "failed", "a PR whose CI or release failed, or one closed"},
			{"─", "step", "between the plan's steps; ( ) holds a step's PRs side by side"},
		}},
		{"pr", pr},
		{"work-package", []LegendEntry{{ticketIcon, "work-package", "the work package; — when there is none"}}},
		{"follow-ups", []LegendEntry{
			{followUpWaiting, "waiting", "a follow-up waiting for a session"},
			{followUpSpawned, "started", "a follow-up a session was started for"},
			{followUpClosed, "closed", "a follow-up closed"},
		}},
		{"reviews", []LegendEntry{
			{reviewIcon, "reviews", "architecture reviews the agent asked for on its own proposals, how many; amber while one runs; a click opens what each said"},
		}},
		{"background", []LegendEntry{
			{agentIcons[0], "agent", "a running agent; each one running has its own robot"},
			{waitIcons["shell"], "shell", "a background shell command"},
			{waitIcons["monitor"], "monitor", "a monitor"},
		}},
		{"usage", []LegendEntry{
			{contextIcon, "context", "the context claude holds, of its window; the conversation's cost follows; a click on the usage opens the account, how it bills and its limits"},
			{compactedIcon, "compacted", "times the context compacted"},
			{callsIcon, "calls", "the latest message's calls to Claude and what each cost on average, at API prices"},
			{carryIcon, "carrying-cost", "what re-reading the conversation beyond a fresh session's start cost the latest message"},
			{fiveHourIcon, "5h-limit", "the account's 5-hour limit, how much is used and when it starts again; ∞ when the account has none"},
			{weekIcon, "weekly-limit", "the account's weekly limit, how much is used and when it starts again"},
		}},
		{"ci", []LegendEntry{
			{ciIcon, "ci", "Forgejo's CI, the same on every strip; a click opens its jobs and merge-queue's line"},
			{ciRunningIcon, "running", "CI jobs running"},
			{ciWaitingIcon, "waiting", "CI jobs waiting for a runner; amber once the oldest has waited over 10 minutes"},
			{ciOldestIcon, "oldest", "how long the oldest waiting job has waited"},
			{ciQueuedIcon, "queued", "PRs in merge-queue's line"},
			{ciIdleIcon, "idle", "nothing running, waiting or queued when CI was last read"},
			{ciReadFailIcon, "read-failed", "CI can't be read now; how long ago it last was"},
		}},
		{"side-panel", []LegendEntry{{"›", "side-panel", "opens the side panel; +N is how many PRs and work packages it holds"}}},
	}
}

// stateOrder is the PR states in the order a PR meets them, for the legend.
var stateOrder = []string{"draft", "CI running", "CI failed", "conflict", "awaiting", "changes req.", "APPROVED", "merged", "closed"}
