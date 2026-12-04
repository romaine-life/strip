package strip

import (
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/romaine-life/logline"
)

// What another program said, which the person at the screen never reads: an error chain,
// an address, an ID meant for a program.
const passedThrough = `Get "https://openproject.home.romaine.life/api/v3/work_packages/AGT-12": dial tcp 10.0.0.5:443: connectex: bg_oUSwlTHg_8xnEpqE exit status 1`

// leaked finds any piece of passedThrough in text the person reads.
var leaked = regexp.MustCompile(`dial tcp|10\.0\.0\.5|connectex|bg_[A-Za-z0-9_]+|exit status|https?://|api/v3`)

func logTo(t *testing.T) string {
	path := filepath.Join(t.TempDir(), "strip.log")
	oldLog, oldApp := Log, logApp
	t.Setenv("STRIP_TEST_LOG", path)
	LogAs("tmux-strip", "STRIP_TEST_LOG")
	t.Cleanup(func() { Log, logApp = oldLog, oldApp })
	return path
}

// A failure is said in the strip's words: what was being done, the cause when the strip
// knows it, else where the detail is; the error itself goes only to the log.
func TestFailedSaysItInItsOwnWords(t *testing.T) {
	path := logTo(t)
	raw := errors.New(passedThrough)
	cases := []struct {
		err  error
		want string
	}{
		{raw, "Couldn't read the work package; what went wrong is in tmux-strip's log."},
		{Troubled("OpenProject didn't answer", raw), "Couldn't read the work package: OpenProject didn't answer."},
		// The deepest cause is the one said.
		{fmt.Errorf("reading it: %w", Troubled("the panel couldn't be shown", Troubled("OpenProject didn't answer", raw))), "Couldn't read the work package: OpenProject didn't answer."},
		{&net.OpError{Op: "dial", Net: "unix", Err: raw}, "Couldn't read the work package: strip-owner didn't answer."},
		{Troubled("OpenProject turned it down: Subject can't be blank.", raw), "Couldn't read the work package: OpenProject turned it down: Subject can't be blank."},
	}
	for _, c := range cases {
		got := Failed("read the work package", c.err)
		if got != c.want {
			t.Errorf("%q, want %q", got, c.want)
		}
		if leaked.MatchString(got) {
			t.Errorf("%q passes another program's words through", got)
		}
	}
	data, _ := os.ReadFile(path)
	if !strings.Contains(string(data), "connectex") {
		t.Fatalf("the error's detail isn't in the log: %q", data)
	}
	if _, err := logline.Parse(strings.SplitN(string(data), "\n", 2)[0]); err != nil {
		t.Fatalf("not a standard log line: %v", err)
	}
}

// A Trouble's Error is the error it carries, so a program or agent reading it sees what it
// did before.
func TestTroubleKeepsTheError(t *testing.T) {
	raw := errors.New(passedThrough)
	if got := Troubled("OpenProject didn't answer", raw).Error(); got != passedThrough {
		t.Fatalf("%q", got)
	}
	if !errors.Is(Troubled("x", raw), raw) {
		t.Fatal("the error isn't unwrapped")
	}
	if Troubled("x", nil) != nil {
		t.Fatal("nil isn't kept")
	}
}

// OpenProject's refusals are said by what they mean; only a change turned down for what it
// held keeps OpenProject's reasons, which are written for a person.
func TestRefusalSaid(t *testing.T) {
	for _, c := range []struct {
		code int
		body string
		want string
	}{
		{404, `{"message":"The requested resource could not be found."}`, "OpenProject doesn't have it"},
		{401, ``, "OpenProject didn't accept this PC's sign-in"},
		{422, `{"message":"Multiple field constraints have been violated.","_embedded":{"errors":[{"message":"Subject can't be blank."}]}}`, "OpenProject turned it down: Subject can't be blank."},
		{502, `<html>Bad Gateway</html>`, "OpenProject had a fault of its own"},
	} {
		res := &http.Response{StatusCode: c.code, Status: fmt.Sprintf("%d %s", c.code, http.StatusText(c.code)), Body: io.NopCloser(strings.NewReader(c.body))}
		if got := refusal(res).said(); got != c.want {
			t.Errorf("%d: %q, want %q", c.code, got, c.want)
		}
	}
}

// An ID that isn't one is said as the person gave it, its error kept for programs.
func TestNotAnIDSaid(t *testing.T) {
	_, err := ReadTicket("", "not-an-id")
	if got := Reason(err); got != `"not-an-id" isn't a work package's ID, which is like AGT-12` {
		t.Fatalf("%q", got)
	}
	if err.Error() != `invalid work package id "not-an-id"` {
		t.Fatalf("%q", err)
	}
}
