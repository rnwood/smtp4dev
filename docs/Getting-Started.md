# Getting Started

1. **Install smtp4dev.** Follow the [installation instructions](Installation.md) for your platform. This includes Windows, macOS, Linux, Docker, the .NET global tool and Windows service/IIS deployments.

2. **Start smtp4dev.** Run `smtp4dev` (or `smtp4dev.exe` on Windows). For Docker or the .NET tool, use the command shown in the installation guide.

3. **Open the web interface.** smtp4dev prints the address it is listening on at startup. The default is <http://localhost:5000>.

   ```text
   Now listening on: http://localhost:5000
   ```

   If you use a different port or `BasePath`, open the URL shown in the console.

4. **Check that the SMTP server started.** At the top right of the web interface the SMTP server status button should show `SMTP server listening on port 25` (or the port you configured). Click the button to stop or start the SMTP, IMAP and POP3 servers.

   If the server fails to start, the status area shows the error. The usual cause is another program using the port or missing permission to bind it. You can configure another port with `--smtpport=2525` (or in the settings dialog; setting the port through the command line or environment locks it in the UI).

5. **Configure your application to send email through smtp4dev.** Use `localhost` (or the machine's hostname/IP address) and the SMTP port shown in the interface. The default SMTP port is `25`; common alternatives are `2525` or Docker's published port. No TLS or authentication is required by default. See [Configuring Clients](Configuring-Clients.md).

6. **Send a test email.** The message appears on the **Messages** tab. Open it to preview HTML, inspect headers, MIME parts and attachments, or view the raw source. See the [Web Interface guide](Web-Interface.md).

## Next steps

- [Configuration Reference](Configuration-Reference.md) - all settings, CLI options and environment variables
- [Mailbox routing](Configuration.md#mailbox-configuration) - route messages to different mailboxes with recipient, header, source or authenticated-user filters
- [REST API](API.md) and [automated testing](Testing.md) - use smtp4dev in integration tests and CI
- [IMAP and POP3](IMAP-and-POP3.md) - retrieve captured mail with a normal email client
- [Relay and Scripting](Relay-and-Scripting.md) - send/relay mail and simulate SMTP errors with JavaScript expressions
- [Security and Authentication](Security-and-Authentication.md) - enable authentication and protect smtp4dev before exposing it beyond localhost
