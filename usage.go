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
	// APIKey says the conversation's claude bills to the Anthropic API key, so its strip
	// shows the key's balance (SES-397).
	APIKey bool `json:"apiKey,omitempty"`
	// Account is who the conversation's claude is signed in as (ATC-252).
	Account *Account `json:"account,omitempty"`
	// Message is what the conversation's latest message cost (ATC-257).
	Message *MessageSpend `json:"message,omitempty"`
}

// MessageSpend is what a message's calls to Claude cost at API prices, as at-claude
// prices them (ATC-257): in all, how many there were and what each cost on average, and
// what re-reading the conversation beyond what its session's first call read cost it,
// which a fresh session wouldn't pay.
type MessageSpend struct {
	USD         float64 `json:"usd"`
	Calls       int     `json:"calls"`
	PerCallUSD  float64 `json:"perCallUSD"`
	CarryingUSD float64 `json:"carryingUSD"`
}

// Account is who a claude is signed in as and how it bills, as its startup handshake
// (initialize) names it (ATC-252): on the subscription, the email, organization and plan;
// on an API key, where the key comes from (apiKeySource), which on the subscription is
// empty. The side panel's usage view shows it.
type Account struct {
	Email            string `json:"email,omitempty"`
	Organization     string `json:"organization,omitempty"`
	SubscriptionType string `json:"subscriptionType,omitempty"`
	APIKeySource     string `json:"apiKeySource,omitempty"`
	TokenSource      string `json:"tokenSource,omitempty"`
	APIProvider      string `json:"apiProvider,omitempty"`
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
	// APIKey says the claude bills to the Anthropic API key (SES-397).
	APIKey bool `json:"apiKey,omitempty"`
	// Account is who the claude is signed in as, from its handshake (ATC-252).
	Account *Account `json:"account,omitempty"`
	// Message is what the latest message cost, when at-claude could price it (ATC-257).
	Message *MessageSpend `json:"message,omitempty"`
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

// Balance is the prepaid credit left on the Anthropic API key's Console organization
// (SES-397), from strip-owner's newest reading, never the conversation's records. Anthropic
// gives it only to a signed-in Console session, so strip-owner reads it with a Chrome
// profile of its own. SignedOut says that sign-in is gone; Failed is why the newest read
// didn't land, when it didn't, and the amount is then the last one read.
type Balance struct {
	Cents      int64  `json:"cents"`
	Currency   string `json:"currency"`
	AutoReload bool   `json:"autoReload,omitempty"`
	Observed   int64  `json:"observed"`
	SignedOut  bool   `json:"signedOut,omitempty"`
	Failed     string `json:"failed,omitempty"`
}

// UsageRange is the strip's range for the usage part, but for the balance, which has its
// own: a click on it opens the usage view, with the account, its billing and its limits
// (ATC-252).
const UsageRange = "usage"

// inUsageRange puts a group of the usage part in UsageRange.
func inUsageRange(text string) string {
	return "#[range=user|" + UsageRange + "]" + text + "#[norange]"
}

// BalanceRange is the strip's range for the balance part, which opens its view.
const BalanceRange = "balance"

// keyIcon marks the API key's balance on the strip (SES-397).
const keyIcon = "\U0001F511"

// balanceLow is the balance, in cents, the strip draws in amber.
const balanceLow = 1000

// Amount is the balance as money: $12.34, or the amount and its currency for another.
func (b Balance) Amount() string {
	cents := b.Cents
	sign := ""
	if cents < 0 {
		sign, cents = "-", -cents
	}
	text := fmt.Sprintf("%s%d.%02d", sign, cents/100, cents%100)
	if b.Currency == "" || strings.EqualFold(b.Currency, "USD") {
		return strings.Replace(text, sign, sign+"$", 1)
	}
	return text + " " + strings.ToUpper(b.Currency)
}

// BalanceLine is the balance part: the key, then what is left, red at nothing and amber
// when low without auto-reload; "sign in" when the Console sign-in is gone, and a dim dash
// before a first reading. A click on it opens its view.
func BalanceLine(b *Balance) string {
	text := keyIcon + " #[fg=" + usageDim + "]—#[fg=default]"
	switch {
	case b == nil:
	case b.SignedOut:
		text = keyIcon + " #[fg=" + usageLow + "]sign in#[fg=default]"
	case b.Observed == 0:
	case b.Cents <= 0:
		text = keyIcon + " #[fg=" + usageFull + "]" + b.Amount() + "#[fg=default]"
	case b.Cents < balanceLow && !b.AutoReload:
		text = keyIcon + " #[fg=" + usageLow + "]" + b.Amount() + "#[fg=default]"
	default:
		text = keyIcon + " " + b.Amount()
	}
	return "#[range=user|" + BalanceRange + "]" + text + "#[norange]"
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
	callsIcon     = "\U0001F4DE" // telephone: the latest message's calls, and each one's cost
	carryIcon     = "\U0001F392" // backpack: what carrying the conversation cost it
	fiveHourIcon  = "\U0001F554" // five o'clock: the 5-hour limit (ATC-152)
	weekIcon      = "\U0001F4C5" // calendar: the weekly limit (ATC-152)
)

// UsageLine is the strip's usage part: the conversation's context and cost, the API key's
// balance when the conversation bills to it (SES-397), then the account's windows, each with how much is used and when it starts again. A window whose
// reset has passed is left out, since its reading no longer holds. A reading with no
// 5-hour window says so, since the account had one until Anthropic dropped it for Ultra
// (SES-251). It is style and fixed text, so tmux draws it as it is. Each group but the
// balance is in UsageRange, so a click on it opens the usage view (ATC-252).
func UsageLine(u *Usage, l *Limits, b *Balance, now time.Time) string {
	var groups []string
	if u != nil && u.ContextWindow > 0 {
		parts := []string{contextIcon + " " + compactTokens(u.ContextTokens) + "/" + compactTokens(u.ContextWindow)}
		if u.Compactions > 0 {
			parts = append(parts, fmt.Sprintf("%s %d", compactedIcon, u.Compactions))
		}
		parts = append(parts, fmt.Sprintf("$%.2f", u.TotalUSD()))
		if m := u.Message; m != nil && m.Calls > 0 {
			// The latest message's calls and what carrying the conversation cost it, in
			// the same place every time (ATC-257, Nelson: on an answer's stamp the eye
			// has to find them).
			parts = append(parts, fmt.Sprintf("%s %d × %s", callsIcon, m.Calls, cents(m.PerCallUSD)),
				carryIcon+" +"+cents(m.CarryingUSD))
		}
		groups = append(groups, inUsageRange(strings.Join(parts, " · ")))
	}
	if u != nil && u.APIKey {
		groups = append(groups, BalanceLine(b))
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
			groups = append(groups, inUsageRange(strings.Join(parts, " · ")))
		}
	}
	return strings.Join(groups, " │ ")
}

// cents is a small amount in cents, to a tenth of one under ten, and a dollar or more
// in dollars, as at-claude's answer stamps write it.
func cents(usd float64) string {
	c := usd * 100
	switch {
	case c >= 100:
		return fmt.Sprintf("$%.2f", usd)
	case c >= 10:
		return fmt.Sprintf("%.0f¢", c)
	case c > 0 && c < 0.1:
		return "<0.1¢"
	}
	return fmt.Sprintf("%.1f¢", c)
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

// UsageTip is the usage part's tip: the context claude holds and how often it compacted,
// what the conversation and its latest message cost, each of the account's windows with
// how much is used and when it starts again, and who claude is signed in as.
func UsageTip(u *Usage, l *Limits, now time.Time) string {
	var lines []string
	if u != nil && u.ContextWindow > 0 {
		context := "Context: " + compactTokens(u.ContextTokens) + " of " + compactTokens(u.ContextWindow) + " tokens"
		if u.Compactions > 0 {
			context += ", compacted " + plural(u.Compactions, "time")
		}
		lines = append(lines, context, fmt.Sprintf("The conversation has cost $%.2f", u.TotalUSD()))
		if m := u.Message; m != nil && m.Calls > 0 {
			lines = append(lines, fmt.Sprintf("Latest message: %s at %s each, +%s carrying", plural(m.Calls, "call"), cents(m.PerCallUSD), cents(m.CarryingUSD)))
		}
	}
	if l != nil {
		if l.FiveHour == nil {
			lines = append(lines, "5-hour limit: none on this account")
		}
		for _, w := range []struct {
			name string
			w    *Window
		}{{"5-hour limit", l.FiveHour}, {"Weekly limit", l.SevenDay}} {
			if w.w == nil {
				continue
			}
			text := fmt.Sprintf("%s: %d%% used", w.name, int(w.w.Utilization+0.5))
			switch {
			case w.w.ResetsAt.IsZero():
			case !w.w.ResetsAt.After(now):
				text = w.name + ": started again " + clockAt(w.w.ResetsAt, now) + ", not read since"
			default:
				text += ", resets " + resetTime(w.w.ResetsAt, now)
			}
			lines = append(lines, text)
		}
	}
	if len(lines) == 0 {
		return ""
	}
	if u != nil && u.Account != nil {
		lines = append(lines, accountWords(*u.Account))
	}
	return Tip(lines...)
}

// accountWords is who a claude is signed in as and how it bills.
func accountWords(a Account) string {
	switch {
	case a.APIKeySource != "":
		return "Billed to the API key, from " + a.APIKeySource
	case a.Email != "" && a.SubscriptionType != "":
		return "Signed in as " + a.Email + " · " + a.SubscriptionType
	case a.Email != "":
		return "Signed in as " + a.Email
	}
	return ""
}

// BalanceTip is the balance part's tip: the API key's prepaid credit, whether it reloads
// itself, and that the newest read didn't land when it didn't.
func BalanceTip(b *Balance) string {
	switch {
	case b == nil, b.Observed == 0 && !b.SignedOut:
		return Tip("API key balance: not read yet")
	case b.SignedOut && b.Observed == 0:
		return Tip("API key balance: the Console sign-in is gone")
	case b.SignedOut:
		return Tip("API key balance: the Console sign-in is gone", "Last read: "+b.Amount())
	}
	reload := "Auto-reload is off"
	if b.AutoReload {
		reload = "Auto-reload is on"
	}
	// b.Failed is the reader's error, for its log: the person reads that the read failed.
	failed := ""
	if b.Failed != "" {
		failed = "The newest read failed"
	}
	return Tip("API key balance: "+b.Amount(), reload, failed)
}
