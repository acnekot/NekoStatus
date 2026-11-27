//! Console-less daemon for Windows autostart (scheduled task at logon).
//! Logs go to `%APPDATA%\NekoStatus\agent.log`.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    let config = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let log = nekostatus_agent_core::paths::log_file();
    if let Err(e) = nekostatus_agent_cli::run_daemon(config, Some(log)) {
        tracing::error!("agent exited: {e:#}");
        std::process::exit(1);
    }
}
