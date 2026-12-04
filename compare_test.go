package strip

// The Rust crate side by side with this package (ATT-101). TestCompare writes cases and the
// Go's answers into $CMP_DIR/cases.jsonl, for the Rust crate's compare test
// (rust/src/compare.rs) to run through the Rust and compare. TestCompareServe and
// TestCompareClient are the Go halves of the store over strip-owner's socket: a Go server for
// a Rust client, and a Go client for a Rust server. Each is skipped unless its variable is
// set; README.md says how to run them.

import (
	"encoding/json"
	"errors"
	"fmt"
	mrand "math/rand/v2"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"testing"
	"time"

	"forgejo.romaine.life/romaine-life/strip-protocol"
	"forgejo.romaine.life/romaine-life/strip-store"
	"forgejo.romaine.life/romaine-life/strip/haiku"
)

type cmpCase struct {
	Op  string          `json:"op"`
	In  json.RawMessage `json:"in"`
	Out []string        `json:"out"`
}

var cr = mrand.New(mrand.NewPCG(101, 52))

var cmpPieces = []string{"", "a", "Z", "#", "##", "\x1b[31m", "\x00", "\t", "\n", "\r\n", " ", "  ", "é", "…", "😀",
	"\u2028", "\u00a0", "/", ":", "\\", "—", "›", "ſ", "K", "İ", "ı", "ß", "{reply}", "{sentence}", "{repo}", "{ticket}",
	"{transcript}", "{proposal}", "*", "[", "]", "\"", "fix the box", "o/r", "AGT-12", "42", "x"}

func codd() string {
	var b strings.Builder
	for n := cr.IntN(5); n > 0; n-- {
		b.WriteString(cmpPieces[cr.IntN(len(cmpPieces))])
	}
	return b.String()
}

func cpick[T any](xs ...T) T { return xs[cr.IntN(len(xs))] }
func cmaybe(p int) bool      { return cr.IntN(100) < p }

func cstr(p int, real ...string) string {
	switch {
	case !cmaybe(p):
		return ""
	case len(real) > 0 && cmaybe(70):
		return cpick(real...)
	}
	return codd()
}

func cint(p int, most int64) int64 {
	if !cmaybe(p) {
		return 0
	}
	return cr.Int64N(most)
}

var (
	cmpRepos  = []string{"o/a", "o/b", "romaine-life/strip", "a", "x/y/z", "o/at-tmux", "agent-tools", ""}
	cmpURLs   = []string{"u1", "u2", "u3", "https://x/o/a/1", "https://x/o/b/2", "u9"}
	cmpStates = []string{"CI running", "CI failed", "conflict", "draft", "changes req.", "APPROVED", "awaiting", "merged", "closed", "wiz 2", ""}
	cmpSteps  = []string{records.StepCopying, records.StepTaking, records.StepReleasing, records.StepRollingOut, records.StepReading, records.StepApplying, records.StepInstalling, "", "bogus"}
	cmpStages = []string{records.StageDownstream, records.StageCluster, records.StageApply, records.StageInstall, records.StageRelease, ""}
	cmpChecks = []string{records.CheckRunning, records.CheckWaiting, records.CheckFailed, records.CheckPassed, ""}
	cmpIDs    = []string{"42", "TMUX-42", "AGT-1", "7", "HOMECFG-199", "2718", "ATC-106"}
)

func cnote() records.Note {
	n := records.Note{Host: cstr(40, "forgejo"), Repo: cpick(cmpRepos...), Number: cr.IntN(4), Title: cstr(50), URL: cpick(cmpURLs...),
		State: cpick(cmpStates...), Detail: cstr(40), Updated: cint(90, 500), Session: cstr(30, "one"), Head: cstr(50, "h"),
		Opened: cint(60, 500), Ahead: cstr(40, cmpURLs...), Release: cpick(cmpChecks...), Delivery: cstr(40, "delivering", "releasing r"),
		DeliveryStage: cpick(cmpStages...), DeliveryStep: cpick(cmpSteps...), DeliverySubject: cstr(40, "r", "web", "a"),
		DeliveryUsual: cint(30, 8000), DeliveryLate: cint(20, 8000), Problem: cstr(15), Delivered: cmaybe(20)}
	if n.Number == 0 && cmaybe(50) {
		n.Merge = cpick("abcdef1234567", "ab", "é1234567890")
	}
	return n
}

func cnotes(n int) []records.Note {
	var out []records.Note
	for range cr.IntN(n) {
		out = append(out, cnote())
	}
	return out
}

func cticket() Ticket {
	t := Ticket{ID: cpick(cmpIDs...), Key: cstr(50, cmpIDs...), Title: cstr(50), URL: cstr(10, "https://t/1"), Seen: cint(80, 100), IsCleared: cmaybe(30)}
	t.Info.Status, t.Info.Priority, t.Info.Assignee = cstr(40), cstr(20), cstr(20)
	return t
}

func cusage() *Usage {
	if !cmaybe(60) {
		return nil
	}
	u := &Usage{ContextTokens: int(cint(90, 2_000_000)), ContextWindow: cpick(0, 1000, 200000, 1000000), Compactions: int(cint(30, 5)),
		CostUSD: cpick(0, 0.5, 0.9691, 12.345, 1e-9, 0.005, 0.125), Process: cstr(50, "a", "b"), PriorUSD: cpick(0, 2.5, 0.001),
		Observed: cint(80, 10), APIKey: cmaybe(30)}
	if cmaybe(40) {
		u.Message = &MessageSpend{USD: 0.99, Calls: cpick(0, 1, 16), PerCallUSD: cpick(0, 0.0004, 0.062, 0.25, 1.5, 0.0999, 0.001), CarryingUSD: cpick(0, 0.25, 0.00049, 3.0)}
	}
	if cmaybe(20) {
		u.Account = &Account{Email: cstr(50), SubscriptionType: cstr(50, "max")}
	}
	return u
}

func cstate() State {
	st := State{Focus: Focus{Person: cstr(60, "nelson", "ann"), Team: cstr(30, "panel"), Ticket: cstr(50, cmpIDs...)}}
	for range cr.IntN(4) {
		st.Tickets = append(st.Tickets, cticket())
	}
	for range cr.IntN(3) {
		st.History = append(st.History, Entry{At: cint(90, 50), Text: cstr(80, "x"), URL: cstr(30)})
	}
	if cmaybe(40) {
		st.Cleared = map[string]int64{}
		for range cr.IntN(3) {
			st.Cleared[cpick(cmpURLs...)] = cint(80, 500)
		}
	}
	st.TranscriptRead = cint(20, 99)
	if cmaybe(50) {
		st.Card = Card{Seq: cint(50, 5), Reading: cmaybe(30), Working: cmaybe(30), Send: cstr(40, "Look at: {sentence}"), Dropped: int(cint(20, 3)), Error: cstr(20)}
		if cmaybe(60) {
			st.Card.Lines = []CardLine{}
			for range cr.IntN(3) {
				st.Card.Lines = append(st.Card.Lines, CardLine{Text: cstr(90), Asked: cmaybe(40), Sent: cmaybe(20)})
			}
		}
	}
	if cmaybe(50) {
		st.Plan = &Plan{}
		if cmaybe(85) {
			st.Plan.Steps = [][]string{}
			for range cr.IntN(4) {
				var step []string
				for range 1 + cr.IntN(2) {
					step = append(step, cpick("a", "b", "c", "at-tmux", "agent-tools", "o/b", "strip"))
				}
				st.Plan.Steps = append(st.Plan.Steps, step)
			}
		}
		for range cr.IntN(2) {
			st.Plan.Before = append(st.Plan.Before, cnote().Key())
		}
	}
	for range cr.IntN(3) {
		st.FollowUps = append(st.FollowUps, FollowUp{ID: cpick("1", "2", "162"), Key: cstr(70, "AGT-1", "ATC-162"), Title: cstr(60), Spawned: cint(40, 9), Closed: cmaybe(30), Status: cstr(40, "New"), Filed: cint(50, 9)})
	}
	st.Usage = cusage()
	st.Closed = cstr(20, "ATC-106")
	if cmaybe(30) {
		st.Check = &Check{ID: cpick("c1", "c2"), Kind: cpick("", ProblemCheck), Started: cint(50, 9), Running: cmaybe(50), Answer: cstr(40)}
	}
	for range cr.IntN(3) {
		st.Reviews = append(st.Reviews, Review{ID: cpick("r1", "r2"), Started: cint(50, 9), Ended: cint(40, 9), Pid: int(cint(60, 10)), Proposal: cstr(60), Answer: cstr(50, "**Fits**\nbecause", "# Conflicts #")})
	}
	return st
}

// mutate breaks a JSON text the ways a record from another version might be: a value of
// another type, a null, a key in another case, or a cut.
func mutate(b []byte) []byte {
	s := string(b)
	switch cr.IntN(6) {
	case 0:
		return []byte(strings.Replace(s, `"seen":`, `"seen":"x",`+`"z":`, 1))
	case 1:
		return []byte(strings.Replace(s, `"focus":`, `"FOCUS":`, 1))
	case 2:
		return []byte(strings.Replace(s, `"steps":[`, `"steps":[null,`, 1))
	case 3:
		return []byte(strings.Replace(s, `"followUps":[`, `"followUps":null,"x":[`, 1))
	case 4:
		if len(s) > 2 {
			return []byte(s[:cr.IntN(len(s))])
		}
	}
	return []byte(strings.Replace(s, `"lines":[`, `"lines":7,"q":[`, 1))
}

func cj(v any) string {
	b, err := json.Marshal(v)
	if err != nil {
		return "error: " + err.Error()
	}
	return string(b)
}

func errText(err error) string {
	if err == nil {
		return ""
	}
	return "error: " + err.Error()
}

func cmpAlive(pid int) bool { return pid%2 == 1 }

func modelOut(m Model, offline bool, slots []int, find, beyond string, recorded map[string]records.Note) []string {
	p := m.Parts(offline)
	var names []string
	for _, step := range m.Slots() {
		var row []string
		for _, s := range step {
			if s.PR == nil {
				row = append(row, s.Repo)
			} else {
				row = append(row, s.PR.Key())
			}
		}
		names = append(names, strings.Join(row, " "))
	}
	inHand := ""
	if n := m.InHand(); n != nil {
		inHand = n.Key()
	}
	var slotOut []string
	for _, n := range slots {
		s, ok := m.Slot(n)
		key := ""
		if s.PR != nil {
			key = s.PR.Key()
		}
		slotOut = append(slotOut, fmt.Sprint(ok, s.Repo, key))
	}
	f, ok := m.Find(find)
	others, missing := m.Beyond(beyond, func(url string) (records.Note, bool) { n, ok := recorded[url]; return n, ok })
	pr, ticket := m.Links()
	var keys []string
	for _, n := range m.PRs {
		keys = append(keys, n.Key())
	}
	return []string{cj(m.State), strings.Join(keys, ","), cj(p), cj(p.Options()), cj(p.ForWindow(pr, ticket)),
		strings.Join(names, " | "), inHand, strings.Join(slotOut, ";"), fmt.Sprint(ok, f.Key()), cj(others), cj(missing)}
}

type buildIn struct {
	Conv     records.Conversation    `json:"conv"`
	Offline  bool                    `json:"offline"`
	Slots    []int                   `json:"slots"`
	Find     string                  `json:"find"`
	Beyond   string                  `json:"beyond"`
	Recorded map[string]records.Note `json:"recorded"`
}

type usageIn struct {
	U    *Usage   `json:"u"`
	L    *Limits  `json:"l"`
	B    *Balance `json:"b"`
	Now  int64    `json:"now"`
	Ns   int64    `json:"ns"`
	Zone *int     `json:"zone"` // seconds east of UTC; nil for this PC's zone
}

func zoned(now, ns int64, zone *int) time.Time {
	t := time.Unix(now, ns)
	if zone != nil {
		return t.In(time.FixedZone("Z", *zone))
	}
	return t
}

type ciIn struct {
	L       *records.CILoad `json:"l"`
	Now     int64           `json:"now"`
	Ns      int64           `json:"ns"`
	Offline bool            `json:"offline"`
	Span    int64           `json:"span"`
}

type nextIn struct {
	Held    *Usage  `json:"held"`
	Reports []Usage `json:"reports"`
}

type stringsIn struct {
	A, B, C, D string
	N          int
	Env        []string
	Cents      float64
	Tokens     int
	Balance    Balance
	Answer     string
	Ticket     Ticket
	P4, R2, R4 string
}

type wpIn struct {
	Fn      string            `json:"fn"`
	Args    []string          `json:"args"`
	Flag    bool              `json:"flag"`
	Replies map[string]string `json:"replies"`
}

type storeOp struct {
	Op      string            `json:"op"`
	S       string            `json:"s"`
	T       string            `json:"t"`
	N       int64             `json:"n"`
	B       bool              `json:"b"`
	Fields  map[string]string `json:"fields"`
	Ticket  *Ticket           `json:"ticket"`
	Note    *records.Note     `json:"note"`
	Steps   [][]string        `json:"steps"`
	Usage   *Usage            `json:"usage"`
	Check   *Check            `json:"check"`
	Review  *Review           `json:"review"`
	Follow  *FollowUp         `json:"follow"`
	Read    *CardRead         `json:"read"`
	Lines   []string          `json:"lines"`
	Replies map[string]string `json:"replies"`
}

// fakeOpenProject answers from replies, by "METHOD path": a reply starting with ! is a
// failed call, with the rest its error. It writes and reads as the real call does, so only
// the network is left out; each call is kept as its method, path and body.
func fakeFrom(replies map[string]string, calls *[]string) func(method, path string, body, out any) error {
	return func(method, path string, body, out any) error {
		payload := ""
		if body != nil {
			var b strings.Builder
			if err := json.NewEncoder(&b).Encode(body); err != nil {
				return err
			}
			payload = b.String()
		}
		*calls = append(*calls, method+" "+path+" "+payload)
		reply, ok := replies[method+" "+path]
		if !ok {
			reply = "{}"
		}
		if strings.HasPrefix(reply, "!") {
			return errors.New(reply[1:])
		}
		if out == nil {
			return nil
		}
		return json.NewDecoder(strings.NewReader(reply)).Decode(out)
	}
}

var nowRE = regexp.MustCompile(`\b1[7-9][0-9]{8}\b`)

// clockHistory is a state as the comparison writes it: each history entry stamped from the
// clock (a second unNow writes as NOW) is put at one second, and the entries that are then
// the same are kept once, as Build keeps identical entries. Build keeps two identical
// entries written a second apart and only one written within a second, so without this a
// case that writes one twice (setPlan with the same steps) differs by whether a second
// turned between them, not by what the store did (SES-450).
func clockHistory(st State) State {
	seen := map[Entry]bool{}
	var history []Entry
	for _, e := range st.History {
		if e.At >= 1_700_000_000 && e.At <= 1_999_999_999 {
			e.At = 1_700_000_000
		}
		if !seen[e] {
			seen[e] = true
			history = append(history, e)
		}
	}
	st.History = history
	return st
}

// unNow puts NOW for the stamps the store's changes take from the clock.
func unNow(s string) string { return nowRE.ReplaceAllString(s, "NOW") }

func runStoreOps(t *testing.T, s Store, ops []storeOp, note func(records.Note)) []string {
	var out []string
	for _, op := range ops {
		var res string
		var err error
		switch op.Op {
		case "note":
			note(*op.Note)
		case "set":
			err = s.Set(op.Fields, op.Ticket)
		case "clear":
			err = s.Clear(op.S, op.T)
		case "cache":
			err = s.CacheTicket(*op.Ticket)
		case "startCard":
			var n int64
			n, err = s.StartCard()
			res = fmt.Sprint(n)
		case "finishCard":
			var failed error
			if op.S != "" {
				failed = errors.New(op.S)
			}
			err = s.FinishCard(op.N, *op.Read, failed)
		case "cardWorking":
			err = s.CardWorking()
		case "askLine":
			res, err = s.AskLine(int(op.N), op.B)
		case "cardSent":
			err = s.CardSent()
		case "startCheck":
			err = s.StartCheck(*op.Check)
		case "changeCheck":
			var found bool
			found, err = s.ChangeCheck(op.S, func(c *Check, m *Model) { c.Running, c.Answer = false, op.T; m.Closed = op.T })
			res = fmt.Sprint(found)
		case "startReview":
			err = s.StartReview(*op.Review)
		case "changeReview":
			var found bool
			found, err = s.ChangeReview(op.S, func(r *Review, m *Model) { r.Ended, r.Answer = op.N, op.T })
			res = fmt.Sprint(found)
		case "addFollowUp":
			err = s.AddFollowUp(*op.Follow)
		case "changeFollowUp":
			var found bool
			found, err = s.ChangeFollowUp(op.S, func(f *FollowUp, m *Model) { f.Spawned, f.Window = op.N, op.T })
			res = fmt.Sprint(found)
		case "setPlan":
			err = s.SetPlan(op.Steps)
		case "setUsage":
			err = s.SetUsage(*op.Usage)
		case "noteStatus":
			err = s.NoteStatus(*op.Ticket, op.B)
		case "clearClosed":
			err = s.ClearClosed()
		case "transcript":
			var calls []string
			old := openProject
			openProject = fakeFrom(op.Replies, &calls)
			file := filepath.Join(os.Getenv("CMP_DIR"), "t.jsonl")
			var b strings.Builder
			for _, l := range op.Lines {
				line, _ := json.Marshal(map[string]any{"type": "user", "message": map[string]any{"content": l}})
				b.Write(append(line, '\n'))
			}
			os.WriteFile(file, []byte(b.String()), 0600)
			var changed bool
			changed, err = s.NoteTranscript("", file)
			openProject = old
			res = fmt.Sprint(changed, strings.Join(calls, ";"))
		}
		m := s.Load()
		out = append(out, unNow(res+" | "+errText(err)+" | "+cj(clockHistory(m.State))+" | "+strings.Join(func() []string {
			var k []string
			for _, n := range m.PRs {
				k = append(k, n.Key())
			}
			return k
		}(), ",")))
	}
	return out
}

func storeOps() []storeOp {
	var ops []storeOp
	for range 4 + cr.IntN(14) {
		op := storeOp{Op: cpick("note", "set", "set", "clear", "cache", "startCard", "finishCard", "cardWorking", "askLine", "cardSent",
			"startCheck", "changeCheck", "startReview", "changeReview", "addFollowUp", "changeFollowUp", "setPlan", "setUsage",
			"noteStatus", "clearClosed", "transcript")}
		switch op.Op {
		case "note":
			n := cnote()
			n.Session = "cmp"
			op.Note = &n
		case "set":
			op.Fields = map[string]string{}
			for range cr.IntN(3) {
				op.Fields[cpick("person", "team", "ticket", "other")] = cstr(80, cmpIDs...)
			}
			if cmaybe(60) {
				t := cticket()
				op.Ticket = &t
			}
		case "clear":
			op.S, op.T = cpick("ticket", "pr"), cpick(append(cmpIDs, cmpURLs...)...)
		case "cache", "noteStatus":
			t := cticket()
			op.Ticket, op.B = &t, cmaybe(50)
		case "finishCard":
			op.N, op.S = cint(80, 4), cstr(20)
			op.Read = &CardRead{Lines: []string{cstr(90)}, Send: cstr(80, "Look at: {sentence}"), Dropped: int(cint(30, 3))}
			if cmaybe(30) {
				op.Read.Lines = nil
			}
		case "askLine":
			op.N, op.B = cint(90, 3)-1, cmaybe(70)
		case "startCheck":
			op.Check = &Check{ID: cpick("c1", "c2"), Kind: cpick("", ProblemCheck), Started: 5}
		case "changeCheck", "changeReview", "changeFollowUp":
			op.S, op.T, op.N = cpick("c1", "c2", "r1", "r2", "1", "AGT-1"), cstr(80), cint(80, 9)
		case "startReview":
			op.Review = &Review{ID: cpick("r1", "r2"), Started: 3, Ended: 7, Pid: int(cint(50, 9)), Proposal: cstr(90)}
		case "addFollowUp":
			op.Follow = &FollowUp{ID: cpick("1", "2"), Key: cstr(60, "AGT-1"), Title: cstr(80), Filed: cint(80, 9)}
		case "setPlan":
			for range cr.IntN(3) {
				op.Steps = append(op.Steps, []string{cpick("a", "b", "o/b", "strip")})
			}
		case "setUsage":
			op.Usage = cusage()
			if op.Usage == nil {
				op.Usage = &Usage{Observed: 3}
			}
		case "transcript":
			op.Lines = []string{"see https://openproject.home.romaine.life/wp/" + cpick(cmpIDs...) + " and https://openproject.home.romaine.life/work_packages/" + cpick("42", "2718")}
			op.Replies = map[string]string{"GET /work_packages/42": `{"id":42,"displayId":"TMUX-42","subject":"Told"}`, "GET /work_packages/2718": "!OpenProject: 503 Service Unavailable"}
		}
		ops = append(ops, op)
	}
	return ops
}

// Two identical entries from the clock a second apart are written as the one entry two
// written within a second are; an entry not from the clock is left as it is.
func TestClockHistory(t *testing.T) {
	st := State{History: []Entry{{At: 1_780_000_001, Text: "Plan: a"}, {At: 1_780_000_000, Text: "Plan: a"}, {At: 2, Text: "Follow-up"}, {At: 3, Text: "Follow-up"}}}
	got := cj(clockHistory(st).History)
	want := `[{"at":1700000000,"text":"Plan: a"},{"at":2,"text":"Follow-up"},{"at":3,"text":"Follow-up"}]`
	if got != want {
		t.Fatalf("got %s, want %s", got, want)
	}
}

func TestCompare(t *testing.T) {
	dir := os.Getenv("CMP_DIR")
	if dir == "" {
		t.Skip("CMP_DIR not set")
	}
	t.Setenv("STRIP_TICKETS", "")
	t.Setenv(SessionProjectEnv, "")
	defer func(old func(int) bool) { Alive = old }(Alive)
	Alive = cmpAlive
	var cases []cmpCase
	add := func(op string, in any, out ...string) {
		b, err := json.Marshal(in)
		if err != nil {
			t.Fatal(err)
		}
		cases = append(cases, cmpCase{op, b, out})
	}

	for range 3000 {
		st := cstate()
		raw, _ := json.Marshal(st)
		if cmaybe(15) {
			raw = mutate(raw)
		}
		in := buildIn{Conv: records.Conversation{Version: cint(50, 9), PRs: cnotes(5), History: cnotes(4)}, Offline: cmaybe(50),
			Slots: []int{-1, 0, 1, 2, 3, 5}, Find: cpick(cmpURLs...), Beyond: cpick(cmpURLs...), Recorded: map[string]records.Note{}}
		if cmaybe(90) {
			in.Conv.State = raw
		}
		for range cr.IntN(4) {
			n := cnote()
			in.Recorded[n.URL] = n
		}
		m := Build(in.Conv)
		add("build", in, modelOut(m, in.Offline, in.Slots, in.Find, in.Beyond, in.Recorded)...)
	}

	zones := []int{0, -8 * 3600, 5*3600 + 1800, 14 * 3600}
	for range 2000 {
		now := 1_790_000_000 + cr.Int64N(30_000_000)
		in := usageIn{U: cusage(), Now: now, Ns: cr.Int64N(1e9)}
		if cmaybe(70) {
			z := cpick(zones...)
			in.Zone = &z
		}
		if cmaybe(70) {
			in.L = &Limits{}
			win := func() *Window {
				if !cmaybe(75) {
					return nil
				}
				w := &Window{Utilization: cpick(0, 12, 79.4, 79.5, 80, 84.6, 99.99, 100, 150, -3, 0.5)}
				if cmaybe(90) {
					w.ResetsAt = time.Unix(now+cr.Int64N(10*86400)-86400, cr.Int64N(1e9)).UTC()
					if cmaybe(30) {
						w.ResetsAt = time.Unix(now+cpick[int64](3600, 7200, 86400, 86399, 86401, 0, -1), 0).In(time.FixedZone("", cpick(0, 3600, -7*3600)))
					}
				}
				return w
			}
			in.L.FiveHour, in.L.SevenDay = win(), win()
		}
		if cmaybe(60) {
			in.B = &Balance{Cents: cpick[int64](0, 950, 4321, -5, 123456, 999, 1000, -9223372036854775808), Currency: cpick("", "USD", "usd", "uſd", "EUR", "eur", "ß"),
				AutoReload: cmaybe(30), Observed: cint(80, 9), SignedOut: cmaybe(15)}
		}
		now2 := zoned(in.Now, in.Ns, in.Zone)
		due := ""
		if in.L != nil {
			due = fmt.Sprint(in.L.Due(now2))
		}
		add("usage", in, UsageLine(in.U, in.L, in.B, now2), due, UsageTip(in.U, in.L, now2), BalanceTip(in.B))
	}

	limitTexts := []string{
		`{"five_hour":null,"seven_day":{"utilization":100,"resets_at":"2026-11-18T15:59:59.741871+00:00","limit_dollars":null}}`,
		`{"five_hour":{"utilization":"x","resets_at":"2026-11-18T15:59:59Z"}}`,
		`{"Five_Hour":{"Utilization":5,"RESETS_AT":"2026-11-18T15:59:59-08:00"}}`,
		`{"five_hour":{"utilization":5,"resets_at":"2026-13-18T15:59:59Z"}}`,
		`{"five_hour":{"utilization":5,"resets_at":123}}`,
		`{"five_hour":{"utilization":5,"resets_at":null}}`,
		`{"five_hour":{"utilization":"x"},"seven_day":{"resets_at":"bad"}}`,
		`{"seven_day":{"resets_at":"2026-11-18 15:59:59Z"}}`,
		`{"seven_day":{"resets_at":"2026-11-18T15:59:59.1234567890Z"}}`,
		`{"seven_day":{"resets_at":["x"]}}`,
		`{"five_hour":[]}`,
		`[]`, `null`, `{`, ``, `{"seven_day":{"resets_at":"2026-11-18T15:59:59Z","resets_at":"x"}}`,
	}
	for _, text := range limitTexts {
		l, err := ParseLimits([]byte(text))
		out := cj(l)
		if err != nil {
			out = errText(err)
		}
		add("limits", text, out)
	}

	for _, text := range []string{
		`{"contextTokens":5,"contextWindow":1000,"costUSD":0.5,"observedAt":"2026-11-18T15:59:59.741871-08:00","rateLimits":{"seven_day":null}}`,
		`{"contextTokens":5,"observedAt":"2026-13-18T15:59:59Z"}`,
		`{"contextTokens":"x","observedAt":"bad"}`,
		`{"observedAt":123}`, `{"observedAt":null,"apiKey":true}`, `{"ObservedAt":"2026-11-18T15:59:59Z","account":{"email":"a"}}`,
		`{"message":{"usd":1,"calls":"x"},"observedAt":"2026-11-18T15:59:59Z"}`, `{}`, `[]`,
	} {
		var r Report
		err := json.Unmarshal([]byte(text), &r)
		out := cj(r)
		if err != nil {
			out = errText(err)
		}
		add("report", text, out, fmt.Sprint(r.HasLimits()))
	}

	for range 1500 {
		now := 100000 + cr.Int64N(10000)
		in := ciIn{Now: now, Ns: cr.Int64N(1e9), Offline: cmaybe(30), Span: cr.Int64N(400*60*1e9) - 60*1e9}
		if cmaybe(90) {
			l := &records.CILoad{Observed: cpick(now, now-720, 0, now-3*3600), Failed: cpick[int64](0, 0, now, now-30)}
			for range cr.IntN(8) {
				l.Jobs = append(l.Jobs, records.CIJob{ID: cr.Int64N(9), Status: cpick("running", "waiting", "waiting", "queued", "blocked"),
					RunsOn: cpick([]string{"windows-latest"}, []string{"ubuntu-latest"}, []string{"linux", "nas"}, nil, []string{"gpu"}, []string{"Windows"}),
					Seen:   cpick(0, now-60, now-600, now-601, now-25*60, now-95*60, now+5)})
			}
			for range cr.IntN(4) {
				l.Queue = append(l.Queue, records.QueuedPR{Repo: "o/a", Number: cr.IntN(9)})
			}
			in.L = l
		}
		now2 := time.Unix(in.Now, in.Ns)
		var groups []string
		if in.L != nil {
			for _, g := range Groups(*in.L) {
				var ids []string
				for _, j := range g.Jobs {
					ids = append(ids, fmt.Sprint(j.ID, j.Status))
				}
				groups = append(groups, fmt.Sprintf("%s:%d:%d:%s", g.Platform, g.Running, g.Waiting, strings.Join(ids, ",")))
			}
		}
		add("ci", in, CILine(in.L, now2, in.Offline), strings.Join(groups, " "), Span(time.Duration(in.Span)), CITip(in.L, now2, in.Offline))
	}

	for range 500 {
		in := nextIn{Held: cusage()}
		for range 1 + cr.IntN(5) {
			u := cusage()
			if u == nil {
				u = &Usage{Observed: cint(80, 10), CostUSD: 0.1}
			}
			in.Reports = append(in.Reports, *u)
		}
		var out []string
		held := in.Held
		for _, r := range in.Reports {
			held = held.next(r)
			out = append(out, cj(held), strconv.FormatFloat(held.TotalUSD(), 'f', -1, 64))
		}
		add("next", in, out...)
	}

	for range 1500 {
		in := stringsIn{A: codd() + cpick("", "## For the agent\n", "  ## FOR the AGENT \nx") + codd(), B: codd(), C: codd(), D: codd(),
			N: cr.IntN(14) - 2, Cents: cpick(0, 0.0004, 0.001, 0.00099, 0.062, 0.0999, 0.1, 0.25, 0.995, 1, 1.5, -0.001, 0.105),
			Tokens:  int(cpick[int64](0, 950, 999, 1000, 1499, 1500, 104935, 999_499, 999_500, 1_000_000, 1_049_999, 1_050_000, 1_500_000, -5, 123_456_789)),
			Balance: Balance{Cents: cr.Int64N(400000) - 200000, Currency: cpick("", "USD", "usd", "uſd", "EUR", "eur", "ß", "ﬀ")}}
		for range cr.IntN(5) {
			in.Env = append(in.Env, cpick("PATH=x", "TMUX=1", "tmux_pane=2", "Claude_PID=3", "CLAUDE_CODE_MESSAGING_X=4", "ſ=5", "TMUX", "=C:=C:\\", "claude_code_session_id=6", "codex_thread_ID=7"))
		}
		in.Answer = cpick(`["`+in.B+`"]`, `I found nothing`, "```json\n[\""+in.C+"\", \"\"]\n```", `[1, 2]`, `["x"`, `] [`, `[]`)
		in.Ticket = Ticket{ID: in.B, Key: cpick("", in.C), URL: cpick("", in.D)}
		in.P4, in.R2, in.R4 = cpick("", in.C), cpick("", in.B), cpick("", in.D)
		lines, dropped, perr := pickedLines(in.Answer, in.B+" "+in.C)
		add("strings", in, TicketName(in.Ticket), TicketURL(in.Ticket), ForAgent(in.A), Review{Answer: in.A}.Verdict(),
			CheckPrompt(in.A, in.B, in.C, in.D), ProblemPrompt(in.B, in.A, in.D, in.P4), ReviewPrompt(in.A, in.R2, in.C, in.R4),
			CardKey(in.N), cj(lines), fmt.Sprint(dropped), errText(perr), cj(haikuChildEnv(in.Env)),
			cents(in.Cents), compactTokens(in.Tokens), in.Balance.Amount(), BalanceLine(&in.Balance), fmt.Sprint(strings.EqualFold(in.B, in.C)),
			cj(ParsePlanOut([]string{in.B, in.C})), fmt.Sprint(ParseSlotRangeOut(in.B)), fmt.Sprint(ParseFollowUpRangeOut(in.C)), clean(in.A), escaped(in.A))
	}
	for _, s := range []string{"slot0", "slot12", "slot-1", "slot01", "slot+1", "slot 1", "slot1x", "slot9223372036854775807", "slot9223372036854775808",
		"followup0", "followup3", "followup-0", "followup", "slot", "pr", "slot_1", "slot1_0"} {
		add("ranges", s, fmt.Sprint(ParseSlotRangeOut(s)), fmt.Sprint(ParseFollowUpRangeOut(s)))
	}
	for _, plan := range [][]string{{"agent-tools", "at-tmux+romaine-life/shell-config-profile-home", "at-tmux"}, {""}, {"a+"}, {"a b"}, {"#1"}, {"a/b/c"}, {"a.b_c-d/e"}, {"é"}, {}, {"+"}} {
		steps, err := ParsePlan(plan)
		text := ""
		if err == nil && len(steps) > 0 {
			text = PlanText(steps)
		}
		add("plan", plan, cj(steps), errText(err), text)
	}

	for range 1500 {
		n := cnote()
		g, c := Mark(n)
		add("note", n, g, c, DeliveryLabel(n), StateIcon(n.State), StateNamed(n.State), StateColour(n.State), PRName(n))
	}

	for range 400 {
		r := FollowUpRequest{Title: cstr(80, "t", strings.Repeat("é", 121), "a\nb"), Description: cstr(80, "d", strings.Repeat("x", 1001)),
			Brief: cstr(80, "b", strings.Repeat("ß", 501)), Name: cstr(80, "strip-misses-a-thing", "Not A Name", "a--b", "-a", "a-", strings.Repeat("a", 26), "ok1-2"),
			Repo: cstr(30, "o/r", "a/b/c", "bad repo")}
		add("followup", r, errText(r.Check()))
	}

	for range 600 {
		st := cstate()
		raw, _ := json.Marshal(st)
		if cmaybe(20) {
			raw = mutate(raw)
		}
		if cmaybe(5) {
			raw = nil
		}
		key := cpick("AGT-1", "ATC-162", "", "X")
		closed := cmaybe(50)
		next, changed := HearClosed(raw, key, closed)
		add("hearClosed", map[string]any{"state": string(raw), "key": key, "closed": closed}, string(next), fmt.Sprint(changed))
	}

	add("legend", nil, cj(Legend()))

	for _, body := range []string{
		`{"_type":"Error","message":"Multiple.","_embedded":{"errors":[{"message":"A."},{"message":""},{"message":"B."}]}}`,
		`{"message":"Subject can't be blank."}`, `<html>bad gateway</html>`, `{"message":""}`, `{"message":5}`, `{"message":"x"} junk`,
		`{"message":"x","_embedded":{"errors":[{"message":""}]}}`, ``, `{"message":"x","_embedded":{"errors":"no"}}`,
	} {
		res := &http.Response{Status: "422 Unprocessable Entity", StatusCode: 422, Body: noClose{strings.NewReader(body)}}
		add("refusal", body, refusal(res).Error())
	}

	norepo := filepath.Join(dir, "norepo")
	os.MkdirAll(norepo, 0700)
	old := openProject
	for range 1200 {
		in := wpScenario(norepo)
		var calls []string
		openProject = fakeFrom(in.Replies, &calls)
		res := runWP(in)
		add("wp", in, unNow(res), strings.Join(calls, "\n"))
	}
	openProject = old

	for range 300 {
		in := struct {
			Ops []storeOp `json:"ops"`
		}{storeOps()}
		store, err := stripstore.Open(filepath.Join(t.TempDir(), "state.db"))
		if err != nil {
			t.Fatal(err)
		}
		records.UseLocal(stripstore.NewServer(store))
		out := runStoreOps(t, Store{Home: dir, Session: "cmp", Agent: "claude"}, in.Ops, func(n records.Note) { store.Note(n) })
		records.UseLocal(nil)
		store.Close()
		add("store", in, out...)
	}

	f, err := os.Create(filepath.Join(dir, "cases.jsonl"))
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	counts := map[string]int{}
	for _, c := range cases {
		b, _ := json.Marshal(c)
		f.Write(append(b, '\n'))
		counts[c.Op]++
	}
	var ops []string
	for op, n := range counts {
		ops = append(ops, fmt.Sprintf("%s %d", op, n))
	}
	sort.Strings(ops)
	t.Logf("%d cases: %s", len(cases), strings.Join(ops, ", "))
}

type noClose struct{ *strings.Reader }

func (noClose) Close() error { return nil }

// Small wrappers the comparison writes answers through.
func haikuChildEnv(env []string) []string { return haiku.ChildEnv(env) }
func ParsePlanOut(args []string) [][]string {
	steps, _ := ParsePlan(args)
	return steps
}
func ParseSlotRangeOut(s string) string     { n, ok := ParseSlotRange(s); return fmt.Sprint(n, ok) }
func ParseFollowUpRangeOut(s string) string { n, ok := ParseFollowUpRange(s); return fmt.Sprint(n, ok) }

func wpReply(kind string) string {
	wp := map[string]any{"id": cpick(501, 9, 0), "displayId": cstr(85, "AGT-9", "AGT-13"), "subject": cstr(85, "Strip misses a thing"),
		"lockVersion": cpick[any](4, 0, "x"), "description": map[string]any{"raw": cstr(70, " The record. ")},
		"customField9": cpick[any](map[string]any{"raw": " The brief. "}, nil, "x"),
		"_links": map[string]any{"status": map[string]any{"title": cstr(80, "New", "Closed")}, "project": map[string]any{"title": cstr(70, "agent-tools")},
			"type": map[string]any{"title": "Task"}, "assignee": map[string]any{"href": nil, "title": cstr(30, "Nelson")},
			"schema": map[string]any{"href": cpick("/api/v3/work_packages/schemas/7-1", "")}},
		"_embedded": map[string]any{"status": map[string]any{"isClosed": cmaybe(50), "name": cstr(70, "Closed", "New")}}}
	switch kind {
	case "projects":
		return cpick(`{"_embedded":{"elements":[
			{"id":3,"identifier":"SES","name":"Sessions","_links":{"parent":{"title":null}}},
			{"id":7,"identifier":"AGT","name":"agent-tools","_links":{"parent":{"href":null,"title":null}}},
			{"id":8,"identifier":"AGT2","name":"Agent-Tools","_links":{"parent":{"href":"/api/v3/projects/1","title":"EA"}}},
			{"id":9,"identifier":"ANS","name":"ansible","_links":{"parent":{"href":"/api/v3/projects/1","title":"EA"}}},
			{"id":10,"identifier":"KEL","name":"Kelvin","_links":{}},
			{"id":20,"identifier":"JOURNALS","name":"Journals","_links":{"parent":{"href":null}}},
			{"id":21,"identifier":"JPP","name":"Pocket","_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}]}}`, `{"_embedded":{"elements":[]}}`, `{"_embedded":{"elements":"x"}}`, `!down`)
	case "statuses":
		return cpick(`{"_embedded":{"elements":[{"name":"New","_links":{"self":{"href":"/api/v3/statuses/1"}}},{"name":"Closed","_links":{"self":{"href":"/api/v3/statuses/12"}}},{"name":"Rejected","_links":{"self":{"href":"/api/v3/statuses/14"}}}]}}`, `{}`, `!down`)
	case "schema":
		return cpick(`{"subject":{"name":"Subject"},"customField3":{"name":"Other"},"customField9":{"name":"Brief"}}`, `{"customField9":{"name":5}}`, `{}`, `null`, `!gone`)
	case "relations":
		return cpick(`{"_embedded":{"elements":[
			{"id":7,"type":"blocks","reverseType":"blocked_by","_links":{"from":{"href":"/api/v3/work_packages/501","title":"Self"},"to":{"href":"/api/v3/work_packages/600","title":"Release"}}},
			{"id":8,"type":"follows","reverseType":"precedes","_links":{"from":{"href":"/api/v3/work_packages/700","title":"Follow-up"},"to":{"href":"/api/v3/work_packages/501","title":"Self"}}}]}}`, `{}`, `{"_embedded":{"elements":[{"id":"x"}]}}`)
	case "activities":
		return cpick(`{"_embedded":{"elements":[
			{"comment":{"raw":""},"createdAt":"2026-11-12T09:00:00Z","_links":{"user":{"href":"/api/v3/users/40"}}},
			{"id":3,"comment":{"raw":" First. "},"createdAt":"2026-11-12T09:01:00Z","_links":{"user":{"href":"/api/v3/users/40"}}},
			{"id":4,"comment":{"raw":"Second."},"createdAt":"2026-07-04T23:59:30-07:00","_links":{"user":{"href":"/api/v3/users/41"}}},
			{"id":5,"comment":{"raw":"Third."},"createdAt":"2026-03-08T10:30:00.5Z","_links":{"user":{"href":""}}}]}}`, `{"_embedded":{"elements":[]}}`, `!no history`,
			`{"_embedded":{"elements":[{"id":6,"comment":{"raw":"Bad stamp."},"createdAt":"2026-03-08 10:30","_links":{"user":{"href":"/api/v3/users/40"}}}]}}`)
	case "types":
		return cpick(`{"_embedded":{"elements":[{"name":"Task","_links":{"self":{"href":"/api/v3/types/1"}}},{"name":"Bug","_links":{"self":{"href":"/api/v3/types/7"}}}]}}`, `{}`)
	case "user":
		return cpick(`{"name":"Machine nelsonpc"}`, `{"name":""}`, `!nope`)
	}
	return cj(wp)
}

func wpScenario(norepo string) wpIn {
	id := cpick("AGT-9", "SES-5", "agt 9", "501", "AGT-12345678")
	in := wpIn{Fn: cpick("show", "set", "status", "comment", "create", "relate", "unrelate", "find", "list", "createProject", "setProject", "showProject", "openWork", "rename", "edit",
		"readFollowUp", "dropFollowUp", "fileFollowUp", "session", "readTicket"), Flag: cmaybe(50), Replies: map[string]string{}}
	in.Args = []string{id, cpick("AGT-58", "SES-120", "x"), cstr(80, "closed", "New", "Done", " rejected "), cstr(80, "agent-tools", "AGT", "Kelvin", "nowhere", "agt", "JPP", "journals"),
		cstr(80, " Tools ", "two\nlines", "Agent-Tools"), cstr(60, "relates", "precedes", "blocks"), norepo}
	for _, p := range []string{"/work_packages/" + id, "/work_packages/AGT-58", "/work_packages/SES-120", "/work_packages/x", "/work_packages/600", "/work_packages/700"} {
		in.Replies["GET "+p] = wpReply("wp")
	}
	in.Replies["PATCH /work_packages/"+id] = wpReply("wp")
	in.Replies["GET /projects?pageSize=1000"] = wpReply("projects")
	in.Replies["GET /statuses"] = wpReply("statuses")
	in.Replies["GET /work_packages/schemas/7-1"] = wpReply("schema")
	for _, n := range []string{"501", "9", "0"} {
		in.Replies["GET /work_packages/"+n+"/relations"] = wpReply("relations")
	}
	in.Replies["GET /work_packages/"+id+"/activities"] = wpReply("activities")
	in.Replies["GET /users/40"] = wpReply("user")
	in.Replies["GET /users/41"] = wpReply("user")
	in.Replies["GET /projects/7/types"] = wpReply("types")
	in.Replies["POST /projects/7/work_packages"] = wpReply("wp")
	in.Replies["POST /projects/3/work_packages"] = wpReply("wp")
	in.Replies["POST /projects"] = cpick(`{"id":77,"identifier":"NB","name":"nas-backup"}`, `!refused`)
	in.Replies["POST /projects/77/work_packages"] = wpReply("wp")
	in.Replies["POST /projects/21/work_packages"] = wpReply("wp")
	for _, n := range []string{"3", "7", "8", "9", "10", "20", "21"} {
		in.Replies["PATCH /projects/"+n] = cpick(`{"identifier":"JPP","name":"Pocket"}`, `{}`, `!refused`)
		in.Replies["GET /projects/"+n] = cpick(`{"identifier":"JPP","name":"Pocket","description":{"format":"markdown","raw":"# Pocket\n\nWhat I carry.","html":"<h1>Pocket</h1>"},"_links":{"parent":{"href":"/api/v3/projects/20","title":"Journals"}}}`, `{"identifier":"AGT","name":"agent-tools","description":null,"_links":{"parent":{"href":null}}}`, `{"description":{"raw":5}}`, `!gone`)
	}
	in.Replies["GET "+openWorkPath(1)] = cpick(`{"total":3,"_embedded":{"elements":[
		{"displayId":"AGT-9","subject":"Strip misses a thing","_links":{"status":{"title":"In progress"},"project":{"href":"/api/v3/projects/7"}}},
		{"displayId":"JPP-2","subject":"Tuesday","_links":{"status":{"title":"New"},"project":{"href":"/api/v3/projects/21"}}},
		{"displayId":"X-1","subject":"","_links":{"project":{}}}]}}`, `{"_embedded":{"elements":[]}}`, `{"total":"x"}`, `{"_embedded":{"elements":[{"subject":5}]}}`, `!down`)
	in.Replies["GET /work_packages/schemas/77-1"] = wpReply("schema")
	in.Replies["GET /work_packages/schemas/3-1"] = wpReply("schema")
	if cmaybe(20) {
		in.Replies["POST /work_packages/"+id+"/relations"] = "!refused"
	}
	return in
}

func runWP(in wpIn) string {
	a := in.Args
	switch in.Fn {
	case "show":
		v, err := ShowWorkPackage(a[0], in.Flag)
		return orErr(v.String(), err)
	case "set":
		t, closed, err := SetWorkPackage(a[0], WorkPackageChange{Subject: a[4], Status: a[2], Project: a[3], Description: cpickFixed(in.Flag, " d ", ""), Brief: cpickFixed(in.Flag, "", " b ")})
		return orErr(cj(t)+fmt.Sprint(closed), err)
	case "status":
		t, closed, err := WorkPackageStatus(a[0])
		return orErr(cj(t)+fmt.Sprint(closed), err)
	case "comment":
		return errText(CommentWorkPackage(a[0], a[4]))
	case "create":
		t, err := CreateWorkPackage(NewWorkPackage{Project: a[3], Subject: a[4], Description: a[2], Type: cpickFixed(in.Flag, "", "bug")})
		return orErr(cj(t), err)
	case "relate":
		already, err := RelateWorkPackages(a[0], a[1], a[5])
		return orErr(fmt.Sprint(already), err)
	case "unrelate":
		kind, err := UnrelateWorkPackages(a[0], a[1])
		return orErr(kind, err)
	case "find":
		found, err := FindWorkPackages(Search{Project: a[3], Status: a[2], Text: a[4], Open: in.Flag})
		return orErr(cj(found), err)
	case "list":
		all, err := ListProjects()
		return orErr(cj(all), err)
	case "createProject":
		p, err := CreateProjectFrom(NewProject{Name: a[4], Identifier: a[5], Description: a[2], Parent: cpickFixed(in.Flag, a[3], "")})
		return orErr(cj(p), err)
	case "setProject":
		p, err := SetProject(a[3], ProjectChange{Parent: cpickFixed(in.Flag, a[4], ""), Description: a[2], TopLevel: a[5] == "blocks"})
		return orErr(cj(p), err)
	case "openWork":
		all, err := OpenWork()
		return orErr(cj(all), err)
	case "showProject":
		p, err := ShowProject(a[3])
		return orErr(cj(p), err)
	case "rename":
		p, err := RenameProject(a[3], a[4])
		return orErr(cj(p), err)
	case "edit":
		return errText(EditComment(len(a[2])-1, a[4]))
	case "readFollowUp":
		r, err := ReadFollowUp(a[0])
		return orErr(cj(r), err)
	case "dropFollowUp":
		return errText(DropFollowUp(a[0]))
	case "fileFollowUp":
		f, err := FileFollowUp(FollowUpRequest{Title: a[4], Description: "d", Brief: " b ", Name: "a-b", Repo: cpickFixed(in.Flag, "", "agent-tools"), Dir: a[6]}, cpickFixed(in.Flag, a[0], ""))
		return cj(f) + errText(err)
	case "session":
		if in.Flag {
			os.Setenv(SessionProjectEnv, a[3])
			defer os.Unsetenv(SessionProjectEnv)
		}
		t, project, err := OpenSessionTicket("s1", a[6], a[4]+"\n"+a[2])
		return orErr(cj(t)+project, err)
	case "readTicket":
		t, err := ReadTicket("", a[0])
		return orErr(cj(t), err)
	}
	return ""
}

func orErr(v string, err error) string {
	if err != nil {
		return errText(err)
	}
	return v
}

func cpickFixed(flag bool, a, b string) string {
	if flag {
		return a
	}
	return b
}

// storeCases are the store cases of $CMP_DIR/cases.jsonl, by their line.
func storeCases(t *testing.T) (lines []int, ops [][]storeOp) {
	data, err := os.ReadFile(filepath.Join(os.Getenv("CMP_DIR"), "cases.jsonl"))
	if err != nil {
		t.Fatal(err)
	}
	for i, line := range strings.Split(strings.TrimSpace(string(data)), "\n") {
		var c cmpCase
		json.Unmarshal([]byte(line), &c)
		if c.Op != "store" {
			continue
		}
		var in struct {
			Ops []storeOp `json:"ops"`
		}
		json.Unmarshal(c.In, &in)
		lines, ops = append(lines, i), append(ops, in.Ops)
	}
	return lines, ops
}

// TestCompareServe serves a scratch store for each store case on strip-owner's socket, each
// under its own state folder $CMP_SERVE/<line> (relative to $CMP_DIR, short enough for a Unix
// socket's path), until the file stop appears in $CMP_SERVE; the Rust client runs the cases
// against them.
func TestCompareServe(t *testing.T) {
	state := os.Getenv("CMP_SERVE")
	if state == "" {
		t.Skip("CMP_SERVE not set")
	}
	cmpSocketEnv(t)
	lines, _ := storeCases(t)
	for _, line := range lines {
		dir := filepath.Join(state, fmt.Sprint(line))
		os.MkdirAll(filepath.Join(dir, "strip-owner"), 0700)
		t.Setenv("XDG_STATE_HOME", dir)
		store, err := stripstore.Open(filepath.Join(dir, "state.db"))
		if err != nil {
			t.Fatal(err)
		}
		defer store.Close()
		l, err := stripstore.Listen()
		if err != nil {
			t.Fatal(err)
		}
		defer l.Close()
		go stripstore.NewServer(store).Serve(l)
	}
	os.WriteFile(filepath.Join(state, "ready"), nil, 0600)
	for deadline := time.Now().Add(15 * time.Minute); time.Now().Before(deadline); time.Sleep(100 * time.Millisecond) {
		if _, err := os.Stat(filepath.Join(state, "stop")); err == nil {
			return
		}
	}
}

// TestCompareClient runs the store cases of $CMP_DIR/cases.jsonl over strip-owner's socket,
// to a Rust server serving each under $CMP_CLIENT/<line>, writing each case's answers to
// client-go.jsonl.
func TestCompareClient(t *testing.T) {
	state := os.Getenv("CMP_CLIENT")
	if state == "" {
		t.Skip("CMP_CLIENT not set")
	}
	cmpSocketEnv(t)
	for deadline := time.Now().Add(2 * time.Minute); ; time.Sleep(100 * time.Millisecond) {
		if _, err := os.Stat(filepath.Join(state, "ready")); err == nil {
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("no server under %s", state)
		}
	}
	lines, ops := storeCases(t)
	out, err := os.Create("client-go.jsonl")
	if err != nil {
		t.Fatal(err)
	}
	defer out.Close()
	for i, line := range lines {
		t.Setenv("XDG_STATE_HOME", filepath.Join(state, fmt.Sprint(line)))
		got := runStoreOps(t, Store{Home: ".", Session: "cmp", Agent: "claude"}, ops[i], func(n records.Note) {
			var saved bool
			if err := records.Call("note", n, &saved); err != nil {
				t.Fatal(err)
			}
		})
		b, _ := json.Marshal(map[string]any{"line": line, "out": got})
		out.Write(append(b, '\n'))
	}
	t.Logf("%d store cases over the socket", len(lines))
}

// cmpSocketEnv works in $CMP_DIR, where the state folders' paths are short, and leaves the
// client no strip-owner to start: no at-update records and an empty PATH, so a missing
// server fails the call instead of starting one.
func cmpSocketEnv(t *testing.T) {
	t.Chdir(os.Getenv("CMP_DIR"))
	t.Setenv("LOCALAPPDATA", "no-apps")
	t.Setenv("PATH", "")
	t.Setenv("STRIP_TICKETS", "")
	defer func(old func(int) bool) { Alive = old }(Alive)
	Alive = cmpAlive
}
