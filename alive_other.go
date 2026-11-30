//go:build !windows

package strip

import (
	"errors"
	"syscall"
)

// alive says process pid is still running.
func alive(pid int) bool {
	if pid <= 0 {
		return false
	}
	err := syscall.Kill(pid, 0)
	return err == nil || errors.Is(err, syscall.EPERM)
}
