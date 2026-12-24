package com.example.maildemo;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.Duration;
import java.util.concurrent.atomic.AtomicBoolean;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;

import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.autoconfigure.web.servlet.AutoConfigureMockMvc;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.http.MediaType;
import org.springframework.test.web.servlet.MockMvc;

@SpringBootTest(properties = {
    "spring.mail.host=127.0.0.1",
    "spring.mail.port=2526",
    "spring.mail.properties[mail.smtp.auth]=false",
    "spring.mail.properties[mail.smtp.starttls.enable]=false",
    "spring.mail.properties[mail.smtp.starttls.required]=false",
    "spring.mail.properties[mail.smtp.ssl.enable]=false"
})
@AutoConfigureMockMvc
class EmailApiTest {

    private static final String API = "http://127.0.0.1:5001";

    @Autowired
    private MockMvc mockMvc;

    private final HttpClient http = HttpClient.newHttpClient();
    private final ObjectMapper mapper = new ObjectMapper();

    @Test
    void assertsWelcomeEmailThroughRestApi() throws Exception {
        try (Smtp4devProcess smtp4dev = Smtp4devProcess.start(
                2526,
                "--smtpport=2526",
                "--urls=" + API,
                "--imapport=0",
                "--pop3port=0",
                "--db=",
                "--nousersettings")) {

            waitForApi();
            assertEquals(200, send("DELETE", "/api/Messages/*", null).statusCode());

            mockMvc.perform(post("/welcome")
                    .contentType(MediaType.APPLICATION_JSON)
                    .content("{\"name\":\"Grace\",\"to\":\"grace@example.com\"}"))
                .andExpect(status().isAccepted());

            JsonNode message = null;
            long deadline = System.currentTimeMillis() + 10_000;
            while (message == null) {
                JsonNode listing = mapper.readTree(send("GET", "/api/Messages?pageSize=50", null).body());
                for (JsonNode item : listing.path("results")) {
                    if ("Welcome aboard".equals(item.path("subject").asText())) {
                        message = item;
                        break;
                    }
                }
                if (message == null) {
                    assertTrue(System.currentTimeMillis() < deadline, "Welcome email was not captured");
                    Thread.sleep(150);
                }
            }

            assertTrue(message.path("from").asText().contains("dev@example.com"));
            AtomicBoolean addressedToGrace = new AtomicBoolean(false);
            message.path("to").forEach(value -> {
                if ("grace@example.com".equals(value.asText())) {
                    addressedToGrace.set(true);
                }
            });
            assertTrue(addressedToGrace.get(), "to should contain grace@example.com");

            String id = message.path("id").asText();
            String raw = send("GET", "/api/Messages/" + id + "/raw", null).body();
            assertTrue(raw.contains("Subject: Welcome aboard"), "raw message should include subject");
            assertTrue(raw.contains("Hello Grace, your account is ready."), "raw message should include body");

            String plain = send("GET", "/api/Messages/" + id + "/plaintext", null).body();
            assertTrue(plain.contains("Hello Grace, your account is ready."), "plaintext should include body");
        }
    }

    private HttpResponse<String> send(String method, String path, String body) throws Exception {
        HttpRequest.Builder builder = HttpRequest.newBuilder(URI.create(API + path))
            .method(method, body == null ? HttpRequest.BodyPublishers.noBody() : HttpRequest.BodyPublishers.ofString(body));
        if (body != null) {
            builder.header("Content-Type", "application/json");
        }
        return http.send(builder.build(), HttpResponse.BodyHandlers.ofString());
    }

    private void waitForApi() throws Exception {
        long deadline = System.nanoTime() + Duration.ofSeconds(15).toNanos();
        while (System.nanoTime() < deadline) {
            try {
                if (send("GET", "/api/Messages?pageSize=50", null).statusCode() == 200) {
                    return;
                }
            } catch (Exception ignored) {
                // smtp4dev has not started listening yet.
            }
            Thread.sleep(150);
        }
        throw new IllegalStateException("smtp4dev API did not become ready");
    }
}
