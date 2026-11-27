use std::path::PathBuf;

use anyhow::bail;
use clap::{Parser, Subcommand};
use nekostatus_agent_cli::{
    collector, config_path, diagnose, load_config, run_daemon, write_initial_config,
};
use nekostatus_agent_core::control::{self, ControlRequest};
use nekostatus_agent_core::paths;
use nekostatus_protocol::OverrideMode;

#[derive(Parser)]
#[command(name = "nekostatus-agent", version, about = "NEKOSTATUS device agent")]
struct Cli {
    /// Config file (default: platform location, see `paths`).
    #[arg(short, long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the daemon in the foreground.
    Run {
        /// Write logs to this file instead of stderr.
        #[arg(long)]
        log_file: Option<PathBuf>,
    },
    /// Create a config file.
    Init {
        #[arg(long)]
        server: String,
        #[arg(long)]
        token: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// Show the running agent's state.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Stop reporting (this device goes offline).
    Pause,
    /// Resume reporting.
    Resume,
    /// Toggle one-tap stealth: `on` (default) or `off`.
    Stealth {
        #[arg(default_value = "on")]
        state: String,
    },
    /// Focus / do-not-disturb with optional text.
    Focus {
        text: Option<String>,
        /// Minutes until it reverts automatically.
        #[arg(long)]
        minutes: Option<u64>,
    },
    /// Custom status text.
    Custom {
        text: String,
        #[arg(long)]
        minutes: Option<u64>,
    },
    /// Clear any override (back to automatic).
    Auto,
    /// Sample once and print the sanitized heartbeat that would be sent.
    Preview,
    /// Print default paths.
    Paths,
    /// Self-check: which event sources and dumpsys fields work on this device.
    Diag,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Run { log_file } => run_daemon(cli.config, log_file),
        Cmd::Init {
            server,
            token,
            name,
        } => {
            let path = config_path(cli.config);
            write_initial_config(&path, &server, &token, name.as_deref())?;
            println!("wrote {}", path.display());
            Ok(())
        }
        Cmd::Preview => {
            let cfg = load_config(&config_path(cli.config))?;
            let hb = nekostatus_agent_core::preview(&cfg, collector()?)?;
            println!("{}", serde_json::to_string_pretty(&hb)?);
            Ok(())
        }
        Cmd::Diag => {
            print!("{}", diagnose()?);
            Ok(())
        }
        Cmd::Paths => {
            println!("config:  {}", config_path(cli.config).display());
            println!("log:     {}", paths::log_file().display());
            println!("control: {}", paths::control_endpoint(None));
            Ok(())
        }
        cmd => control_cmd(cli.config, cmd),
    }
}

fn control_cmd(config: Option<PathBuf>, cmd: Cmd) -> anyhow::Result<()> {
    let cfg = load_config(&config_path(config)).ok();
    let endpoint = paths::control_endpoint(cfg.as_ref());
    let ov = |mode, text, minutes: Option<u64>| ControlRequest::Override {
        mode,
        text,
        duration_secs: minutes.map(|m| m * 60),
    };
    let (req, json) = match cmd {
        Cmd::Status { json } => (ControlRequest::Status, json),
        Cmd::Pause => (ControlRequest::Pause, false),
        Cmd::Resume => (ControlRequest::Resume, false),
        Cmd::Stealth { state } => match state.as_str() {
            "on" => (ov(OverrideMode::Stealth, None, None), false),
            "off" => (ov(OverrideMode::Auto, None, None), false),
            other => bail!("expected on|off, got {other}"),
        },
        Cmd::Focus { text, minutes } => (ov(OverrideMode::Focus, text, minutes), false),
        Cmd::Custom { text, minutes } => (ov(OverrideMode::Custom, Some(text), minutes), false),
        Cmd::Auto => (ov(OverrideMode::Auto, None, None), false),
        _ => unreachable!("handled in main"),
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let resp = rt.block_on(control::request(&endpoint, &req))?;
    if json {
        println!("{}", serde_json::to_string_pretty(&resp)?);
        return Ok(());
    }
    if let Some(s) = resp.status {
        println!("agent     v{}  →  {}", s.version, s.server);
        println!(
            "device    {}",
            s.device_id.as_deref().unwrap_or("(not yet acknowledged)")
        );
        println!(
            "state     {}",
            if s.paused { "paused" } else { "reporting" }
        );
        println!("sent      {} heartbeats", s.sent);
        if let Some(e) = &s.last_error {
            println!("error     {e}");
        }
        println!("primary   {}", s.primary_device.as_deref().unwrap_or("-"));
        println!(
            "override  {}",
            s.manual
                .as_ref()
                .map_or("auto".into(), |m| format!("{:?}", m.mode).to_lowercase())
        );
        println!("discord   {}", s.discord);
        if let Some(fg) = s
            .last_heartbeat
            .as_ref()
            .and_then(|h| h.state.foreground.as_ref())
        {
            println!(
                "visitors  see app: {}{}",
                fg.app_name,
                fg.title
                    .as_ref()
                    .map(|t| format!(" — {t}"))
                    .unwrap_or_default()
            );
        }
    } else if let Some(m) = resp.message {
        println!("{m}");
    }
    if !resp.ok {
        std::process::exit(1);
    }
    Ok(())
}
