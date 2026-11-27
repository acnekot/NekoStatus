use std::path::PathBuf;

use anyhow::bail;
use clap::{Parser, Subcommand};
use nekostatus_protocol::Platform;
use nekostatus_server::{Config, auth, db, serve};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "nekostatus", version, about = "NEKOSTATUS presence server")]
struct Cli {
    /// Config file (TOML). Defaults to ./nekostatus.toml when present.
    #[arg(short, long, env = "NEKO_CONFIG", global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the HTTP server (default).
    Serve,
    /// Manage devices and their Bearer tokens.
    #[command(subcommand)]
    Device(DeviceCmd),
    /// Print a fresh random token (for admin_token / friend_keys).
    GenToken {
        #[arg(default_value = "neko")]
        prefix: String,
    },
}

#[derive(Subcommand)]
enum DeviceCmd {
    /// Register a device and print its token (shown once).
    Add {
        id: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value = "macos")]
        platform: String,
    },
    List,
    Remove {
        id: String,
    },
    /// Issue a new token, invalidating the old one.
    Rotate {
        id: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,tower_http=warn,sqlx=warn")),
        )
        .init();

    let cli = Cli::parse();
    let path = cli.config.or_else(|| {
        let p = PathBuf::from("nekostatus.toml");
        p.exists().then_some(p)
    });
    let config = Config::load(path.as_deref())?;

    match cli.cmd.unwrap_or(Cmd::Serve) {
        Cmd::Serve => {
            if config.admin_hash().is_none() {
                tracing::warn!(
                    "no admin_token configured; overrides only possible with a device token"
                );
            }
            serve(config).await
        }
        Cmd::GenToken { prefix } => {
            let t = auth::generate_token(&prefix);
            println!("token:  {t}\nsha256: {}", auth::sha256_hex(&t));
            Ok(())
        }
        Cmd::Device(cmd) => device(config, cmd).await,
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

async fn device(config: Config, cmd: DeviceCmd) -> anyhow::Result<()> {
    let pool = db::connect(&config.database).await?;
    let now = nekostatus_server::state::now_ms();
    match cmd {
        DeviceCmd::Add { id, name, platform } => {
            if !valid_id(&id) {
                bail!("device id must be 1-64 chars of [A-Za-z0-9_-]");
            }
            let Some(platform) = db::parse_enum::<Platform>(&platform) else {
                bail!("platform must be one of: macos, linux, windows, android, ios, other");
            };
            let token = auth::generate_token("nekodev");
            db::insert_device(
                &pool,
                &id,
                name.as_deref().unwrap_or(&id),
                platform,
                &auth::sha256_hex(&token),
                now,
            )
            .await?;
            println!("device '{id}' added.\ntoken (store it now, it is not shown again):\n{token}");
        }
        DeviceCmd::List => {
            let rows = db::list_devices(&pool).await?;
            if rows.is_empty() {
                println!("no devices");
            }
            for r in rows {
                let seen = if r.last_seen == 0 {
                    "never".to_owned()
                } else {
                    format!("{}s ago", (now - r.last_seen) / 1000)
                };
                println!(
                    "{:<16} {:<8} {:<24} last seen {seen}",
                    r.id,
                    db::enum_str(&r.platform),
                    r.name
                );
            }
        }
        DeviceCmd::Remove { id } => {
            if !db::delete_device(&pool, &id).await? {
                bail!("no such device: {id}");
            }
            println!("removed '{id}' (restart a running server to revoke immediately)");
        }
        DeviceCmd::Rotate { id } => {
            let token = auth::generate_token("nekodev");
            if !db::set_token_hash(&pool, &id, &auth::sha256_hex(&token)).await? {
                bail!("no such device: {id}");
            }
            println!(
                "new token for '{id}':\n{token}\n(restart a running server to invalidate the old token)"
            );
        }
    }
    Ok(())
}
