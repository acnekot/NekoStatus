#!/system/bin/sh
# Keep the config on uninstall unless the user removes it; just stop the agent.
pkill -f "system/bin/nekostatus-agent" 2>/dev/null
rm -f /data/adb/nekostatus/agent.sock /data/adb/nekostatus/supervisor.pid
