# HTTPS for the Web Interface

The web interface, REST API, SignalR hub and Swagger UI are served by ASP.NET Core Kestrel. By default they listen on plain HTTP at `http://localhost:5000` (`ServerOptions:Urls` / `--urls`). Enable HTTPS by configuring an HTTPS URL and a certificate.

## Quick start with Kestrel

### Command line

```bash
smtp4dev --urls="https://localhost:5001;http://localhost:5000"
```

You must also provide a certificate through Kestrel configuration, as shown below. The `--urls` option is not available to the desktop app, which always listens on a temporary localhost HTTP port.

### appsettings.json (default certificate)

Configure listening URLs under `ServerOptions` and the Kestrel default certificate:

```json
{
  "ServerOptions": {
    "Urls": "https://localhost:5001;http://localhost:5000"
  },
  "Kestrel": {
    "Certificates": {
      "Default": {
        "Path": "C:\\certs\\smtp4dev.pfx",
        "Password": "change-me"
      }
    }
  }
}
```

Paths are resolved relative to the process working directory. On Linux/macOS use forward slashes. Instead of `Path`/`Password`, Kestrel also supports certificate store references (`Subject`, `Store`, `Location`, `AllowInvalid`) or a certificate object passed by code; see the [ASP.NET Core Kestrel endpoint documentation](https://learn.microsoft.com/en-us/aspnet/core/fundamentals/servers/kestrel/endpoints?view=aspnetcore-10.0#configure-https-in-appsettingsjson).

### Environment variables

```bash
ServerOptions__Urls="https://localhost:5001;http://localhost:5000"
Kestrel__Certificates__Default__Path="/certs/smtp4dev.pfx"
Kestrel__Certificates__Default__Password="change-me"
```

### Alternative: Kestrel endpoints

For finer control (different certificates/bindings per endpoint), use `Kestrel:Endpoints` and clear `ServerOptions:Urls` so smtp4dev does not also call `UseUrls`:

```json
{
  "ServerOptions": {
    "Urls": ""
  },
  "Kestrel": {
    "Endpoints": {
      "Https": {
        "Url": "https://localhost:5001",
        "Certificate": { "Path": "C:\\certs\\smtp4dev.pfx", "Password": "change-me" }
      },
      "Http": {
        "Url": "http://localhost:5000"
      }
    }
  }
}
```

### Docker with HTTPS

Mount the certificate into the container and configure Kestrel through environment variables:

```bash
docker run --rm \
  -p 127.0.0.1:5001:443 \
  -v /path/to/certs:/certs:ro \
  -e ServerOptions__Urls="https://*:443" \
  -e Kestrel__Certificates__Default__Path="/certs/smtp4dev.pfx" \
  -e Kestrel__Certificates__Default__Password="change-me" \
  rnwood/smtp4dev:v3
```

## Development certificate

For local development, trust the ASP.NET Core development certificate once:

```bash
dotnet dev-certs https --trust
```

Then run with `--urls=https://localhost:5001;http://localhost:5000` and configure the development certificate through Kestrel configuration (or use `dotnet dev-certs https -ep cert.pfx -p change-me` and the `Kestrel:Certificates:Default` settings above). Clients that do not trust the certificate will see certificate warnings/errors.

## Reverse proxy deployment

A reverse proxy (nginx, Traefik, Caddy, IIS) is often the simplest way to add TLS, hostname-based routing and access control. When using one:

- Terminate HTTPS at the proxy and forward to smtp4dev over HTTP on localhost or a private Docker network.
- Forward WebSocket upgrades for `/hubs/notifications`; otherwise live updates and Server Log streaming will fall back/fail.
- Set `ServerOptions:BasePath` if smtp4dev is hosted under a path prefix (for example `/smtp4dev`) and configure the proxy to preserve that prefix.
- smtp4dev does not itself configure `ForwardedHeaders`, HSTS or automatic HTTP-to-HTTPS redirects. Configure redirects, forwarded headers and security headers on the proxy, or configure Kestrel redirect/HTTPS directly.
- Enable `WebAuthenticationRequired`/`Users` as an additional application-level layer, or enforce access control at the proxy. See [Security and Authentication](Security-and-Authentication.md).

Example nginx location:

```nginx
location / {
    proxy_pass http://127.0.0.1:5000;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto https;
}
```

## Notes

- `ServerOptions:TlsMode`, `TlsCertificate` and the other SMTP TLS settings control **SMTP/POP3**, not the web interface. Web HTTPS uses Kestrel's top-level `Kestrel` configuration. See [SMTP TLS/SSL](TLS-SSL-for-SMTP.md).
- Running behind HTTPS does not by itself enable API authentication; configure `WebAuthenticationRequired` and users if the site is reachable by untrusted clients.
- The Linux container's Kestrel default HTTPS port is 443; publish it to a localhost host port as shown.
