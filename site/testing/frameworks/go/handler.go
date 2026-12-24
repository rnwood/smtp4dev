package maildemo

import (
	"encoding/json"
	"fmt"
	"net/http"
	"net/smtp"
)

type welcomeRequest struct {
	Name string `json:"name"`
	To   string `json:"to"`
}

// WelcomeHandler sends a welcome email to smtp4dev and returns 202 Accepted.
func WelcomeHandler(smtpPort int) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if r.Method != http.MethodPost {
			http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
			return
		}

		var req welcomeRequest
		if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
			http.Error(w, "invalid JSON", http.StatusBadRequest)
			return
		}
		if req.Name == "" {
			req.Name = "friend"
		}
		if req.To == "" {
			req.To = "user@example.com"
		}

		msg := []byte("From: dev@example.com\r\n" +
			"To: " + req.To + "\r\n" +
			"Subject: Welcome aboard\r\n" +
			"\r\n" +
			"Hello " + req.Name + ", your account is ready.\r\n")

		addr := fmt.Sprintf("127.0.0.1:%d", smtpPort)
		if err := smtp.SendMail(addr, nil, "dev@example.com", []string{req.To}, msg); err != nil {
			http.Error(w, err.Error(), http.StatusInternalServerError)
			return
		}

		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusAccepted)
		_, _ = w.Write([]byte(`{"queued":true}`))
	}
}
