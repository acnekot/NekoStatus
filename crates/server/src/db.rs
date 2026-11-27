//! SQLite persistence (WAL mode). Runtime-checked queries only, so building
//! never needs a live database.

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use nekostatus_protocol::{
    ActivityKind, AppCategory, AppUsage, DeviceSnapshot, DeviceState, Platform, UnixMillis,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::Row;
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
};

pub type Db = SqlitePool;

pub async fn connect(path: &Path) -> anyhow::Result<Db> {
    let memory = path.as_os_str() == ":memory:";
    let opts = if memory {
        SqliteConnectOptions::from_str("sqlite::memory:")?
    } else {
        SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
    }
    .journal_mode(SqliteJournalMode::Wal)
    .synchronous(SqliteSynchronous::Normal)
    .busy_timeout(Duration::from_secs(5))
    .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        // Every in-memory connection is its own database.
        .max_connections(if memory { 1 } else { 4 })
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

/// `Platform::Macos` → `"macos"` (any unit enum with snake_case serde).
pub fn enum_str<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

pub fn parse_enum<T: DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(s.to_owned())).ok()
}

// ---------- devices ----------------------------------------------------------

#[derive(Debug, Clone)]
pub struct DeviceRow {
    pub id: String,
    pub name: String,
    pub platform: Platform,
    pub token_hash: String,
    pub created_at: UnixMillis,
    pub last_seen: UnixMillis,
    pub state: DeviceState,
}

impl DeviceRow {
    pub fn snapshot(&self) -> DeviceSnapshot {
        DeviceSnapshot {
            id: self.id.clone(),
            name: self.name.clone(),
            platform: self.platform,
            last_seen: self.last_seen,
            online: false,
            primary: false,
            state: self.state.clone(),
        }
    }
}

pub async fn insert_device(
    db: &Db,
    id: &str,
    name: &str,
    platform: Platform,
    token_hash: &str,
    now: UnixMillis,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO devices (id, name, platform, token_hash, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(name)
    .bind(enum_str(&platform))
    .bind(token_hash)
    .bind(now)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn list_devices(db: &Db) -> sqlx::Result<Vec<DeviceRow>> {
    let rows = sqlx::query(
        "SELECT id, name, platform, token_hash, created_at, last_seen, state_json FROM devices ORDER BY created_at",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| DeviceRow {
            id: r.get("id"),
            name: r.get("name"),
            platform: parse_enum(r.get::<&str, _>("platform")).unwrap_or(Platform::Other),
            token_hash: r.get("token_hash"),
            created_at: r.get("created_at"),
            last_seen: r.get("last_seen"),
            state: r
                .get::<Option<&str>, _>("state_json")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default(),
        })
        .collect())
}

pub async fn delete_device(db: &Db, id: &str) -> sqlx::Result<bool> {
    let r = sqlx::query("DELETE FROM devices WHERE id = ?")
        .bind(id)
        .execute(db)
        .await?;
    Ok(r.rows_affected() > 0)
}

pub async fn set_token_hash(db: &Db, id: &str, token_hash: &str) -> sqlx::Result<bool> {
    let r = sqlx::query("UPDATE devices SET token_hash = ? WHERE id = ?")
        .bind(token_hash)
        .bind(id)
        .execute(db)
        .await?;
    Ok(r.rows_affected() > 0)
}

pub async fn save_device_state(db: &Db, d: &DeviceSnapshot) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE devices SET name = ?, platform = ?, last_seen = ?, state_json = ? WHERE id = ?",
    )
    .bind(&d.name)
    .bind(enum_str(&d.platform))
    .bind(d.last_seen)
    .bind(serde_json::to_string(&d.state).unwrap_or_default())
    .bind(&d.id)
    .execute(db)
    .await?;
    Ok(())
}

// ---------- kv ---------------------------------------------------------------

pub async fn kv_get<T: DeserializeOwned>(db: &Db, key: &str) -> sqlx::Result<Option<T>> {
    let v: Option<String> = sqlx::query_scalar("SELECT value FROM kv WHERE key = ?")
        .bind(key)
        .fetch_optional(db)
        .await?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()))
}

pub async fn kv_set<T: Serialize>(db: &Db, key: &str, value: &T) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO kv (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(serde_json::to_string(value).unwrap_or_default())
        .execute(db)
        .await?;
    Ok(())
}

pub async fn kv_delete(db: &Db, key: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM kv WHERE key = ?")
        .bind(key)
        .execute(db)
        .await?;
    Ok(())
}

// ---------- status log ---------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub kind: ActivityKind,
    pub label: String,
    pub emoji: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    pub at: UnixMillis,
    pub public: LogEntry,
    pub real: LogEntry,
}

pub async fn insert_log(db: &Db, row: &LogRow) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO status_log (at, pub_kind, pub_label, pub_emoji, pub_detail, real_kind, real_label, real_emoji, real_detail)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(row.at)
    .bind(enum_str(&row.public.kind))
    .bind(&row.public.label)
    .bind(&row.public.emoji)
    .bind(&row.public.detail)
    .bind(enum_str(&row.real.kind))
    .bind(&row.real.label)
    .bind(&row.real.emoji)
    .bind(&row.real.detail)
    .execute(db)
    .await?;
    Ok(())
}

fn log_from_row(r: &sqlx::sqlite::SqliteRow) -> LogRow {
    let entry = |p: &str| LogEntry {
        kind: parse_enum(r.get::<&str, _>(format!("{p}_kind").as_str()))
            .unwrap_or(ActivityKind::Offline),
        label: r.get(format!("{p}_label").as_str()),
        emoji: r.get(format!("{p}_emoji").as_str()),
        detail: r.get(format!("{p}_detail").as_str()),
    };
    LogRow {
        at: r.get("at"),
        public: entry("pub"),
        real: entry("real"),
    }
}

/// The row in effect at `from` plus every row in `[from, to)`.
pub async fn log_range(db: &Db, from: UnixMillis, to: UnixMillis) -> sqlx::Result<Vec<LogRow>> {
    let rows = sqlx::query(
        "SELECT * FROM (SELECT * FROM status_log WHERE at <= ? ORDER BY at DESC, id DESC LIMIT 1)
         UNION ALL
         SELECT * FROM status_log WHERE at > ? AND at < ?
         ORDER BY at, id",
    )
    .bind(from)
    .bind(from)
    .bind(to)
    .fetch_all(db)
    .await?;
    Ok(rows.iter().map(log_from_row).collect())
}

pub async fn last_log(db: &Db) -> sqlx::Result<Option<LogRow>> {
    let r = sqlx::query("SELECT * FROM status_log ORDER BY at DESC, id DESC LIMIT 1")
        .fetch_optional(db)
        .await?;
    Ok(r.as_ref().map(log_from_row))
}

// ---------- app usage ----------------------------------------------------------

pub async fn add_usage(
    db: &Db,
    day: &str,
    app: &str,
    category: AppCategory,
    seconds: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO app_usage (day, app, category, seconds) VALUES (?, ?, ?, ?)
         ON CONFLICT(day, app) DO UPDATE SET seconds = seconds + excluded.seconds, category = excluded.category",
    )
    .bind(day)
    .bind(app)
    .bind(enum_str(&category))
    .bind(seconds)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn top_apps(db: &Db, day: &str, limit: i64) -> sqlx::Result<Vec<AppUsage>> {
    let rows = sqlx::query(
        "SELECT app, category, seconds FROM app_usage WHERE day = ? ORDER BY seconds DESC LIMIT ?",
    )
    .bind(day)
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| AppUsage {
            app: r.get("app"),
            category: parse_enum(r.get::<&str, _>("category")).unwrap_or(AppCategory::Other),
            seconds: r.get("seconds"),
        })
        .collect())
}
