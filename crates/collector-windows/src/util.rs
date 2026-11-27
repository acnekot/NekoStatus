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
