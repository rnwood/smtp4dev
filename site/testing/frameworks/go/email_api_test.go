package maildemo

import (
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

type messageList struct {
	Results []messageSummary `json:"results"`
}

type messageSummary struct {
	ID      string   `json:"id"`
	Subject string   `json:"subject"`
	From    string   `json:"from"`
	To      []string `json:"to"`
}

func TestAssertsWelcomeEmailThroughRestApi(t *testing.T) {
	_ = startSmtp4dev(t, 2526,
		"--smtpport=2526",
		"--urls=http://127.0.0.1:5001",
		"--imapport=0",
		"--pop3port=0",
		"--db=",
		"--nousersettings",
	)

	const api = "http://127.0.0.1:5001"
	waitForAPI(t, api, 15*time.Second)

	deleteRequest, _ := http.NewRequest(http.MethodDelete, api+"/api/Messages/*", nil)
	deleteResponse, err := http.DefaultClient.Do(deleteRequest)
	if err != nil {
		t.Fatalf("clear messages: %v", err)
	}
	_ = deleteResponse.Body.Close()
	if deleteResponse.StatusCode != http.StatusOK {
		t.Fatalf("DELETE /api/Messages/* status = %d", deleteResponse.StatusCode)
	}

	mux := http.NewServeMux()
	mux.HandleFunc("/welcome", WelcomeHandler(2526))
	request := httptest.NewRequest(http.MethodPost, "/welcome",
		strings.NewReader(`{"name":"Grace","to":"grace@example.com"}`))
	request.Header.Set("Content-Type", "application/json")
	recorder := httptest.NewRecorder()
	mux.ServeHTTP(recorder, request)
	if recorder.Code != http.StatusAccepted {
		t.Fatalf("status = %d, want 202; body: %s", recorder.Code, recorder.Body.String())
	}

	var message *messageSummary
	deadline := time.Now().Add(10 * time.Second)
	for message == nil {
		response, err := http.Get(api + "/api/Messages?pageSize=50")
		if err != nil {
			t.Fatalf("list messages: %v", err)
		}
		var list messageList
		err = json.NewDecoder(response.Body).Decode(&list)
		_ = response.Body.Close()
		if err != nil {
			t.Fatalf("decode messages: %v", err)
		}
		for i := range list.Results {
			if list.Results[i].Subject == "Welcome aboard" {
				message = &list.Results[i]
				break
			}
		}
		if message == nil {
			if time.Now().After(deadline) {
				t.Fatal("welcome email was not captured")
			}
			time.Sleep(150 * time.Millisecond)
		}
	}

	if !strings.Contains(message.From, "dev@example.com") {
		t.Errorf("from = %q", message.From)
	}
	if len(message.To) == 0 || message.To[0] != "grace@example.com" {
		t.Errorf("to = %v", message.To)
	}

	raw := getString(t, api+"/api/Messages/"+message.ID+"/raw")
	for _, expected := range []string{
		"Subject: Welcome aboard",
		"Hello Grace, your account is ready.",
	} {
		if !strings.Contains(raw, expected) {
			t.Errorf("raw message does not contain %q", expected)
		}
	}

	plain := getString(t, api+"/api/Messages/"+message.ID+"/plaintext")
	if !strings.Contains(plain, "Hello Grace, your account is ready.") {
		t.Errorf("plaintext body = %q", plain)
	}
}

func waitForAPI(t *testing.T, api string, timeout time.Duration) {
	t.Helper()

	deadline := time.Now().Add(timeout)
	for {
		response, err := http.Get(api + "/api/Messages?pageSize=50")
		if err == nil {
			_ = response.Body.Close()
			if response.StatusCode == http.StatusOK {
				return
			}
		}
		if time.Now().After(deadline) {
			t.Fatalf("smtp4dev API at %s did not become ready", api)
		}
		time.Sleep(150 * time.Millisecond)
	}
}

func getString(t *testing.T, url string) string {
	t.Helper()

	response, err := http.Get(url)
	if err != nil {
		t.Fatalf("GET %s: %v", url, err)
	}
	defer response.Body.Close()
	body, err := io.ReadAll(response.Body)
	if err != nil {
		t.Fatalf("read %s: %v", url, err)
	}
	if response.StatusCode != http.StatusOK {
		t.Fatalf("GET %s status = %d", url, response.StatusCode)
	}
	return string(body)
}
