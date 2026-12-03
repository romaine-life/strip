package strip

import (
	"strings"
	"testing"
	"time"
)

// What claude's get_usage answered on the subscription (ATC-96), cut to what matters.
const getUsageLimits = `{"five_hour":null,"seven_day":{"utilization":100,"resets_at":"2026-11-18T15:59:59.741871+00:00","limit_dollars":null},"seven_day_opus":null,"limits":[{"kind":"weekly_all","percent":100}]}`

func TestUsageLineShowsContextCostAndTheAccount(t *testing.T) {
	pacific := time.FixedZone("PST", -8*3600)
	now := time.Date(2026, 11, 14, 21, 0, 0, 0, pacific)
	l, err := ParseLimits([]byte(getUsageLimits))
	if err != nil {
		t.Fatal(err)
	}
	u := &Usage{ContextTokens: 104935, ContextWindow: 1000000, CostUSD: 0.9691}
	week := "#[fg=#F07178]" + weekIcon + " 100%#[fg=default] #[fg=#8A9199]Wed 7:59am#[fg=default]"
	// The subscription had a 5-hour window until Ultra dropped it (SES-251): its absence is said.
	noFiveHour := "#[fg=#8A9199]" + fiveHourIcon + " ∞#[fg=default] · "
	// Each group is the usage range, which opens the usage view on a click (ATC-252).
	want := "#[range=user|usage]" + contextIcon + " 105k/1M · $0.97#[norange] │ #[range=user|usage]" + noFiveHour + week + "#[norange]"
	if got := UsageLine(u, &l, nil, now); got != want {
		t.Fatalf("got  %q\nwant %q", got, want)
	}
	u.Compactions = 2
	if got := UsageLine(u, nil, nil, now); got != inUsageRange(contextIcon+" 105k/1M · "+compactedIcon+" 2 · $0.97") {
		t.Fatalf("with no account reading: %q", got)
	}
	// The latest message's calls and carrying cost follow the conversation's cost (ATC-257).
	u.Message = &MessageSpend{USD: 0.99, Calls: 16, PerCallUSD: 0.062, CarryingUSD: 0.25}
	if got := UsageLine(u, nil, nil, now); got != inUsageRange(contextIcon+" 105k/1M · "+compactedIcon+" 2 · $0.97 · "+callsIcon+" 16 × 6.2¢ · "+carryIcon+" +25¢") {
		t.Fatalf("with the latest message's spend: %q", got)
	}
	for usd, want := range map[float64]string{0: "0.0¢", 0.0004: "<0.1¢", 0.062: "6.2¢", 0.25: "25¢", 1.5: "$1.50"} {
		if got := cents(usd); got != want {
			t.Errorf("cents(%v) = %q, want %q", usd, got, want)
		}
	}
	if got := UsageLine(nil, &l, nil, now); got != inUsageRange(noFiveHour+week) {
		t.Fatalf("with no usage of its own: %q", got)
	}
}

// Every window says when it starts again, however little is used; one near its limit is
// amber; within a day, its reset is the time alone, and on the hour the hour alone.
func TestUsageLineColoursAndResets(t *testing.T) {
	now := time.Date(2026, 11, 14, 12, 0, 0, 0, time.UTC)
	l := Limits{
		FiveHour: &Window{Utilization: 84.6, ResetsAt: now.Add(2 * time.Hour)},
		SevenDay: &Window{Utilization: 30, ResetsAt: now.Add(72 * time.Hour)},
	}
	want := inUsageRange("#[fg=#FFB454]" + fiveHourIcon + " 85%#[fg=default] #[fg=#8A9199]2pm#[fg=default] · " + weekIcon + " 30% #[fg=#8A9199]Tue 12pm#[fg=default]")
	if got := UsageLine(nil, &l, nil, now); got != want {
		t.Fatalf("got  %q\nwant %q", got, want)
	}
	l.FiveHour.Utilization = 12
	l.FiveHour.ResetsAt = now.Add(90 * time.Minute)
	if got := UsageLine(nil, &l, nil, now); got != inUsageRange(fiveHourIcon+" 12% #[fg=#8A9199]1:30pm#[fg=default] · "+weekIcon+" 30% #[fg=#8A9199]Tue 12pm#[fg=default]") {
		t.Fatalf("%q", got)
	}
}

// A window whose reset has passed no longer says how the account stands: it is left out,
// and the reading is due to be read again.
func TestAWindowPastItsResetIsDue(t *testing.T) {
	now := time.Date(2026, 11, 19, 0, 0, 0, 0, time.UTC)
	l, _ := ParseLimits([]byte(getUsageLimits))
	if !l.Due(now) {
		t.Fatal("a reading past its reset isn't due")
	}
	if got := UsageLine(nil, &l, nil, now); got != inUsageRange("#[fg=#8A9199]"+fiveHourIcon+" ∞#[fg=default]") {
		t.Fatalf("a window past its reset was drawn: %q", got)
	}
	if l.Due(now.Add(-120 * time.Hour)) {
		t.Fatal("a current reading is due")
	}
	if !(Limits{}).Due(now) {
		t.Fatal("a reading with no window isn't due")
	}
}

func TestCompactTokens(t *testing.T) {
	for n, want := range map[int]string{950: "950", 1000: "1k", 104935: "105k", 999_499: "999k", 999_500: "1M", 1_000_000: "1M", 1_500_000: "1.5M"} {
		if got := compactTokens(n); got != want {
			t.Errorf("%d: %q, want %q", n, got, want)
		}
	}
}

func TestReportHasLimits(t *testing.T) {
	for raw, want := range map[string]bool{"": false, "null": false, " null ": false, getUsageLimits: true} {
		if got := (Report{RateLimits: []byte(raw)}).HasLimits(); got != want {
			t.Errorf("%q: %v", raw, got)
		}
	}
}

// Claude counts a resumed session's cost from nothing in its new process, so the strip adds
// what the conversation's earlier processes cost; a report older than the one held is
// dropped.
func TestCostCarriesAcrossClaudeProcesses(t *testing.T) {
	var held *Usage
	for _, r := range []Usage{
		{Process: "a", CostUSD: 1, Observed: 1},
		{Process: "a", CostUSD: 2.5, Observed: 2},
		{Process: "b", CostUSD: 0.25, Observed: 3},
		{Process: "a", CostUSD: 9, Observed: 2}, // late, from before the resume
		{Process: "b", CostUSD: 0.5, Observed: 4},
		{Process: "c", CostUSD: 0.1, Observed: 5},
	} {
		held = held.next(r)
	}
	if held.TotalUSD() != 3.1 || held.CostUSD != 0.1 {
		t.Fatalf("%+v: total %v", *held, held.TotalUSD())
	}
	if got := UsageLine(&Usage{ContextTokens: 1, ContextWindow: 1000, CostUSD: 0.5, PriorUSD: 2.5}, nil, nil, time.Now()); got != inUsageRange(contextIcon+" 1/1k · $3.00") {
		t.Fatalf("%q", got)
	}
}

func TestTheBalanceShowsOnlyOnAnAPIKeyConversation(t *testing.T) {
	now := time.Now()
	b := &Balance{Cents: 4321, Currency: "USD", Observed: now.Unix()}
	sub := &Usage{ContextTokens: 1, ContextWindow: 1000, CostUSD: 0.5}
	if got := UsageLine(sub, nil, b, now); strings.Contains(got, keyIcon) {
		t.Fatalf("a subscription conversation shows the key: %q", got)
	}
	key := *sub
	key.APIKey = true
	want := inUsageRange(contextIcon+" 1/1k · $0.50") + " │ #[range=user|balance]" + keyIcon + " $43.21#[norange]"
	if got := UsageLine(&key, nil, b, now); got != want {
		t.Fatalf("got %q, want %q", got, want)
	}
}

func TestTheBalancePartSaysHowItStands(t *testing.T) {
	now := time.Now().Unix()
	for _, c := range []struct {
		b    *Balance
		want string
	}{
		{nil, keyIcon + " #[fg=#8A9199]—#[fg=default]"},
		{&Balance{SignedOut: true}, keyIcon + " #[fg=#FFB454]sign in#[fg=default]"},
		{&Balance{Cents: 0, Observed: now}, keyIcon + " #[fg=#F07178]$0.00#[fg=default]"},
		{&Balance{Cents: 950, Observed: now}, keyIcon + " #[fg=#FFB454]$9.50#[fg=default]"},
		{&Balance{Cents: 950, AutoReload: true, Observed: now}, keyIcon + " $9.50"},
		{&Balance{Cents: 123456, Currency: "EUR", Observed: now}, keyIcon + " 1234.56 EUR"},
		{&Balance{Cents: -5, Observed: now}, keyIcon + " #[fg=#F07178]-$0.05#[fg=default]"},
	} {
		want := "#[range=user|balance]" + c.want + "#[norange]"
		if got := BalanceLine(c.b); got != want {
			t.Errorf("%+v: got %q, want %q", c.b, got, want)
		}
	}
}
