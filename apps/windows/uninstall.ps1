<#
  Remove the NEKOSTATUS Windows agent.  -Purge also deletes config and logs.
#>
param([switch]$Purge)
$ErrorActionPreference = "Continue"
$TaskName = "NekoStatus Agent"
$Dest = Join-Path $env:LOCALAPPDATA "NekoStatus"

Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false -ErrorAction SilentlyContinue
Get-Process nekostatus-agentw -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item (Join-Path ([Environment]::GetFolderPath("Startup")) "NekoStatus Agent.lnk") -ErrorAction SilentlyContinue

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
$newPath = (($userPath -split ";") | Where-Object { $_ -and $_ -ne $Dest }) -join ";"
[Environment]::SetEnvironmentVariable("Path", $newPath, "User")

Start-Sleep -Milliseconds 500
Remove-Item -Recurse -Force $Dest -ErrorAction SilentlyContinue
if ($Purge) {
  Remove-Item -Recurse -Force (Join-Path $env:APPDATA "NekoStatus") -ErrorAction SilentlyContinue
  Write-Host "已卸载并删除配置"
} else {
  Write-Host "已卸载（配置保留在 $env:APPDATA\NekoStatus，加 -Purge 一并删除）"
}
