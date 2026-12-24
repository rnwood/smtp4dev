package maildemo

import (
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

func TestCapturesWelcomeEmailFromCliStdout(t *testing.T) {
	proc := startSmtp4dev(t, 2525,
		"--delivertostdout=*",
		"--exitafter=1",
		"--smtpport=2525",
		"--imapport=0",
		"--pop3port=0",
		"--db=",
		"--nousersettings",
		"--urls=http://127.0.0.1:0",
	)

	mux := http.NewServeMux()
	mux.HandleFunc("/welcome", WelcomeHandler(2525))

	request := httptest.NewRequest(http.MethodPost, "/welcome",
		strings.NewReader(`{"name":"Ada","to":"ada@example.com"}`))
	request.Header.Set("Content-Type", "application/json")
	recorder := httptest.NewRecorder()
	mux.ServeHTTP(recorder, request)

	if recorder.Code != http.StatusAccepted {
		t.Fatalf("status = %d, want 202; body: %s", recorder.Code, recorder.Body.String())
	}

	if err := proc.wait(t, 15*time.Second); err != nil {
		t.Fatalf("smtp4dev exited with %v; stdout: %s", err, proc.stdout.String())
	}

	output := proc.stdout.String()
	_, afterBegin, found := strings.Cut(output, "--- BEGIN SMTP4DEV MESSAGE ---")
	if !found {
		t.Fatalf("begin marker missing from stdout: %q", output)
	}
	raw, _, found := strings.Cut(afterBegin, "--- END SMTP4DEV MESSAGE ---")
	if !found {
		t.Fatalf("end marker missing from stdout: %q", output)
	}

	for _, expected := range []string{
		"To: ada@example.com",
		"Subject: Welcome aboard",
		"Hello Ada, your account is ready.",
	} {
		if !strings.Contains(raw, expected) {
			t.Errorf("captured message does not contain %q:\n%s", expected, raw)
		}
	}
}
