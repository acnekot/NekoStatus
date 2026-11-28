NEKOSTATUS Windows Agent
========================

安装
  1. 解压整个文件夹
  2. 双击 install.cmd（或在 PowerShell 中运行 .\install.ps1）
  3. 按提示填写服务器地址和设备 Token
     （在服务器上运行：nekostatus device add pc --platform windows --name "我的电脑"）

  静默安装：
    powershell -ExecutionPolicy Bypass -File install.ps1 -Server https://status.example.com -Token nekodev_xxx

文件
  程序   %LOCALAPPDATA%\NekoStatus\
  配置   %APPDATA%\NekoStatus\agent.toml   （隐私白名单 / 黑名单 / Discord RPC 都在这里）
  日志   %APPDATA%\NekoStatus\agent.log
  自启   计划任务 "NekoStatus Agent"（登录时运行 nekostatus-agentw.exe，无控制台窗口）

命令（新开终端后可直接使用）
  nekostatus-agent status        查看运行状态，以及访客此刻看到的内容
  nekostatus-agent preview       采样一次并打印将要发出的脱敏数据（不发送）
  nekostatus-agent stealth on    一键隐身（访客看到离线） / stealth off
  nekostatus-agent focus "赶 deadline"   专注勿扰
  nekostatus-agent custom "在猫咖"       自定义文案
  nekostatus-agent auto          恢复自动
  nekostatus-agent pause | resume

隐私
  默认不上报任何窗口标题；只有 agent.toml 里 [[privacy.allow]] 列出的应用才会带标题。
  密码管理器、银行、微信/QQ/Telegram 等聊天软件、无痕窗口只显示应用名，标题永不上报；
  只有你自己在 [[privacy.deny]] 里写的规则才会显示为“处理私事中”。
  Wi-Fi 名称只在本机映射成 home / work / away，从不上传。

Discord Rich Presence
  在 discord.com/developers 创建一个 Application，把 Application ID 填进 [discord] client_id，
  并设 enabled = true。手机是主设备时，电脑上的 Discord 资料卡会同步显示手机状态；开启隐身会立即清除。

卸载
  powershell -ExecutionPolicy Bypass -File "%LOCALAPPDATA%\NekoStatus\uninstall.ps1" [-Purge]
