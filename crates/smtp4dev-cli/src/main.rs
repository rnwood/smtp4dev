use smtp4dev_cli::{start_app, stop_app, StartArgs};
use std::env;

#[cfg(windows)]
mod windows_service;

fn handle_service_command(args: &[String]) -> Option<i32> {
    let install = args.iter().any(|a| a == "--install-service");
    let uninstall = args.iter().any(|a| a == "--uninstall-service");
    if !install && !uninstall { return None; }
    #[cfg(windows)]
    {
        let exe = env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "smtp4dev.exe".into());
        let status = if install {
            let created = std::process::Command::new("sc.exe")
                .args(["create", "Smtp4dev", "binPath=", &format!("\"{exe}\" --service"), "start=", "auto", "DisplayName=", "smtp4dev"])
                .status();
            if matches!(&created, Ok(s) if s.success()) {
                let _ = std::process::Command::new("sc.exe")
                    .args(["description", "Smtp4dev", "Fake SMTP email server for development and testing."])
                    .status();
            }
            created
        } else {
            std::process::Command::new("sc.exe").args(["delete", "Smtp4dev"]).status()
        };
        match status {
            Ok(s) if s.success() => {
                if install { println!("Service 'Smtp4dev' installed successfully. Use 'sc.exe start Smtp4dev' or the Services manager to start it."); }
                else { println!("Service 'Smtp4dev' uninstalled successfully."); }
                return Some(0);
            }
            _ => { eprintln!("Failed to install/uninstall the Windows service."); return Some(1); }
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("Service installation is only supported on Windows.");
        Some(1)
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(code) = handle_service_command(&args) { std::process::exit(code); }
    #[cfg(windows)]
    if args.iter().any(|a| a.eq_ignore_ascii_case("--service")) && smtp4dev_cli::is_running_under_scm() {
        if let Err(e) = windows_service::run_service_dispatcher() {
            eprintln!("[ERR] {e}");
            std::process::exit(1);
        }
        return;
    }
    let deliver_stdout = args.iter().any(|a| a.to_ascii_lowercase().starts_with("--delivertostdout"));
    match start_app(StartArgs { is_desktop: false, fixed_urls: None, args: args.clone() }).await {
        Ok(app) => {
            let is_tui = { app.state.settings.read().await.tui };
            if is_tui {
                if let Err(e) = smtp4dev_cli::tui::run_tui(&app).await {
                    let log = smtp4dev_core::serverlog::ServerLog::new(500);
                    log.fatal_with_exception("Program", "A unhandled exception occurred.", &format!("{e}"));
                    std::process::exit(1);
                }
                app.state.log.info("Program", "Exiting");
            } else {
                let _ = tokio::signal::ctrl_c().await;
                println!("Application is shutting down...");
            }
            stop_app(app).await;
        }
        Err(e) => {
            let msg = e.to_string();
            if let Some(code) = msg.strip_prefix("__HANDLED__:") {
                if code == "1" { std::process::exit(1); }
                return;
            }
            if let Some(rest) = msg.strip_prefix("__HELP__:") {
                if deliver_stdout { eprintln!("{rest}"); } else { println!("{rest}"); }
                return;
            }
            if let Some(rest) = msg.strip_prefix("__CLI_ERROR__:") {
                eprintln!("{rest}");
                std::process::exit(1);
            }
            let log = smtp4dev_core::serverlog::ServerLog::new(500);
            if msg.contains("RelayOptions:") && msg.starts_with("System.InvalidOperationException:") {
                log.error_with_exception("Host", "Hosting failed to start", &msg);
            }
            log.fatal_with_exception("Program", "A unhandled exception occurred.", &msg);
            std::process::exit(1);
        }
    }
}
