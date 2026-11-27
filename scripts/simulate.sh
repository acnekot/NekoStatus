#!/usr/bin/env bash
# Simulate the three agents with curl.
#
#   scripts/simulate.sh <scenario> [--loop]
#
# Scenarios:
#   coding     Mac in VS Code, phone face down
#   phone      Mac idle 2 min, phone scrolling 小红书 (phone becomes primary)
#   music      everything locked, phone playing music on headphones
#   video      Linux desktop playing a YouTube tab, nobody touching it
#   game       Linux desktop playing ELDEN RING
#   private    Mac in 1Password (sent as the private placeholder)
#   call       phone in a call
#   sleep      everything dark, phone charging
#   stealth    turn stealth on      | focus   turn focus on
#   custom     custom text          | auto    clear the override
#   poke       poke as a visitor
#   all        walk through every scenario, 12 s apart (shows hysteresis)
#
# --loop re-sends the scenario every 30 s (keeps devices online).
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck disable=SC1091
source .dev/tokens.env
URL=${NEKO_URL:-http://127.0.0.1:8787}

now() { python3 -c 'import time; print(int(time.time()*1000))'; }

hb() { # hb <token> <json>
  curl -fsS -X POST "$URL/api/v1/heartbeat" \
    -H "Authorization: Bearer $1" -H 'Content-Type: application/json' \
    -d "$2" | python3 -c 'import json,sys; d=json.load(sys.stdin); print("  ack", d["device_id"], "primary:", d["primary_device"], "manual:", (d.get("manual") or {}).get("mode"))'
}

override() { # override <json>
  curl -fsS -X POST "$URL/api/v1/override" \
    -H "Authorization: Bearer $ADMIN" -H 'Content-Type: application/json' \
    -d "$1" | python3 -c 'import json,sys; d=json.load(sys.stdin); print("  now:", d["activity"]["emoji"], d["activity"]["label"])'
}

mac()   { hb "$TOKEN_MAC"   "{\"platform\":\"macos\",\"sent_at\":$(now),\"device_name\":\"MacBook Pro\",$1}"; }
linux() { hb "$TOKEN_LINUX" "{\"platform\":\"linux\",\"sent_at\":$(now),\"device_name\":\"Arch Desktop\",$1}"; }
phone() { hb "$TOKEN_PHONE" "{\"platform\":\"android\",\"sent_at\":$(now),\"device_name\":\"Pixel 9\",$1}"; }

SONG='"media":{"title":"夜に駆ける","artist":"YOASOBI","source":"Spotify","playing":true,"position_ms":42000,"duration_ms":261000}'
BAT_PHONE='"battery":{"percent":64,"charging":false,"temperature_c":31.5}'

scenario() {
  echo "▶ $1"
  case "$1" in
    coding)
      mac '"foreground":{"app_id":"com.microsoft.VSCode","app_name":"VS Code","title":"engine.rs — nekostatus"},"idle_secs":2,"battery":{"percent":82,"charging":true,"watts":35.2},"audio":{"output":"headphones"},'"$SONG"
      phone '"screen":"off","network":"home",'"$BAT_PHONE" ;;
    phone)
      mac '"foreground":{"app_id":"com.microsoft.VSCode","app_name":"VS Code"},"idle_secs":120'
      phone '"foreground":{"app_id":"com.xingin.xhs","app_name":"小红书"},"screen":"on","idle_secs":1,"network":"home",'"$BAT_PHONE" ;;
    music)
      mac '"screen":"locked","idle_secs":900'
      phone '"screen":"off","audio":{"output":"bluetooth"},"network":"away",'"$SONG"','"$BAT_PHONE" ;;
    video)
      linux '"foreground":{"app_id":"firefox","app_name":"Firefox","title":"Lofi Girl - YouTube"},"idle_secs":600,"load_avg":0.8'
      mac '"screen":"locked","idle_secs":900'
      phone '"screen":"off",'"$BAT_PHONE" ;;
    game)
      linux '"foreground":{"app_id":"steam_app_1245620","app_name":"ELDEN RING"},"idle_secs":0,"load_avg":5.2' ;;
    private)
      mac '"foreground":{"app_id":"private","app_name":"私事","category":"private","private":true},"idle_secs":1' ;;
    call)
      phone '"screen":"off","audio":{"output":"speaker","in_call":true},'"$BAT_PHONE" ;;
    sleep)
      mac '"screen":"locked","idle_secs":3600'
      linux '"screen":"off","idle_secs":3600'
      phone '"screen":"off","network":"home","battery":{"percent":40,"charging":true,"watts":18.0}' ;;
    stealth) override '{"mode":"stealth"}' ;;
    focus)   override '{"mode":"focus","text":"赶 deadline 中，晚点回"}' ;;
    custom)  override '{"mode":"custom","text":"在猫咖撸猫","emoji":"🐈","duration_secs":3600}' ;;
    auto)    override '{"mode":"auto"}' ;;
    poke)
      curl -sS -X POST "$URL/api/v1/poke" -H 'Content-Type: application/json' -d '{"from":"curl"}'; echo ;;
    all)
      for s in coding phone music video game private call sleep custom stealth auto coding; do
        scenario "$s"; sleep 12
      done ;;
    *) echo "unknown scenario: $1" >&2; exit 2 ;;
  esac
}

s=${1:-coding}
if [[ "${2:-}" == "--loop" ]]; then
  while true; do scenario "$s"; sleep 30; done
else
  scenario "$s"
fi
