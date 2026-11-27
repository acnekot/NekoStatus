#!/usr/bin/env bash
# Run the server against the .dev/ environment created by dev-setup.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -f .dev/nekostatus.toml ]] || scripts/dev-setup.sh
exec cargo run -q -p nekostatus-server -- --config .dev/nekostatus.toml serve
