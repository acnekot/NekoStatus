//! Shared entry points for the `nekostatus-agent` / `nekostatus-agentw` bins.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use nekostatus_agent_core::{AgentConfig, paths};
use tracing_subscriber::EnvFilter;

/// The collector for the platform this binary was built for.
#[cfg(windows)]
pub fn collector() -> anyhow::Result<nekostatus_collector_windows::WindowsCollector> {
    Ok(nekostatus_collector_windows::WindowsCollector::new())
}

#[cfg(target_os = "android")]
pub fn collector() -> anyhow::Result<nekostatus_collector_android::AndroidCollector> {
    Ok(nekostatus_collector_android::AndroidCollector::new())
}

/// Placeholder until the macOS / Linux collectors land (Phase 3/4).
#[cfg(not(any(windows, target_os = "android")))]
pub fn collector() -> anyhow::Result<Unsupported> {
    bail!("no collector for this platform yet (macOS: Phase 3, Linux: Phase 4)")
}

#[cfg(not(any(windows, target_os = "android")))]
pub struct Unsupported;

#[cfg(not(any(windows, target_os = "android")))]
impl nekostatus_agent_core::Collector for Unsupported {
    fn platform(&self) -> nekostatus_protocol::Platform {
        nekostatus_protocol::Platform::Other
    }
    fn device_name(&self) -> String {
        String::new()
    }
    fn start(&mut self, _: nekostatus_agent_core::SignalSender) -> anyhow::Result<()> {
        Ok(())
    }
    fn sample(&mut self) -> nekostatus_agent_core::RawSnapshot {
        Default::default()
    }
}

/// Platform self-check output (`nekostatus-agent diag`).
#[cfg(target_os = "android")]
pub fn diagnose() -> anyhow::Result<String> {
    Ok(nekostatus_collector_android::diagnose())
}

#[cfg(not(target_os = "android"))]
pub fn diagnose() -> anyhow::Result<String> {
    bail!("diag is only implemented for Android so far; try `nekostatus-agent preview`")
}

pub fn config_path(explicit: Option<PathBuf>) -> PathBuf {
    explicit.unwrap_or_else(paths::config_file)
}

pub fn load_config(path: &Path) -> anyhow::Result<AgentConfig> {
    if !path.exists() {
        bail!(
            "no config at {} — run `nekostatus-agent init --server <url> --token <token>` first",
            path.display()
        );
    }
    AgentConfig::load(path)
}

/// Logging to stderr, or to a size-capped file (no console on Windows autostart).
pub fn init_logging(to_file: Option<&Path>) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,reqwest=warn,hyper=warn"));
    match to_file {
        Some(p) => {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::metadata(p).is_ok_and(|m| m.len() > 4 * 1024 * 1024) {
                let _ = std::fs::rename(p, p.with_extension("log.old"));
            }
            match std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
            {
                Ok(f) => tracing_subscriber::fmt()
                    .with_env_filter(filter)
                    .with_ansi(false)
                    .with_writer(std::sync::Mutex::new(f))
                    .init(),
                Err(_) => tracing_subscriber::fmt().with_env_filter(filter).init(),
            }
        }
        None => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .init(),
    }
}

/// Run the daemon in the foreground.
pub fn run_daemon(config: Option<PathBuf>, log_file: Option<PathBuf>) -> anyhow::Result<()> {
    init_logging(log_file.as_deref());
    let path = config_path(config);
    let cfg = load_config(&path)?;
    let collector = collector()?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()?
        .block_on(nekostatus_agent_core::run(cfg, collector))
}

const TEMPLATE: &str = include_str!("../../../config/agent.example.toml");

/// Write a starter config (refuses to overwrite).
pub fn write_initial_config(
    path: &Path,
    server: &str,
    token: &str,
    name: Option<&str>,
) -> anyhow::Result<()> {
    if path.exists() {
        bail!("{} already exists — edit it instead", path.display());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let mut body = TEMPLATE
        .replace(
            "server = \"https://status.example.com\"",
            &format!("server = {server:?}"),
        )
        .replace("token = \"nekodev_xxx\"", &format!("token = {token:?}"));
    if let Some(n) = name {
        body = body.replace(
            "# device_name = \"My Device\"",
            &format!("device_name = {n:?}"),
        );
    }
    AgentConfig::parse(&body)?.validate()?;
    let mut f = std::fs::File::create(path)?;
    f.write_all(body.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_is_valid_and_init_fills_it() {
        AgentConfig::parse(TEMPLATE).unwrap();
        let dir = std::env::temp_dir().join(format!("neko-init-{}", std::process::id()));
        let p = dir.join("agent.toml");
        write_initial_config(&p, "https://s.example.com", "nekodev_abc", Some("Pixel 9")).unwrap();
        let c = AgentConfig::load(&p).unwrap();
        assert_eq!(c.server, "https://s.example.com");
        assert_eq!(c.token, "nekodev_abc");
        assert_eq!(c.device_name.as_deref(), Some("Pixel 9"));
        assert!(
            write_initial_config(&p, "https://x", "t", None).is_err(),
            "no overwrite"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
