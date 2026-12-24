package maildemo

import (
	"bytes"
	"io"
	"net"
	"os"
	"os/exec"
	"testing"
	"time"
)

type smtp4devProcess struct {
	cmd    *exec.Cmd
	stdout bytes.Buffer
	done   chan struct{}
	err    error
}

func smtp4devBin() string {
	if bin := os.Getenv("SMTP4DEV_BIN"); bin != "" {
		return bin
	}
	return "smtp4dev"
}

// startSmtp4dev starts smtp4dev, waits until its SMTP port is open, and
// guarantees the process is stopped when the test finishes.
func startSmtp4dev(t *testing.T, readyPort int, args ...string) *smtp4devProcess {
	t.Helper()

	cmd := exec.Command(smtp4devBin(), args...)
	proc := &smtp4devProcess{cmd: cmd, done: make(chan struct{})}
	cmd.Stdout = &proc.stdout
	cmd.Stderr = io.Discard

	if err := cmd.Start(); err != nil {
		t.Fatalf("start smtp4dev: %v", err)
	}
	go func() {
		proc.err = cmd.Wait()
		close(proc.done)
	}()

	t.Cleanup(func() {
		select {
		case <-proc.done:
		default:
			_ = cmd.Process.Kill()
			<-proc.done
		}
	})

	waitForPort(t, readyPort, 15*time.Second)
	return proc
}

func waitForPort(t *testing.T, port int, timeout time.Duration) {
	t.Helper()

	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		conn, err := net.DialTimeout("tcp", net.JoinHostPort("127.0.0.1", itoa(port)), 300*time.Millisecond)
		if err == nil {
			_ = conn.Close()
			return
		}
		time.Sleep(100 * time.Millisecond)
	}
	t.Fatalf("port %d did not open within %s", port, timeout)
}

func (p *smtp4devProcess) wait(t *testing.T, timeout time.Duration) error {
	t.Helper()

	select {
	case <-p.done:
		return p.err
	case <-time.After(timeout):
		t.Fatalf("smtp4dev did not exit within %s", timeout)
		return nil
	}
}

func itoa(value int) string {
	if value == 0 {
		return "0"
	}
	var digits []byte
	for value > 0 {
		digits = append([]byte{byte('0' + value%10)}, digits...)
		value /= 10
	}
	return string(digits)
}
