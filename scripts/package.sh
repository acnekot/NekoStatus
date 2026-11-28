#!/usr/bin/env bash
# Build release packages into dist/.
#
#   scripts/package.sh windows   # nekostatus-windows-x64-<ver>.zip
#   scripts/package.sh android   # nekostatus-magisk-arm64-<ver>.zip
#   scripts/package.sh server    # nekostatus-server-linux-{x86_64,aarch64}-<ver>.tar.gz
#   scripts/package.sh all
#
# Cross toolchains:
#   windows  native on Windows (msvc), else cargo-zigbuild + zig (x86_64-pc-windows-gnu)
#   android  cargo-ndk + $ANDROID_NDK_HOME (aarch64-linux-android, Bionic)
#   server   native on Linux, else cargo-zigbuild (musl, static)
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="v$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
DIST=dist
mkdir -p "$DIST"
log() { printf '\033[35m==>\033[0m %s\n' "$*"; }

zipdir() { # zipdir <dir> <out.zip>
  (cd "$1" && rm -f "$2" && zip -qr -X "$2" .)
}

package_windows() {
  local target exe_dir
  if [[ "${OS:-}" == "Windows_NT" ]]; then
    target=x86_64-pc-windows-msvc
    cargo build --release -p nekostatus-agent-cli --target "$target"
  else
    target=x86_64-pc-windows-gnu
    cargo zigbuild --release -p nekostatus-agent-cli --target "$target"
  fi
  exe_dir="target/$target/release"
  local stage="$DIST/stage-windows"
  rm -rf "$stage" && mkdir -p "$stage"
  cp "$exe_dir/nekostatus-agent.exe" "$exe_dir/nekostatus-agentw.exe" "$stage/"
  cp apps/windows/install.ps1 apps/windows/uninstall.ps1 apps/windows/install.cmd apps/windows/README.txt "$stage/"
  cp config/agent.example.toml "$stage/agent.example.toml"
  local out="$PWD/$DIST/nekostatus-windows-x64-$VERSION.zip"
  zipdir "$stage" "$out"
  rm -rf "$stage"
  log "built $out"
}

package_android() {
  : "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to an Android NDK}"
  cargo ndk -t arm64-v8a --platform 26 build --release -p nekostatus-agent-cli --bin nekostatus-agent
  local stage="$DIST/stage-android"
  rm -rf "$stage" && mkdir -p "$stage/system/bin"
  cp -R apps/android-module/. "$stage/"
  rm -f "$stage/update.json" "$stage/changelog.md"
  cp target/aarch64-linux-android/release/nekostatus-agent "$stage/system/bin/"
  cp config/agent.example.toml "$stage/agent.example.toml"
  sed -i.bak "s/^version=.*/version=$VERSION/" "$stage/module.prop" && rm -f "$stage/module.prop.bak"
  chmod 755 "$stage/system/bin/nekostatus-agent" "$stage"/*.sh "$stage/META-INF/com/google/android/update-binary"
  local out="$PWD/$DIST/nekostatus-magisk-arm64-$VERSION.zip"
  zipdir "$stage" "$out"
  rm -rf "$stage"
  log "built $out"
}

build_web() {
  (cd apps/web && { [[ -d node_modules ]] || npm ci --no-fund --no-audit; } && npm run build)
}

package_server() {
  build_web
  for arch in x86_64 aarch64; do
    local target="$arch-unknown-linux-musl"
    if [[ "$(uname -s)" == "Linux" && "$(uname -m)" == "$arch" ]] && ! command -v cargo-zigbuild >/dev/null; then
      cargo build --release -p nekostatus-server --features discord-bot --target "$target"
    else
      cargo zigbuild --release -p nekostatus-server --features discord-bot --target "$target"
    fi
    local stage="$DIST/stage-server-$arch"
    rm -rf "$stage" && mkdir -p "$stage"
    cp "target/$target/release/nekostatus" "$stage/"
    cp config/server.example.toml "$stage/nekostatus.example.toml"
    local out="$DIST/nekostatus-server-linux-$arch-$VERSION.tar.gz"
    tar -C "$stage" -czf "$out" .
    rm -rf "$stage"
    log "built $out"
  done
}

case "${1:-all}" in
  windows) package_windows ;;
  android) package_android ;;
  server) package_server ;;
  all) package_server; package_windows; package_android ;;
  *) echo "usage: $0 windows|android|server|all" >&2; exit 2 ;;
esac
(cd "$DIST" && shasum -a 256 nekostatus-* > SHA256SUMS 2>/dev/null || sha256sum nekostatus-* > SHA256SUMS)
