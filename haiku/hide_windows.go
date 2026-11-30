package haiku

import (
	"os/exec"
	"syscall"
)

const createNoWindow = 0x08000000

// hideConsole gives a console program a console no one sees.
func hideConsole(cmd *exec.Cmd) {
	cmd.SysProcAttr = &syscall.SysProcAttr{CreationFlags: createNoWindow, HideWindow: true}
}
