<img src="assets/icon.svg" width="64" height="64" alt="">

# NEKOSTATUS

Self-hosted, multi-device personal live-presence system. Visitors open one
page and see which device I'm on, what I'm doing, what I'm listening to and
my Discord state — after on-device privacy redaction.

## Workspace layout

| Crate | Status | Purpose |
|---|---|---|
| `crates/protocol` | ✅ Phase 0 | Shared DTOs (`Heartbeat`, `DeviceSnapshot`, `InferredView`, `SseEvent`, `ManualOverride`) + `redact_for_public()` |
| `crates/privacy` | ✅ Phase 0 | On-device, TOML-driven, default-deny redaction engine (`config/privacy.example.toml`) |
| `crates/inference` | ✅ Phase 0 | Pure arbitration + activity inference (offline, primary device, hysteresis, deep flow, overrides) |
| `crates/server` | ✅ Phase 1 | Axum + SQLite (WAL) + SSE + history + badge + embedded web, optional `discord-bot` feature |
| `apps/web` | ✅ Phase 2 | React 19 + Vite + Tailwind v4 Bento UI, `?key=` friend view, `?demo=1` |
| `crates/agent-core` | ✅ | Shared agent runtime: 2.5 s debounce, 45 s keepalive, backoff, local control socket/pipe, Discord RPC (incl. mirroring the phone) |
| `crates/agent-cli` | ✅ | `nekostatus-agent` daemon + CLI (`run / status / pause / stealth / focus / preview …`) |
| `crates/collector-windows` | ✅ | Foreground window, idle, lock, battery, SMTC media, Wi-Fi zone |
| `crates/collector-android` + `apps/android-module` | ✅ | Root, event-driven (logcat) collector; Magisk/KernelSU/APatch module with KernelSU WebUI |
| `apps/windows` | ✅ | Per-user installer (scheduled task at logon, no admin) |
| `crates/collector-macos`, `apps/desktop` (Tauri) | planned | |
| `crates/collector-linux` | planned | |

## Download

Grab the packages from [Releases](https://github.com/acnekot/NekoStatus/releases):

| File | What |
|---|---|
| `nekostatus-server-linux-{x86_64,aarch64}-*.tar.gz` | Server, static musl binary with the web UI embedded (+ `discord-bot`) |
| `nekostatus-windows-x64-*.zip` | Windows agent — unzip, double-click `install.cmd` |
| `nekostatus-magisk-arm64-*.zip` | Android root module — flash in Magisk / KernelSU / APatch, configure in the module WebUI |

### Register a device

```sh
nekostatus device add pc    --platform windows --name "Gaming PC"   # prints the token once
nekostatus device add phone --platform android --name "Pixel 9"
```

### Windows

Unzip, double-click `install.cmd`, paste server URL + token. Installs per user (no admin),
autostarts at logon via a scheduled task running the console-less `nekostatus-agentw.exe`.
Config `%APPDATA%\NekoStatus\agent.toml`, CLI `nekostatus-agent status | stealth on | preview`.

### Android (root)

Flash the module, then open its WebUI (KernelSU / APatch) to set server + token, or
`su -c nekostatus-agent init --server URL --token TOKEN`. Config `/data/adb/nekostatus/agent.toml`.
The Magisk *Action* button toggles stealth.

Power model: one blocking `logcat -b events` reader (`wm_*resume*`, `power_screen_state`) —
no polling; `dumpsys power / media_session / audio` and `cmd wifi status` run only when a
heartbeat is sent; with the screen off only `/sys/class/power_supply` is read for keepalives.

## Quick start (from source)

```sh
# 1. build the web UI (embedded into the server binary)
cd apps/web && npm install && npm run build && cd ../..

# 2. build & configure the server
cargo build --release -p nekostatus-server          # add --features discord-bot if wanted
cp config/server.example.toml nekostatus.toml        # edit tokens, profile, utc offset
./target/release/nekostatus device add mac --platform macos --name "MacBook Pro"   # prints the device token once
./target/release/nekostatus serve
```

Open `http://host:8787/` (public), `/?key=<friend key>` (friends), `/?demo=1` (fake data).

### Local playground

```sh
scripts/dev-setup.sh       # .dev/ config + db + 3 device tokens
scripts/dev-server.sh      # serve on 127.0.0.1:8787
scripts/simulate.sh all    # walk through coding / phone / music / game / sleep / stealth…
scripts/watch.sh friend    # tail the SSE stream
cd apps/web && npm run dev # hot-reload UI on :5173, proxies /api
```

## API

| Method | Path | Auth | Notes |
|---|---|---|---|
| POST | `/api/v1/heartbeat` | device Bearer token | flat `Heartbeat` JSON; returns primary device + active override |
| POST | `/api/v1/override` | admin or device token | `{"mode":"stealth\|focus\|custom\|auto","text","emoji","duration_secs"}` |
| GET | `/api/v1/state` | `?key=` optional | public or friend `InferredView` |
| GET | `/api/v1/stream` | `?key=` optional | SSE: `state`, `viewers`, `poke` |
| POST | `/api/v1/poke` | — | per-IP cooldown + global cap |
| GET | `/api/v1/history?date=YYYY-MM-DD` | `?key=` optional | merged slices, totals, top apps |
| GET | `/api/v1/profile` | — | name / bio / links / utc offset |
| GET | `/api/badge.svg` | — | shields-style status badge |

## Development

```sh
scripts/package.sh all       # dist/: server (zig, musl), windows (zig), android (cargo-ndk)
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
(cd apps/web && npm run typecheck)
```

## Key semantics

- **Offline**: no heartbeat for > 90 s.
- **Primary device**: active desktop (input ≤ 45 s) › active phone (screen on)
  › desktop passively playing video/media › any device playing audio › most
  recently seen.
- **Hysteresis**: a new activity must persist 10 s before it shows; same-kind
  changes (VS Code → terminal), going private and going offline are immediate.
- **Deep flow**: ≥ 45 min of continuous coding (gaps < 5 min tolerated).
- **Overrides**: stealth (public sees a genuine-looking offline state; friends
  with `?key=` see the truth), focus (DND, no pokes), custom text.
- **Privacy**: unlisted apps never send titles; password managers, banks,
  chat apps and incognito windows never send titles even when allow-listed;
  only your own `[[deny]]` rules turn an app into “处理私事中”; Wi-Fi
  SSIDs are mapped to `home / work / away` on-device and never sent.
