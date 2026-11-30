//go:build !windows

package haiku

import "os/exec"

// hideConsole does nothing here: only Windows gives a child program a console.
func hideConsole(*exec.Cmd) {}
