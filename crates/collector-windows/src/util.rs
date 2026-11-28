//! Platform-independent helpers (unit-tested on any host).

use nekostatus_protocol::AppCategory;

/// `C:\Program Files\Foo\Bar.exe` → `("bar", "Bar")`.
pub fn exe_id(path: &str) -> (String, String) {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .unwrap_or(file);
    (stem.to_lowercase(), stem.to_owned())
}

/// Category guess from the install location.
pub fn category_from_path(path: &str) -> Option<AppCategory> {
    let p = path.to_lowercase().replace('/', "\\");
    let game_dirs = [
        "\\steamapps\\common\\",
        "\\epic games\\",
        "\\xboxgames\\",
        "\\riot games\\",
        "\\genshin impact game\\",
        "\\hoyoplay\\games\\",
        "\\gog galaxy\\games\\",
        "\\battle.net\\",
        "\\ubisoft game launcher\\games\\",
        "\\wegame\\",
    ];
    game_dirs
        .iter()
        .any(|d| p.contains(d))
        .then_some(AppCategory::Game)
}

/// Files that only games ship next to their executable.
const ENGINE_MARKERS: &[&str] = &[
    "unityplayer.dll",  // Unity
    "gameassembly.dll", // Unity IL2CPP
    "steam_api64.dll",  // Steamworks
    "steam_api.dll",
    "eossdk-win64-shipping.dll", // Epic Online Services
    "nvngx_dlss.dll",            // DLSS
    "libxess.dll",               // Intel XeSS
    "amd_fidelityfx_dx12.dll",
    "bink2w64.dll",   // Bink video
    "fmodstudio.dll", // FMOD
    "fmod.dll",
    "physx3_x64.dll",
    "galaxy64.dll", // GOG Galaxy SDK
    "discord_game_sdk.dll",
    "godotsharp.dll",
];

/// Game guess from the executable's name and the files beside it.
/// `dir_files` are lower-case file names in the exe's directory.
pub fn engine_hint(exe_path: &str, dir_files: &[String]) -> Option<AppCategory> {
    let p = exe_path.to_lowercase().replace('/', "\\");
    let exe = p.rsplit('\\').next().unwrap_or(&p);
    // Unreal Engine: Game\Binaries\Win64\Game-Win64-Shipping.exe
    if exe.ends_with("-win64-shipping.exe")
        || exe.ends_with("-wingdk-shipping.exe")
        || p.contains("\\binaries\\win64\\")
    {
        return Some(AppCategory::Game);
    }
    // Godot / GameMaker exports ship a .pck / data.win next to the exe.
    let stem = exe.trim_end_matches(".exe");
    if dir_files
        .iter()
        .any(|f| f == &format!("{stem}.pck") || f == "data.win")
    {
        return Some(AppCategory::Game);
    }
    dir_files
        .iter()
        .any(|f| ENGINE_MARKERS.contains(&f.as_str()))
        .then_some(AppCategory::Game)
}

/// Store / launcher clients live next to games but are not games.
pub fn is_launcher(app_id: &str) -> bool {
    matches!(
        app_id,
        "steam"
            | "steamwebhelper"
            | "epicgameslauncher"
            | "unrealeditor"
            | "battle.net"
            | "wegame"
            | "hoyoplay"
            | "launcher"
            | "riotclientservices"
            | "riotclientux"
            | "ubisoftconnect"
            | "upc"
            | "galaxyclient"
            | "eadesktop"
            | "origin"
            | "xboxpcapp"
    )
}

/// Executables whose top-level windows are shell plumbing, not apps.
/// Console hosts whose window title tells which CLI is running inside.
fn is_terminal_host(app_id: &str) -> bool {
    matches!(
        app_id,
        "windowsterminal"
            | "wt"
            | "openconsole"
            | "conhost"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "mintty"
            | "alacritty"
            | "wezterm-gui"
            | "tabby"
            | "warp"
            | "ghostty"
    )
}

/// AI coding CLIs recognised from a terminal window title: `(app_id, name)`.
/// Claude Code titles its terminal `✳ <task>` (or a braille spinner while busy).
pub fn cli_agent(app_id: &str, title: Option<&str>) -> Option<(&'static str, &'static str)> {
    if !is_terminal_host(app_id) {
        return None;
    }
    let t = title?.trim();
    let lower = t.to_lowercase();
    if lower.contains("claude") || t.starts_with('\u{2733}') {
        return Some(("claude-code", "Claude Code"));
    }
    if lower.contains("codex") {
        return Some(("codex", "Codex"));
    }
    if lower.contains("gemini") {
        return Some(("gemini-cli", "Gemini CLI"));
    }
    None
}

pub fn is_shell_host(app_id: &str) -> bool {
    matches!(
        app_id,
        "textinputhost"
            | "shellexperiencehost"
            | "startmenuexperiencehost"
            | "searchhost"
            | "searchapp"
            | "lockapp"
            | "systemsettingsbroker"
            | "nvidia overlay"
            | "widgets"
            | "shellhost"
            | "peopleexperiencehost"
    )
}

/// Parse `netsh wlan show interfaces`. Works with localized output because
/// the `SSID` key is never translated.
pub fn parse_netsh_ssid(out: &str) -> Option<Option<String>> {
    if out.trim().is_empty() {
        return None;
    }
    for line in out.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("SSID")
            && let Some((_, v)) = rest.split_once(':')
        {
            let v = v.trim();
            return Some((!v.is_empty()).then(|| v.to_owned()));
        }
    }
    // Interfaces listed but none connected.
    Some(None)
}

/// Windows FILETIME-style 100 ns ticks since 1601 for a Unix ms timestamp.
pub fn unix_ms_to_filetime(ms: i64) -> i64 {
    ms * 10_000 + 116_444_736_000_000_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_agents() {
        assert_eq!(
            cli_agent("windowsterminal", Some("\u{2733} Fix login bug")),
            Some(("claude-code", "Claude Code"))
        );
        assert_eq!(
            cli_agent("windowsterminal", Some("Claude Code")),
            Some(("claude-code", "Claude Code"))
        );
        assert_eq!(cli_agent("pwsh", Some("codex")), Some(("codex", "Codex")));
        assert_eq!(cli_agent("windowsterminal", Some("PowerShell")), None);
        assert_eq!(cli_agent("msedge", Some("Claude")), None);
    }

    #[test]
    fn exe_ids() {
        assert_eq!(
            exe_id(r"C:\Users\a\AppData\Local\Programs\Microsoft VS Code\Code.exe"),
            ("code".into(), "Code".into())
        );
        assert_eq!(exe_id("msedge.exe"), ("msedge".into(), "msedge".into()));
    }

    #[test]
    fn game_paths() {
        assert_eq!(
            category_from_path(r"D:\SteamLibrary\steamapps\common\ELDEN RING\Game\eldenring.exe"),
            Some(AppCategory::Game)
        );
        assert_eq!(
            category_from_path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            None
        );
    }

    #[test]
    fn engine_markers() {
        let files = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            engine_hint(
                r"D:\Games\Hollow Knight\hollow_knight.exe",
                &files(&["unityplayer.dll", "hollow_knight.exe"])
            ),
            Some(AppCategory::Game)
        );
        assert_eq!(
            engine_hint(
                r"E:\Wuthering Waves\Client\Binaries\Win64\Client-Win64-Shipping.exe",
                &[]
            ),
            Some(AppCategory::Game)
        );
        assert_eq!(
            engine_hint(r"C:\Games\Brotato\Brotato.exe", &files(&["brotato.pck"])),
            Some(AppCategory::Game)
        );
        assert_eq!(
            engine_hint(r"C:\Games\X\x.exe", &files(&["steam_api64.dll"])),
            Some(AppCategory::Game)
        );
        assert_eq!(
            engine_hint(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                &files(&["chrome.dll", "chrome_elf.dll"])
            ),
            None
        );
        assert!(is_shell_host("textinputhost") && !is_shell_host("code"));
        assert!(is_launcher("epicgameslauncher") && !is_launcher("eldenring"));
    }

    #[test]
    fn netsh() {
        let out = "\n有 1 个接口:\n\n    名称                   : WLAN\n    状态                   : 已连接\n    SSID                   : Neko-5G\n    BSSID                  : aa:bb\n";
        assert_eq!(parse_netsh_ssid(out), Some(Some("Neko-5G".into())));
        assert_eq!(
            parse_netsh_ssid("There is 1 interface on the system:\n    State : disconnected\n"),
            Some(None)
        );
        assert_eq!(parse_netsh_ssid(""), None);
    }

    #[test]
    fn filetime() {
        assert_eq!(unix_ms_to_filetime(0), 116_444_736_000_000_000);
    }
}
