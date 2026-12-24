package com.example.maildemo;

import static org.assertj.core.api.Assertions.assertThat;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.jsonPath;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import java.time.Duration;

import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.autoconfigure.web.servlet.AutoConfigureMockMvc;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.http.MediaType;
import org.springframework.test.web.servlet.MockMvc;

@SpringBootTest(properties = {
    "spring.mail.host=127.0.0.1",
    "spring.mail.port=2525",
    "spring.mail.properties[mail.smtp.auth]=false",
    "spring.mail.properties[mail.smtp.starttls.enable]=false",
    "spring.mail.properties[mail.smtp.starttls.required]=false",
    "spring.mail.properties[mail.smtp.ssl.enable]=false"
})
@AutoConfigureMockMvc
class EmailCliTest {

    @Autowired
    private MockMvc mockMvc;

    @Test
    void capturesWelcomeEmailFromCliStdout() throws Exception {
        try (Smtp4devProcess smtp4dev = Smtp4devProcess.start(
                2525,
                "--delivertostdout=*",
                "--exitafter=1",
                "--smtpport=2525",
                "--imapport=0",
                "--pop3port=0",
                "--db=",
                "--nousersettings",
                "--urls=http://127.0.0.1:0")) {

            mockMvc.perform(post("/welcome")
                    .contentType(MediaType.APPLICATION_JSON)
                    .content("{\"name\":\"Ada\",\"to\":\"ada@example.com\"}"))
                .andExpect(status().isAccepted())
                .andExpect(jsonPath("$.queued").value(true));

            String stdout = smtp4dev.awaitStdout(Duration.ofSeconds(15));
            String raw = stdout.split("--- BEGIN SMTP4DEV MESSAGE ---", 2)[1]
                .split("--- END SMTP4DEV MESSAGE ---", 2)[0]
                .trim();

            assertThat(raw)
                .contains("To: ada@example.com")
                .contains("Subject: Welcome aboard")
                .contains("Hello Ada, your account is ready.");
        }
    }
}
