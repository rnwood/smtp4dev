#![recursion_limit = "512"]
//! Application orchestration shared by CLI and Desktop.
pub mod tui;
pub mod tui_console;
pub use smtp4dev_core;
use anyhow::{anyhow, bail, Context, Result};
use smtp4dev_core::config::{self, CliOptions, Settings, VERSION};
use smtp4dev_core::runtime::AppState;
use smtp4dev_core::serverlog::ServerLog;
use smtp4dev_web::build_router;
use rustls::ServerConfig;
use serde_json::Value;
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio_rustls::server::TlsStream;
use tokio_rustls::TlsAcceptor;

pub const VERSION_INFO: &str = smtp4dev_core::config::INFO_VERSION;

pub struct RunningApp {
    pub state: Arc<AppState>,
    pub base_url: String,
    pub web_shutdown: watch::Sender<bool>,
    pub web_handle: JoinHandle<()>,
}

pub struct StartArgs {
    pub is_desktop: bool,
    pub fixed_urls: Option<String>,
    pub args: Vec<String>,
}

pub fn locked_from_cli(cli: &CliOptions) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let reason = "Specified using command line option or environment variable".to_string();
    let mut relay_section_present = false;
    for path in cli.overrides.keys() {
        if path.starts_with("RelayOptions.") { relay_section_present = true; }
        if let Some(k) = smtp4dev_web::server::locked_key_from_cli_path(path) {
            // LockSettings is not a property of the reference ApiModel.Server
            // DTO, so it never appears in lockedSettings.
            if k != "lockSettings" {
                out.insert(k, reason.clone());
            }
        }
    }
    if relay_section_present {
        for key in smtp4dev_web::server::relay_base_locked_keys() { out.insert((*key).to_string(), reason.clone()); }
    }
    if !cli.positional_users.is_empty() { out.insert("users".into(), reason.clone()); }
    if !cli.positional_mailboxes.is_empty() { out.insert("mailboxes".into(), reason.clone()); }
    if cli.overrides.contains_key("ServerOptions.BasePath") { out.insert("basePath".into(), reason.clone()); }
    out.extend(smtp4dev_web::server::compute_env_locked());
    // Aliases where CLI path name differs from DTO field name.
    if let Some(v) = out.get("spamScoringConfigPath").cloned() { out.insert("spamScoringConfigPath".into(), v); }
    out
}

fn deliver_to_stdout(args: &[String]) -> bool {
    args.iter().any(|a| a.to_ascii_lowercase().starts_with("--delivertostdout"))
}

/// True when this process was launched by the Windows Service Control Manager
/// (its parent process is `services.exe`). Used both to dispatch `--service`
/// through the SCM API and to reject `--service` outside SCM like upstream.
#[cfg(windows)]
pub fn is_running_under_scm() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return false;
        }
        let mut entry = PROCESSENTRY32W::default();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut processes: Vec<(u32, u32, String)> = Vec::new();
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let end = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                processes.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        let me = std::process::id();
        let Some((_, parent_pid, _)) = processes.iter().find(|(pid, _, _)| *pid == me) else {
            return false;
        };
        processes.iter().any(|(pid, _, name)| {
            *pid == *parent_pid && name.eq_ignore_ascii_case("services.exe")
        })
    }
}

#[cfg(not(windows))]
pub fn is_running_under_scm() -> bool {
    false
}

pub fn print_splash(args: &[String], is_desktop: bool) {
    let to_stderr = deliver_to_stdout(args);
    let lines = vec![
        "┌────────────.".to_string(),
        "|\\          / \\    version ".to_string() + VERSION_INFO,
        "| \\        /   \\   https://github.com/smtp4dev/smtp4dev".to_string(),
        "|  smtp4dev    /  Rust runtime version: rustc 1.101.0".to_string(),
        "|             /".to_string(),
        "└────────────'".to_string(),
        String::new(),
    ];
    if to_stderr { for l in lines { eprintln!("{l}"); } } else { for l in lines { println!("{l}"); } }
    let _ = is_desktop;
}

pub async fn start_app(start: StartArgs) -> Result<RunningApp> {
    let args = start.args;
    print_splash(&args, start.is_desktop);
    let boot_log = Arc::new(ServerLog::new(500));
    boot_log.info_detailed(
        "Rnwood.Smtp4dev.Program",
        format!("smtp4dev version \"{}\"", config::INFO_VERSION),
        format!("smtp4dev version {}", config::INFO_VERSION),
    );
    boot_log.info("Rnwood.Smtp4dev.Program", "https://github.com/smtp4dev/smtp4dev");
    boot_log.info_detailed(
        "Rnwood.Smtp4dev.Program",
        "Rust runtime version: \"rustc 1.101.0\"",
        "Rust runtime version: rustc 1.101.0",
    );
    if args.iter().any(|a| a.eq_ignore_ascii_case("--service")) && !is_running_under_scm() {
        boot_log.fatal(
            "Rnwood.Smtp4dev.Program",
            "The --service flag is only valid when the application is running under the Windows Service Control Manager.\nTo install smtp4dev as a Windows service, run: smtp4dev --install-service\nThen start it with: sc.exe start Smtp4dev",
        );
        bail!("__HANDLED__:1");
    }
    let cli = config::parse_cli(&args, start.is_desktop);
    if cli.help || !cli.bad_args.is_empty() || cli.error.is_some() {
        let mut msg = String::new();
        if !cli.bad_args.is_empty() {
            msg.push_str(&format!("Unrecognised command line arguments: {}", cli.bad_args.join(" ")));
            msg.push('\n');
        }
        if let Some(e) = &cli.error {
            msg.push_str(e);
            msg.push('\n');
        }
        msg.push_str(&config::help_text(start.is_desktop));
        if start.is_desktop {
            if cli.help && cli.bad_args.is_empty() && cli.error.is_none() {
                bail!("__HELP__:{}", config::help_text(start.is_desktop));
            }
            let mut text = String::new();
            for line in msg.lines() {
                if line.starts_with(" > For information") { break; }
                if !line.is_empty() { text.push_str(&format!("[FTL] {line}\n")); }
            }
            text.push_str(&config::help_text(start.is_desktop));
            bail!("__CLI_ERROR__:{text}");
        }
        if cli.help {
            boot_log.info("Program", msg);
            bail!("__HANDLED__:0");
        } else {
            boot_log.fatal("Program", msg);
            bail!("__HANDLED__:1");
        }
    }
    // CommandLineParser.cs prints this hint (with surrounding blank lines) after a successful parse.
    let hint = "\n > For help use argument --help\n\n";
    if deliver_to_stdout(&args) { eprint!("{hint}"); } else { print!("{hint}"); }
    if let Some(path) = &cli.install_path {
        std::env::set_current_dir(path).with_context(|| format!("Setting install path {path}"))?;
    }
    if let Err(e) = config::validate_cli_overrides(&cli) {
        boot_log.fatal_with_exception("Program", "A unhandled exception occurred.", &e.to_string());
        bail!("__HANDLED__:1");
    }
    // The reference logs these paths before binding appsettings/environment values (which can fail).
    let content_root = config::find_content_root().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let data_dir = config::get_data_dir(&cli);
    let _ = std::fs::create_dir_all(&data_dir);
    boot_log.info_detailed("Rnwood.Smtp4dev.Program", format!("Install location: \"{}\"", content_root.display()), format!("Install location: {}", content_root.display()));
    boot_log.info_detailed("Rnwood.Smtp4dev.Program", format!("DataDir: \"{}\"", data_dir.display()), format!("DataDir: {}", data_dir.display()));
    boot_log.info_detailed("Rnwood.Smtp4dev.Program", format!("Default settings file: \"{}\"", content_root.join("appsettings.json").display()), format!("Default settings file: {}", content_root.join("appsettings.json").display()));
    if !cli.no_user_settings {
        boot_log.info_detailed("Rnwood.Smtp4dev.Program", format!("User settings file: \"{}\"", data_dir.join("appsettings.json").display()), format!("User settings file: {}", data_dir.join("appsettings.json").display()));
    }
    let mut settings = config::load_settings(&cli, None, start.is_desktop)?;
    if let Err(e) = smtp4dev_core::scripting::validate_script_syntax(&settings.server, &settings.relay) {
        let msg = format!("Jint.ScriptPreparationException: Could not prepare script: {e}");
        boot_log.error_with_exception("Host", "Hosting failed to start", &msg);
        bail!("__HANDLED__:1");
    }
    // ASP.NET Core Module (IIS out-of-process hosting) supplies the internal
    // loopback port/path through environment variables. Honor them when no
    // explicit URL/CLI override was provided so the same `web.config` hosting
    // workflow works for the native binary.
    let ancm_port = std::env::var("ASPNETCORE_PORT").ok().filter(|p| !p.trim().is_empty());
    let runtime_urls: Option<String> = start.fixed_urls.clone().or_else(|| cli.urls.clone()).or_else(|| {
        ancm_port.map(|port| format!("http://127.0.0.1:{}", port.trim()))
    });
    if let Ok(appl_path) = std::env::var("ASPNETCORE_APPL_PATH") {
        let trimmed = appl_path.trim();
        if !trimmed.is_empty() && trimmed != "/" {
            settings.server.base_path = trimmed.to_string();
        }
    }
    if settings.debug_settings {
        eprintln!("{}", serde_json::to_string_pretty(&serde_json::json!({"ServerOptions": settings.server, "RelayOptions": settings.relay, "DesktopOptions": settings.desktop})).unwrap_or_default());
    }
    let all_locked = settings.server.lock_settings;
    let editable_file = true;
    let mut locked = locked_from_cli(&cli);
    if start.is_desktop {
        // Desktop locks basePath/urls conceptually; settings editing of those fields is not exposed.
    }
    let kestrel_raw = settings.raw.clone();
    let state = AppState::new_with_log(settings, start.is_desktop, locked, all_locked, editable_file, boot_log).await;

    // Start protocol servers.
    state.start_servers().await;

    // Start web listeners (Kestrel-compatible URLs, endpoints and certificate configuration).
    let settings_snapshot = { state.settings.read().await.server.clone() };
    let router = build_router(state.clone()).await;
    let specs = web_listener_specs(&settings_snapshot, &kestrel_raw, runtime_urls.as_deref());
    if specs.is_empty() {
        bail!("No web URLs configured");
    }
    let mut listeners = Vec::new();
    let mut base_url = String::new();
    for spec in &specs {
        match bind_web_spec(spec).await {
            Ok((listener, url)) => {
                if base_url.is_empty() { base_url = url.clone(); }
                listeners.push(listener);
                state.log.info_detailed("Rnwood.Smtp4dev.Program", format!("Now listening on: \"{url}\""), format!("Now listening on: {url}"));
            }
            Err(e) => {
                state.log.error("Program", format!("Failed to bind web URL '{}': {e}", spec.url));
                return Err(e);
            }
        }
    }
    let (web_shutdown, mut web_rx) = watch::channel(false);
    let handle = tokio::spawn(async move {
        let mut joins = Vec::new();
        for listener in listeners {
            let app = router.clone();
            joins.push(tokio::spawn(async move {
                match listener {
                    WebListener::Plain(listener) => {
                        let make = app.into_make_service();
                        if let Err(e) = axum::serve(listener, make).await { let _ = e; }
                    }
                    WebListener::Tls(listener) => {
                        let make = app.into_make_service();
                        if let Err(e) = axum::serve(listener, make).await { let _ = e; }
                    }
                }
            }));
        }
        let _ = web_rx.changed().await;
        for j in joins { j.abort(); }
    });
    Ok(RunningApp { state, base_url, web_shutdown, web_handle: handle })
}

#[derive(Clone, Default, Debug)]
pub struct WebCertConfig {
    pub path: Option<String>,
    pub key_path: Option<String>,
    pub password: String,
    pub subject: Option<String>,
    pub store: Option<String>,
    pub location: Option<String>,
    pub allow_invalid: bool,
}

impl WebCertConfig {
    fn from_value(v: &Value) -> Self {
        let get_str = |name: &str| smtp4dev_core::config::get_path(v, name).and_then(Value::as_str).map(str::to_string);
        Self {
            path: get_str("Path").filter(|s| !s.trim().is_empty()),
            key_path: get_str("KeyPath").filter(|s| !s.trim().is_empty()),
            password: get_str("Password").unwrap_or_default(),
            subject: get_str("Subject").filter(|s| !s.trim().is_empty()),
            store: get_str("Store").filter(|s| !s.trim().is_empty()),
            location: get_str("Location").filter(|s| !s.trim().is_empty()),
            allow_invalid: smtp4dev_core::config::get_path(v, "AllowInvalid").and_then(Value::as_bool).unwrap_or(false),
        }
    }
    fn is_configured(&self) -> bool { self.path.is_some() || self.subject.is_some() }
}

#[derive(Clone)]
struct WebListenerSpec {
    url: String,
    cert: Option<WebCertConfig>,
}

fn web_listener_specs(server: &smtp4dev_core::config::ServerOptions, raw: &Value, runtime_urls: Option<&str>) -> Vec<WebListenerSpec> {
    let kestrel = smtp4dev_core::config::get_path(raw, "Kestrel");
    let default_cert = kestrel
        .and_then(|k| smtp4dev_core::config::get_path(k, "Certificates.Default"))
        .map(WebCertConfig::from_value);
    let mut specs = Vec::new();
    if let Some(endpoints) = kestrel
        .and_then(|k| smtp4dev_core::config::get_path(k, "Endpoints"))
        .and_then(Value::as_object)
    {
        for (_name, ep) in endpoints {
            let Some(url_value) = smtp4dev_core::config::get_path(ep, "Url").and_then(Value::as_str) else { continue; };
            let cert = smtp4dev_core::config::get_path(ep, "Certificate")
                .map(WebCertConfig::from_value)
                .filter(WebCertConfig::is_configured)
                .or_else(|| default_cert.clone().filter(WebCertConfig::is_configured));
            for u in url_value.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                specs.push(WebListenerSpec { url: u.to_string(), cert: cert.clone() });
            }
        }
    }
    if specs.is_empty() {
        let urls = runtime_urls
            .map(str::to_string)
            .or_else(|| server.urls.clone().filter(|u| !u.trim().is_empty()))
            .or_else(aspnetcore_env_urls)
            .unwrap_or_default();
        let cert = default_cert.filter(WebCertConfig::is_configured);
        for u in urls.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            specs.push(WebListenerSpec { url: u.to_string(), cert: cert.clone() });
        }
    }
    if specs.is_empty() {
        specs.push(WebListenerSpec { url: "http://localhost:5000".into(), cert: None });
    }
    specs
}

/// Kestrel fallback when neither `--urls` nor `ServerOptions.Urls` supplies a
/// URL: `ASPNETCORE_HTTP_PORTS`/`ASPNETCORE_URLS` are honored like the .NET host.
fn aspnetcore_env_urls() -> Option<String> {
    if let Ok(urls) = std::env::var("ASPNETCORE_URLS") {
        let trimmed = urls.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let ports = std::env::var("ASPNETCORE_HTTP_PORTS").ok()?;
    let mapped: Vec<String> = ports
        .split([';', ','])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            if p.contains("://") {
                p.to_string()
            } else {
                format!("http://*:{p}")
            }
        })
        .collect();
    if mapped.is_empty() { None } else { Some(mapped.join(";")) }
}

pub struct TlsWebListener {
    inner: TcpListener,
    acceptor: TlsAcceptor,
}

impl axum::serve::Listener for TlsWebListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            match self.inner.accept().await {
                Ok((stream, addr)) => match self.acceptor.accept(stream).await {
                    Ok(tls) => return (tls, addr),
                    Err(_) => continue,
                },
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        self.inner.local_addr()
    }
}

pub enum WebListener {
    Plain(TcpListener),
    Tls(TlsWebListener),
}

fn build_web_tls(cert: &WebCertConfig) -> Result<Arc<ServerConfig>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let loaded = if let Some(subject) = &cert.subject {
        smtp4dev_core::certstore::load_store(
            None,
            Some(subject),
            cert.store.as_deref().unwrap_or("My"),
            cert.location.as_deref().unwrap_or("CurrentUser"),
        )
        .with_context(|| format!("Loading certificate with subject '{subject}' from certificate store"))?
    } else if let Some(path) = &cert.path {
        let cert_bytes = std::fs::read(path).with_context(|| format!("Reading certificate file '{path}'"))?;
        if let Some(key_path) = &cert.key_path {
            let key_bytes = std::fs::read(key_path).with_context(|| format!("Reading certificate key file '{key_path}'"))?;
            if cert_bytes.starts_with(b"-----BEGIN") {
                smtp4dev_core::certstore::load_pem(&cert_bytes, Some(&key_bytes))?
            } else {
                let key = rustls_pemfile::private_key(&mut std::io::Cursor::new(&key_bytes))?
                    .ok_or_else(|| anyhow!("Certificate key file '{key_path}' contains no private key"))?;
                smtp4dev_core::certstore::LoadedCertificate {
                    certs: vec![rustls::pki_types::CertificateDer::from(cert_bytes)],
                    key,
                }
            }
        } else if cert_bytes.starts_with(b"-----BEGIN") {
            smtp4dev_core::certstore::load_pem(&cert_bytes, None)
                .with_context(|| format!("Loading PEM certificate '{path}' (configure KeyPath if the key is in a separate file)"))?
        } else if x509_parser::parse_x509_certificate(&cert_bytes).is_ok() {
            bail!("The certificate file '{path}' does not contain a private key. Specify KeyPath with the PEM private key, or use a PFX/PKCS#12 file.");
        } else {
            smtp4dev_core::certstore::load_pfx(&cert_bytes, &cert.password)
                .with_context(|| format!("Loading certificate '{path}'"))?
        }
    } else {
        bail!("Unable to configure HTTPS endpoint. No server certificate was specified, and the default developer certificate could not be found or is out of date. To generate a developer certificate run 'dotnet dev-certs https'. To trust the certificate (Windows and macOS only) run 'dotnet dev-certs https --trust'.");
    };
    let mut config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(loaded.certs, loaded.key)
        .context("Building HTTPS server configuration")?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

pub async fn bind_web_spec(spec: &WebListenerSpec) -> Result<(WebListener, String)> {
    let url = spec.url.trim();
    let lower = url.to_ascii_lowercase();
    let (is_https, rest) = if let Some(r) = lower.strip_prefix("http://") {
        (false, r.to_string())
    } else if let Some(r) = lower.strip_prefix("https://") {
        (true, r.to_string())
    } else {
        bail!("Unsupported web URL scheme: {url}");
    };
    let default_port = if is_https { 443 } else { 80 };
    let (host, port) = if rest.starts_with('[') {
        let end = rest.find(']').ok_or_else(|| anyhow!("Invalid URL: {url}"))?;
        let host = rest[1..end].to_string();
        let after = &rest[end + 1..];
        let port = after.strip_prefix(':').map(|p| p.parse::<u16>().unwrap_or(default_port)).unwrap_or(default_port);
        (host, port)
    } else if let Some((h, p)) = rest.rsplit_once(':') {
        (h.to_string(), p.parse::<u16>().map_err(|_| anyhow!("Invalid port in URL: {url}"))?)
    } else {
        (rest, default_port)
    };
    let (ip, dual) = match host.as_str() {
        "*" | "+" | "0.0.0.0" => (IpAddr::V4(Ipv4Addr::UNSPECIFIED), false),
        "" => (IpAddr::V6(Ipv6Addr::UNSPECIFIED), true),
        "localhost" | "127.0.0.1" => (IpAddr::V4(Ipv4Addr::LOCALHOST), false),
        "::" => (IpAddr::V6(Ipv6Addr::UNSPECIFIED), true),
        "::1" => (IpAddr::V6(Ipv6Addr::LOCALHOST), true),
        h => (h.parse::<IpAddr>().map_err(|_| anyhow!("Invalid host in URL: {url}"))?, false),
    };
    let tls = if is_https {
        let cert = spec.cert.as_ref().ok_or_else(|| anyhow!("Unable to configure HTTPS endpoint for '{url}'. No server certificate was specified."))?;
        Some(TlsAcceptor::from(build_web_tls(cert)?))
    } else {
        None
    };
    let domain = match ip { IpAddr::V4(_) => Domain::IPV4, IpAddr::V6(_) => Domain::IPV6 };
    let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    if ip.is_ipv6() { socket.set_only_v6(!dual)?; }
    socket.set_reuse_address(true)?;
    socket.bind(&SocketAddr::new(ip, port).into())?;
    socket.listen(512)?;
    socket.set_nonblocking(true)?;
    let listener = TcpListener::from_std(socket.into())?;
    let bound_addr = listener.local_addr()?;
    let actual_port = bound_addr.port();
    let display_host = if host == "localhost" { "localhost" } else if ip == IpAddr::V4(Ipv4Addr::UNSPECIFIED) || ip == IpAddr::V6(Ipv6Addr::UNSPECIFIED) { if ip.is_ipv6() { "localhost" } else { "0.0.0.0" } } else { host.as_str() };
    let scheme = if is_https { "https" } else { "http" };
    let url_out = format!("{scheme}://{display_host}:{actual_port}");
    let web_listener = match tls {
        Some(acceptor) => WebListener::Tls(TlsWebListener { inner: listener, acceptor }),
        None => WebListener::Plain(listener),
    };
    let _ = bound_addr;
    Ok((web_listener, url_out))
}

pub async fn bind_web_url(url: &str) -> Result<(TcpListener, SocketAddr, String)> {
    let (listener, url_out) = bind_web_spec(&WebListenerSpec { url: url.to_string(), cert: None }).await?;
    match listener {
        WebListener::Plain(l) => {
            let addr = l.local_addr()?;
            Ok((l, addr, url_out))
        }
        WebListener::Tls(_) => unreachable!(),
    }
}

pub async fn stop_app(mut app: RunningApp) {
    let _ = app.web_shutdown.send(true);
    let _ = app.web_handle.await;
    app.state.stop_servers().await;
}
