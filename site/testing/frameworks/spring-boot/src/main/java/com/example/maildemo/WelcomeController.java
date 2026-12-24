package com.example.maildemo;

import java.util.Map;

import org.springframework.http.ResponseEntity;
import org.springframework.mail.SimpleMailMessage;
import org.springframework.mail.javamail.JavaMailSender;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RestController;

@RestController
public class WelcomeController {

    private final JavaMailSender sender;

    public WelcomeController(JavaMailSender sender) {
        this.sender = sender;
    }

    @PostMapping("/welcome")
    public ResponseEntity<Map<String, Object>> welcome(@RequestBody Map<String, String> body) {
        SimpleMailMessage message = new SimpleMailMessage();
        message.setFrom("dev@example.com");
        message.setTo(body.getOrDefault("to", "user@example.com"));
        message.setSubject("Welcome aboard");
        message.setText("Hello " + body.getOrDefault("name", "friend") + ", your account is ready.");
        sender.send(message);
        return ResponseEntity.accepted().body(Map.of("queued", true));
    }
}
