# shellcheck shell=sh
# Runs during installation (Magisk / KernelSU / APatch).
SKIPUNZIP=0
DATA=/data/adb/nekostatus

ui_print "- NEKOSTATUS Agent"
if [ "$ARCH" != "arm64" ]; then
  abort "! 仅支持 arm64 设备 (当前: $ARCH)"
fi

set_perm_recursive "$MODPATH" 0 0 0755 0644
set_perm "$MODPATH/system/bin/nekostatus-agent" 0 0 0755
set_perm "$MODPATH/service.sh" 0 0 0755
set_perm "$MODPATH/action.sh" 0 0 0755

mkdir -p "$DATA"
chmod 700 "$DATA"
if [ ! -f "$DATA/agent.toml" ]; then
  cp "$MODPATH/agent.example.toml" "$DATA/agent.toml"
  chmod 600 "$DATA/agent.toml"
  ui_print "- 已创建 $DATA/agent.toml"
  ui_print "- 请在 KernelSU/APatch 的 WebUI 中填写服务器地址和设备 Token，"
  ui_print "  或执行: su -c nekostatus-agent init --server URL --token TOKEN"
else
  ui_print "- 保留已有配置 $DATA/agent.toml"
fi
