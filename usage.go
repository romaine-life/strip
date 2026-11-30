package strip

import (
	"encoding/json"
	"fmt"
	"strings"
	"time"
)

// Usage is what the conversation's claude said of itself as its last turn ended (ATC-96):
// the tokens in its context and the model's window, as /context counts them, how often
// it has compacted, and what its claude process has cost. Claude counts cost from its own
// start, so a session resumed in a new process starts again from nothing: PriorUSD is what
// the conversation's earlier processes cost, and Process tells them apart.
type Usage struct {
	ContextTokens int     `json:"contextTokens"`
	ContextWindow int     `json:"contextWindow"`
	Compactions   int     `json:"compactions"`
	CostUSD       float64 `json:"costUSD"`
	Process       string  `json:"process,omitempty"`
	PriorUSD      float64 `json:"priorUSD,omitempty"`
	Observed      int64   `json:"observed"`
}

// TotalUSD is what the conversation has cost, every claude process of it.
func (u Usage) TotalUSD() float64 { return u.PriorUSD + u.CostUSD }

// Report is what at-claude sends as a turn ends, through `tmux-strip usage`. RateLimits
// is claude's get_usage rate_limits, present only when that claude is on the
// subscription.
type Report struct {
	ContextTokens int             `json:"contextTokens"`
	ContextWindow int             `json:"contextWindow"`
	Compactions   int             `json:"compactions"`
	CostUSD       float64         `json:"costUSD"`
	Process       string          `json:"process,omitempty"`
	RateLimits    json.RawMessage `json:"rateLimits,omitempty"`
	ObservedAt    time.Time       `json:"observedAt"`
}

// HasLimits says whether the report carries the account's limits.
func (r Report) HasLimits() bool {
	raw := strings.TrimSpace(string(r.RateLimits))
	return raw != "" && raw != "null"
}

// SetUsage keeps u as the conversation's usage, unless what it holds was read later. A
// report from another claude process than the one held carries the held cost forward.
func (s Store) SetUsage(u Usage) error {
	return s.update(func(m *Model) error {
		m.Usage = m.Usage.next(u)
		return nil
	})
}

// next is the usage held once u is reported.
func (held *Usage) next(u Usage) *Usage {
	if held == nil {
		return &u
	}
	if held.Observed > u.Observed {
		return held
	}
	u.PriorUSD = held.PriorUSD
	if u.Process != held.Process {
		u.PriorUSD += held.CostUSD
	}
	return &u
}

// Limits are the account's usage windows the strip draws, from claude's get_usage
// rate_limits. Utilization is a percentage.
type Limits struct {
	FiveHour *Window `json:"five_hour"`
	SevenDay *Window `json:"seven_day"`
}

// Window is one usage window: how much of it is used, and when it starts again.
type Window struct {
	Utilization float64   `json:"utilization"`
	ResetsAt    time.Time `json:"resets_at"`
}

// ParseLimits reads claude's rate_limits.
func ParseLimits(raw []byte) (Limits, error) {
	var l Limits
	err := json.Unmarshal(raw, &l)
	return l, err
}

func (l Limits) windows() []struct {
	name string
	w    *Window
} {
	return []struct {
		name string
		w    *Window
	}{{fiveHourIcon, l.FiveHour}, {weekIcon, l.SevenDay}}
}

// Due says whether the reading no longer says how the account stands: it has no window,
// or one has started again since.
func (l Limits) Due(now time.Time) bool {
	any := false
	for _, w := range l.windows() {
		if w.w == nil {
			continue
		}
		any = true
		if !w.w.ResetsAt.IsZero() && !w.w.ResetsAt.After(now) {
			return true
		}
	}
	return !any
}

const (
	usageFull = "#F07178" // a window used up: the strip's red, as a failed check
	usageLow  = "#FFB454" // a window 80% used
	usageDim  = "#8A9199"
)

// The usage part's icons stand in for its words, as the PR part's do (AGT-36, Nelson:
// "how about 'ctx' for context?"; AGT-34).
const (
	contextIcon   = "\U0001F9E0" // brain: the context claude holds, of its window
	compactedIcon = "\U0001FA97" // accordion: times the context compacted
	fiveHourIcon  = "\U0001F554" // five o'clock: the 5-hour limit (ATC-152)
	weekIcon      = "\U0001F4C5" // calendar: the weekly limit (ATC-152)
)

// UsageLine is the strip's usage part: the conversation's context and cost, then the
// account's windows, each with how much is used and when it starts again. A window whose
// reset has passed is left out, since its reading no longer holds. A reading with no
// 5-hour window says so, since the account had one until Anthropic dropped it for Ultra
// (SES-251). It is style and fixed text, so tmux draws it as it is.
func UsageLine(u *Usage, l *Limits, now time.Time) string {
	var groups []string
	if u != nil && u.ContextWindow > 0 {
		parts := []string{contextIcon + " " + compactTokens(u.ContextTokens) + "/" + compactTokens(u.ContextWindow)}
		if u.Compactions > 0 {
			parts = append(parts, fmt.Sprintf("%s %d", compactedIcon, u.Compactions))
		}
		parts = append(parts, fmt.Sprintf("$%.2f", u.TotalUSD()))
		groups = append(groups, strings.Join(parts, " · "))
	}
	if l != nil {
		var parts []string
		if l.FiveHour == nil {
			parts = append(parts, "#[fg="+usageDim+"]"+fiveHourIcon+" ∞#[fg=default]")
		}
		for _, w := range l.windows() {
			if w.w == nil || (!w.w.ResetsAt.IsZero() && !w.w.ResetsAt.After(now)) {
				continue
			}
			text := fmt.Sprintf("%s %d%%", w.name, int(w.w.Utilization+0.5))
			switch {
			case w.w.Utilization >= 100:
				text = "#[fg=" + usageFull + "]" + text + "#[fg=default]"
			case w.w.Utilization >= 80:
				text = "#[fg=" + usageLow + "]" + text + "#[fg=default]"
			}
			if !w.w.ResetsAt.IsZero() {
				text += " #[fg=" + usageDim + "]" + resetTime(w.w.ResetsAt, now) + "#[fg=default]"
			}
			parts = append(parts, text)
		}
		if len(parts) > 0 {
			groups = append(groups, strings.Join(parts, " · "))
		}
	}
	return strings.Join(groups, " │ ")
}

// compactTokens writes a token count short: 950, 105k, 1M, 1.5M.
func compactTokens(n int) string {
	switch {
	case n < 1000:
		return fmt.Sprint(n)
	case n < 999_500:
		return fmt.Sprintf("%dk", (n+500)/1000)
	default:
		return strings.TrimSuffix(fmt.Sprintf("%.1f", float64(n)/1e6), ".0") + "M"
	}
}

// resetTime is when a window starts again, in local time: the time alone within a day,
// else the weekday too; on the hour, the hour alone (8am).
func resetTime(at, now time.Time) string {
	at = at.In(now.Location())
	clock := strings.Replace(strings.ToLower(at.Format("3:04PM")), ":00", "", 1)
	if at.Sub(now) < 24*time.Hour {
		return clock
	}
	return at.Format("Mon") + " " + clock
}
