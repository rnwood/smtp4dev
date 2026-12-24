# SMTP TLS/SSL

TLS is disabled by default. smtp4dev supports STARTTLS (upgrade an existing SMTP connection) and implicit TLS/SMTPS (TLS from connect). POP3 has independent TLS settings described in [IMAP and POP3](IMAP-and-POP3.md#pop3).

## TLS modes

Set `ServerOptions:TlsMode` (`--tlsmode=...`) for SMTP:

| Value | Behaviour |
|---|---|
| `None` (default) | TLS is disabled and not advertised. |
| `StartTls` | Connections start in plain text and upgrade when the client sends `STARTTLS`. |
| `ImplicitTls` | TLS is negotiated immediately on connect (SMTPS, usually port 465). |

The client and server modes must match. If the client expects TLS on a plain connection (or sends plain text to an implicit-TLS listener), it will report a protocol/handshake error.

Other relevant settings:

- `SecureConnectionRequired` (`--secureconnectionrequired`): reject SMTP authentication/mail commands until the connection is encrypted with TLS. Requires a TLS mode other than `None`.
- `SslProtocols` (`--sslprotocols`): comma-separated `SslProtocols` values allowed for TLS, for example `Tls12,Tls13`. Empty uses OS defaults.
- `TlsCipherSuites` (`--tlsciphersuites`): comma-separated TLS cipher suites, where supported by the platform/OS (not supported on Windows). Empty uses system defaults.
- `TlsCertificateStoreThumbprint` (`--tlscertificatestorethumbprint`): load a certificate (with private key) from `LocalMachine\My` by thumbprint. The account running smtp4dev must have read access to the private key. When set, it takes precedence over `TlsCertificate`.

These settings can also be set in `appsettings.json`; see [Configuration Reference](Configuration-Reference.md#server-options).

## Certificate configuration

Certificate settings are shared by SMTP and POP3 TLS. They can be provided in one of these ways, in precedence order:

1. **Windows/local machine certificate store**: set `TlsCertificateStoreThumbprint`. The certificate is loaded from `LocalMachine\My` and must have an accessible private key.
2. **PFX/PKCS#12 bundle**: set `TlsCertificate` to a `.pfx`/`.p12` file. Set `TlsCertificatePassword` if it is password-protected. The private key must be included.
3. **Certificate file + PEM private key**: set `TlsCertificate` to a `.cer`/`.crt`/`.pem` certificate file and `TlsCertificatePrivateKey` to the corresponding PEM private key file (`-----BEGIN ... PRIVATE KEY-----`). Supported key algorithms are RSA, DSA and ECDSA. `TlsCertificatePassword` is not needed for this form unless the resulting PKCS#12 export is protected. A plain certificate file containing a PEM private key block is **not** read as a combined bundle; supply the key file separately or use PKCS#12.
4. **Auto-generated self-signed certificate** (default when no certificate option is set): generated for `HostName` (`--hostname`) with the hostname as a DNS subject alternative name, valid for 10 years. The certificate and `.cer` files are written to the current working directory as `selfsigned-certificate.pfx` and `selfsigned-certificate.cer`; the paths are logged at startup.

When an existing auto-generated certificate is loaded, it is reused only if its subject is exactly `CN=<HostName>`, the hostname is present in its subject alternative names, and it does not expire within the next 30 days. Otherwise a new self-signed certificate is generated.

## Client validation and trust

Clients commonly validate that the server certificate is trusted for the hostname they connect to:

- Configure `HostName`/`--hostname` to match the name clients use (not just the machine's name if clients connect via `localhost`).
- Trust the auto-generated `selfsigned-certificate.cer` public certificate in the client/OS trust store, or configure the client to trust/allow the certificate for development. On Windows, import it into `Trusted Root Certification Authorities`.
- If a client rejects the certificate, check the hostname/SNI, certificate expiry, SAN entries and trust chain. The certificate path and expiry are logged at startup.

To use HTTPS/TLS for the **web interface** (rather than SMTP), see [HTTPS for Web Interface](HTTPS-TLS-SSL-for-the-web-interface.md).
