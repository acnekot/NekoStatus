#!/system/bin/sh
# Magisk 28+ / KernelSU "Action" button: toggle one-tap stealth.
MODDIR=${0%/*}
BIN="$MODDIR/system/bin/nekostatus-agent"
if "$BIN" status --json 2>/dev/null | grep -q '"mode": "stealth"'; then
  "$BIN" stealth off && echo "已关闭隐身"
else
  "$BIN" stealth on && echo "已开启隐身：访客看到的是离线"
fi
