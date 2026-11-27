#!/usr/bin/env bash
# Tail the SSE stream. Pass "friend" for the ?key= view.
#   scripts/watch.sh [public|friend]
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck disable=SC1091
source .dev/tokens.env
URL=${NEKO_URL:-http://127.0.0.1:8787}
q=""
[[ "${1:-public}" == "friend" ]] && q="?key=$FRIEND"
curl -NsS "$URL/api/v1/stream$q" | while IFS= read -r line; do
  case "$line" in
    event:*) ev=${line#event: } ;;
    data:*)
      data=${line#data: }
      if [[ "$ev" == "state" ]]; then
        echo "$data" | python3 -c '
import json, sys
d = json.load(sys.stdin)["data"]
a = d["activity"]
print("[state] %-7s %s %s  primary=%s (%s)" % (d["presence"], a["emoji"], a["label"], d["primary_device"], d["primary_reason"]))'
      else
        echo "[$ev] $data"
      fi ;;
  esac
done
