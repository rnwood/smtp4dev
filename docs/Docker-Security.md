# Docker Security Guidelines for smtp4dev

## Security warning: prevent accidental public exposure

smtp4dev is a development/test mail server, not a hardened production mail server. By default the web UI, REST API, Swagger UI, SignalR hub, SMTP, IMAP and POP3 listeners have **no authentication** and HTTP is plain text. Never expose smtp4dev directly to the internet or an untrusted network.

## The problem

Docker's port publishing (`-p` or Compose `ports:`) binds to `0.0.0.0` (all host interfaces) unless a bind address is specified. Publishing `-p 5000:80` can therefore make the captured emails and configuration reachable from other machines.

## Secure port publishing

### Docker command line

❌ **INSECURE** (publishes to all interfaces):

```bash
docker run -p 5000:80 -p 25:25 -p 143:143 -p 110:110 rnwood/smtp4dev:v3
```

✅ **SECURE** (localhost only):

```bash
docker run \
  -p 127.0.0.1:5000:80 \
  -p 127.0.0.1:25:25 \
  -p 127.0.0.1:143:143 \
  -p 127.0.0.1:110:110 \
  rnwood/smtp4dev:v3
```

For IPv6, wrap the address in brackets, for example `-p [::1]:5000:80`.

### Docker Compose

❌ **INSECURE** `docker-compose.yml`:

```yaml
services:
  smtp4dev:
    image: rnwood/smtp4dev:v3
    ports:
      - '5000:80'    # Exposed to all interfaces
      - '25:25'
      - '143:143'
      - '110:110'
```

✅ **SECURE** `docker-compose.yml` with localhost-only ports and built-in web authentication:

```yaml
services:
  smtp4dev:
    image: rnwood/smtp4dev:v3
    ports:
      - '127.0.0.1:5000:80'
      - '127.0.0.1:25:25'
      - '127.0.0.1:143:143'
      - '127.0.0.1:110:110'
    volumes:
      - smtp4dev-data:/smtp4dev
    environment:
      - ServerOptions__Urls=http://*:80
      - ServerOptions__HostName=smtp4dev
      # Protect the web UI, API and SignalR hub with HTTP Basic auth.
      # Use HTTPS at a reverse proxy before relying on Basic auth on a network.
      - ServerOptions__WebAuthenticationRequired=true
      - ServerOptions__Users__0__Username=admin
      - ServerOptions__Users__0__Password=change-me
volumes:
  smtp4dev-data:
```

## How port binding works

With a `127.0.0.1:` (IPv4) or `[::1]:` (IPv6) prefix:

- The service is accessible only from the Docker host itself.
- Other machines cannot connect to the published ports.

Without a bind address:

- Docker binds to all host interfaces (`0.0.0.0`/`::`).
- The service becomes reachable from any machine that can route to the Docker host.

## If you need access from another machine

### Option 1: Specific internal interface

Bind only to a private network interface:

```bash
docker run -p 192.168.1.100:5000:80 rnwood/smtp4dev:v3
```

### Option 2: Reverse proxy with TLS and authentication

Put nginx, Traefik, Caddy or another reverse proxy in front of the web UI/API, terminate TLS there, add access control, and forward WebSocket traffic for `/hubs/notifications`. You can also enable smtp4dev's own `WebAuthenticationRequired` and `Users` settings as an additional layer. See [HTTPS for Web Interface](HTTPS-TLS-SSL-for-the-web-interface.md) and [Security and Authentication](Security-and-Authentication.md).

### Option 3: Container-network-only access

To let other containers on the same Docker network reach smtp4dev without publishing ports on the host, omit `ports:` entirely and connect using the service name (for example `smtp4dev:25` and `http://smtp4dev/api`). Do not publish `5000:80` on the host if you do not want host/network access.

> Note: `internal: true` on a Docker network prevents external routing, including outbound connections. That breaks outbound SMTP relay and OIDC/OAuth2 discovery/JWKS validation. Use a normal bridge network without published ports instead when smtp4dev needs outbound access.

## Additional security considerations

1. **Use non-standard host ports** where appropriate, for example `127.0.0.1:2525:25` for SMTP.
2. **Firewall rules**: restrict access at the host firewall in addition to Docker port binding.
3. **Authentication is not a substitute for TLS**: HTTP Basic authentication sends credentials in base64 over plain HTTP. Use a TLS reverse proxy or smtp4dev Kestrel HTTPS (see [HTTPS for Web Interface](HTTPS-TLS-SSL-for-the-web-interface.md)).
4. **Do not reuse real credentials**: the `Users` list is shared by web/API, SMTP and IMAP. Use test-only credentials.
5. **Protect the API**: when settings are editable, `GET /api/Server` returns configured users and the relay password. Set `--locksettings`/`LockSettings=true` or `--nousersettings` where possible, and never expose the API to untrusted clients.
6. **POP3/IMAP exposure**: IMAP and POP3 use plain TCP by default; POP3 password validation is limited (see [IMAP and POP3](IMAP-and-POP3.md)). Keep them on localhost/internal networks.
7. **Regular updates**: keep the image updated to receive bug and security fixes.
8. **Logs**: monitor access and review the Server Log tab/API.

## Reference

- [Docker Documentation: Port Publishing](https://docs.docker.com/engine/network/port-publishing/)
- [Docker Security Best Practices](https://docs.docker.com/develop/security-best-practices/)
