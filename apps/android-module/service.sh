#!/system/bin/sh
# Late-start service: wait for boot, then supervise the agent.
MODDIR=${0%/*}
DATA=/data/adb/nekostatus
BIN="$MODDIR/system/bin/nekostatus-agent"

until [ "$(getprop sys.boot_completed)" = "1" ]; do
  sleep 5
done
sleep 10

mkdir -p "$DATA"
[ -f "$DATA/agent.toml" ] || cp "$MODDIR/agent.example.toml" "$DATA/agent.toml"

echo $$ > "$DATA/supervisor.pid"
fails=0
while true; do
  # Magisk/KSU "disable" toggle, or a manual stop flag from the WebUI.
  if [ -f "$MODDIR/disable" ] || [ -f "$DATA/stopped" ]; then
    sleep 30
    continue
  fi
  start=$(date +%s)
  "$BIN" --config "$DATA/agent.toml" run --log-file "$DATA/agent.log"
  # Crash/backoff: quick exits (bad config, no network) back off up to 5 min.
  if [ $(( $(date +%s) - start )) -lt 60 ]; then
    fails=$((fails + 1))
  else
    fails=0
  fi
  delay=$((10 * fails))
  [ "$delay" -gt 300 ] && delay=300
  [ "$delay" -lt 5 ] && delay=5
  sleep "$delay"
done
