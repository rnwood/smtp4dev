//! Native Windows Service host for `smtp4dev --service`.
//!
//! Upstream registers the executable with `sc.exe create Smtp4dev binPath= "... --service"`.
//! The process must connect to the Service Control Manager and report
//! Running/Stopped status, otherwise Windows terminates a started service with
//! error 1053. This module implements the SCM dispatcher and runs the normal
//! async smtp4dev host until the Stop/Shutdown control is received.
use anyhow::Result;
use std::ffi::OsString;
use std::sync::mpsc;
use std::time::Duration;
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
    ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

use crate::{start_app, stop_app, StartArgs};

const SERVICE_NAME: &str = "Smtp4dev";

define_windows_service!(ffi_service_main, smtp4dev_service_main);

fn smtp4dev_service_main(arguments: Vec<OsString>) {
    let mut args: Vec<String> = arguments
        .into_iter()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    if !args.iter().any(|a| a.eq_ignore_ascii_case("--service")) {
        args.push("--service".into());
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("[FTL] Failed to create service runtime: {e}");
            return;
        }
    };
    if let Err(e) = runtime.block_on(run_service(args)) {
        eprintln!("[ERR] Windows service host failed: {e}");
    }
}

pub fn run_service_dispatcher() -> Result<()> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|e| anyhow::anyhow!("Windows service dispatcher failed: {e}"))
}

async fn run_service(args: Vec<String>) -> Result<()> {
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let stop_tx = std::sync::Mutex::new(stop_tx);
    let event_handler = move |control_event| -> ServiceControlHandlerResult {
        match control_event {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                if let Ok(tx) = stop_tx.lock() {
                    let _ = tx.send(());
                }
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    };

    let status_handle = service_control_handler::register(SERVICE_NAME, event_handler)?;
    let running_status = ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: Some(std::process::id()),
    };
    status_handle.set_service_status(running_status.clone())?;

    let result = run_host_until_stop(args, stop_rx).await;
    let exit_code = if result.is_ok() {
        ServiceExitCode::Win32(0)
    } else {
        ServiceExitCode::ServiceSpecific(1)
    };
    let _ = status_handle.set_service_status(ServiceStatus {
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code,
        ..running_status
    });
    result
}

async fn run_host_until_stop(args: Vec<String>, stop_rx: mpsc::Receiver<()>) -> Result<()> {
    let app = start_app(StartArgs {
        is_desktop: false,
        fixed_urls: None,
        args,
    })
    .await?;

    // Wait for the Service Control Manager Stop/Shutdown event without
    // blocking the async executor thread that runs smtp4dev's tasks.
    let wait_result = tokio::task::spawn_blocking(move || stop_rx.recv()).await;
    let _ = wait_result;
    stop_app(app).await;
    Ok(())
}
