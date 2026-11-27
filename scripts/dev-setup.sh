#!/usr/bin/env bash
# Create a throwaway dev environment in .dev/: config, database and three
# device tokens (mac / linux / phone) written to .dev/tokens.env.
#
#   scripts/dev-setup.sh          # once
#   scripts/dev-server.sh         # run the server
#   scripts/simulate.sh coding    # send heartbeats
#   scripts/watch.sh              # tail the SSE stream
set -euo pipefail
cd "$(dirname "$0")/.."

mkdir -p .dev
rm -f .dev/nekostatus.db .dev/nekostatus.db-*
cat > .dev/nekostatus.toml <<'EOF'
listen = "127.0.0.1:8787"
database = ".dev/nekostatus.db"
admin_token = "dev-admin"
friend_keys = ["dev-friend"]
cors_origins = ["http://localhost:5173"]

[profile]
name = "Neko"
bio = "写代码的猫 · 在线状态实验场"
links = [{ label = "GitHub", url = "https://github.com/" }]

[inference]
utc_offset_secs = 28800
EOF

cargo build -q -p nekostatus-server
BIN=target/debug/nekostatus
: > .dev/tokens.env
for spec in "mac:macos:MacBook Pro" "linux:linux:Arch Desktop" "phone:android:Pixel 9"; do
  IFS=: read -r id platform name <<<"$spec"
  token=$($BIN --config .dev/nekostatus.toml device add "$id" --platform "$platform" --name "$name" | tail -1)
  echo "TOKEN_$(echo "$id" | tr a-z A-Z)=$token" >> .dev/tokens.env
done
echo "ADMIN=dev-admin" >> .dev/tokens.env
echo "FRIEND=dev-friend" >> .dev/tokens.env
echo "dev environment ready:"
cat .dev/tokens.env
