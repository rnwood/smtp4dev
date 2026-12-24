package com.example.maildemo;

import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.TimeUnit;

final class Smtp4devProcess implements AutoCloseable {

    private final Process process;

    private Smtp4devProcess(Process process) {
        this.process = process;
    }

    static Smtp4devProcess start(int readyPort, String... args) throws Exception {
        List<String> command = new ArrayList<>();
        command.add(binary());
        command.addAll(Arrays.asList(args));

        ProcessBuilder builder = new ProcessBuilder(command);
        builder.redirectError(ProcessBuilder.Redirect.DISCARD);
        Process process = builder.start();
        waitForPort(readyPort, Duration.ofSeconds(15));
        return new Smtp4devProcess(process);
    }

    private static String binary() {
        String value = System.getenv("SMTP4DEV_BIN");
        return value == null || value.isBlank() ? "smtp4dev" : value;
    }

    private static void waitForPort(int port, Duration timeout) throws Exception {
        long deadline = System.nanoTime() + timeout.toNanos();
        while (System.nanoTime() < deadline) {
            try (Socket socket = new Socket()) {
                socket.connect(new InetSocketAddress("127.0.0.1", port), 300);
                return;
            } catch (IOException ignored) {
                Thread.sleep(100);
            }
        }
        throw new IllegalStateException("Port " + port + " did not open within " + timeout);
    }

    String awaitStdout(Duration timeout) throws Exception {
        String output = new String(process.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
        if (!process.waitFor(timeout.toMillis(), TimeUnit.MILLISECONDS)) {
            throw new IllegalStateException("smtp4dev did not exit within " + timeout);
        }
        if (process.exitValue() != 0) {
            throw new IllegalStateException("smtp4dev exited with code " + process.exitValue());
        }
        return output;
    }

    @Override
    public void close() {
        process.descendants().forEach(ProcessHandle::destroy);
        process.destroy();
        try {
            if (!process.waitFor(5, TimeUnit.SECONDS)) {
                process.destroyForcibly();
            }
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        }
    }
}
