package strip

// What the person at the screen reads when something fails (STR-5, ATC-299). The house's
// rule for a home app's error message: say what went wrong in the words of what he was
// doing, and what to do next; never another program's output, an error chain, or an
// identifier meant for a program. So an error never reaches him in its own words. Failed
// words it from what was being done and, when the cause is known, the strip's own sentence
// for it (a Trouble's Say); the error itself, with its detail, goes to Log.

import (
	"errors"
	"io"
	"net"
	"strings"

	"github.com/romaine-life/logline"
)

// Log is where the detail of a failure the person was told of goes. A tool points it at its
// own log with LogAs; until then it goes nowhere.
var Log = logline.New(io.Discard)

// logApp is the program whose log Log is, as Failed names it.
var logApp string

// LogAs makes app's log (logline's place for it, or the file the environment variable
// override names) where the detail of failures goes, and the log Failed points to.
func LogAs(app, override string) {
	Log, logApp = logline.Open(app, override), app
}

// Trouble is an error with its cause in the strip's own words, for the person at the
// screen ("OpenProject didn't answer"). Its Error is the error it carries, unchanged, so
// the programs and agents that read errors see what they did before.
type Trouble struct {
	Say string
	Err error
}

func (t *Trouble) Error() string {
	if t.Err == nil {
		return t.Say
	}
	return t.Err.Error()
}

func (t *Trouble) Unwrap() error { return t.Err }

// Troubled is err with its cause said as say; nil stays nil.
func Troubled(say string, err error) error {
	if err == nil {
		return nil
	}
	return &Trouble{Say: say, Err: err}
}

// ownerAway is what the person reads when strip-owner couldn't be reached.
const ownerAway = "strip-owner didn't answer"

// Reason is why err happened, as the person reads it: the deepest Trouble's words, since
// the deepest is nearest the cause; that strip-owner didn't answer, when it couldn't be
// reached; "" when the strip doesn't know.
func Reason(err error) string {
	say := ""
	for e := err; e != nil; {
		var t *Trouble
		if !errors.As(e, &t) {
			break
		}
		say, e = t.Say, t.Err
	}
	if say != "" {
		return say
	}
	// strip-owner is the one thing the strip reaches over a local socket.
	var op *net.OpError
	if errors.As(err, &op) && op.Op == "dial" && op.Net == "unix" {
		return ownerAway
	}
	return ""
}

// Failed is what the person reads when doing ("read the work package") failed with err:
// "Couldn't read the work package: OpenProject didn't answer.", or when the cause isn't
// known, that and where its detail is. The error goes to Log either way.
func Failed(doing string, err error) string {
	if err != nil {
		Log.Warn("failure shown", "doing", doing, "err", logline.Redact(err.Error()))
	}
	said := "Couldn't " + doing
	if reason := Reason(err); reason != "" {
		said += ": " + reason
	} else if err != nil && logApp != "" {
		said += "; what went wrong is in " + logApp + "'s log"
	}
	if !strings.HasSuffix(said, ".") && !strings.HasSuffix(said, "?") && !strings.HasSuffix(said, "!") {
		said += "."
	}
	return said
}
