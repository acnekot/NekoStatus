<#
  NEKOSTATUS Windows agent installer (per-user, no admin rights needed).

    .\install.ps1                                   # interactive
    .\install.ps1 -Server https://s.example.com -Token nekodev_xxx -Name "Gaming PC"

  Installs to %LOCALAPPDATA%\NekoStatus, config at %APPDATA%\NekoStatus\agent.toml,
  autostarts at logon (Scheduled Task, falls back to the Startup folder).
#>
param(
  [string]$Server,
  [string]$Token,
  [string]$Name
)
$ErrorActionPreference = "Stop"
$TaskName = "NekoStatus Agent"
$Dest = Join-Path $env:LOCALAPPDATA "NekoStatus"
$Cfg  = Join-Path $env:APPDATA "NekoStatus\agent.toml"

Write-Host "== NEKOSTATUS Windows Agent ==" -ForegroundColor Magenta

# 1. Stop a running copy so the exe can be replaced.
Get-Process nekostatus-agentw -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300

# 2. Copy binaries.
New-Item -ItemType Directory -Force $Dest | Out-Null
Copy-Item (Join-Path $PSScriptRoot "nekostatus-agent.exe")  $Dest -Force
Copy-Item (Join-Path $PSScriptRoot "nekostatus-agentw.exe") $Dest -Force
Copy-Item (Join-Path $PSScriptRoot "uninstall.ps1")         $Dest -Force
$Cli = Join-Path $Dest "nekostatus-agent.exe"
Write-Host "已安装到 $Dest"

# 3. Config.
if (-not (Test-Path $Cfg)) {
  if (-not $Server) { $Server = Read-Host "服务器地址 (例如 https://status.example.com)" }
  if (-not $Token)  { $Token  = Read-Host "设备 Token (服务器上 nekostatus device add <id> --platform windows 生成)" }
  $initArgs = @("init", "--server", $Server, "--token", $Token)
  if ($Name) { $initArgs += @("--name", $Name) }
  & $Cli @initArgs
  if ($LASTEXITCODE -ne 0) { throw "写入配置失败" }
} else {
  Write-Host "保留已有配置 $Cfg"
}

# 4. Autostart at logon.
$Agentw = Join-Path $Dest "nekostatus-agentw.exe"
try {
  $action   = New-ScheduledTaskAction -Execute $Agentw
  $trigger  = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"
  $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
               -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) `
               -MultipleInstances IgnoreNew
  $principal = New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -LogonType Interactive -RunLevel Limited
  Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Settings $settings `
    -Principal $principal -Force | Out-Null
  Start-ScheduledTask -TaskName $TaskName
  Write-Host "已注册登录自启任务 '$TaskName' 并启动"
} catch {
  Write-Warning "计划任务注册失败（$($_.Exception.Message)），改用启动文件夹"
  $startup = [Environment]::GetFolderPath("Startup")
  $lnk = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $startup "NekoStatus Agent.lnk"))
  $lnk.TargetPath = $Agentw
  $lnk.WorkingDirectory = $Dest
  $lnk.Save()
  Start-Process $Agentw
}

# 5. Put the CLI on the user PATH.
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (($userPath -split ";") -notcontains $Dest) {
  [Environment]::SetEnvironmentVariable("Path", "$userPath;$Dest", "User")
  Write-Host "已把 $Dest 加入用户 PATH（新开终端生效）"
}

Start-Sleep -Seconds 3
& $Cli status
Write-Host ""
Write-Host "常用命令: nekostatus-agent status | stealth on/off | focus | pause | resume | preview" -ForegroundColor Cyan
Write-Host "日志: $env:APPDATA\NekoStatus\agent.log"
