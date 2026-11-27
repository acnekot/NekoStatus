//! Game detection for Android packages.
//!
//! 1. Known game publishers by package prefix (instant, no IO).
//! 2. Otherwise look **inside the installed APK(s)**: the zip central
//!    directory lists every file, and games ship a game-engine library
//!    (Unity, Unreal, Cocos, Godot…) or Unity's `assets/bin/Data/`.
//!    Only the central directory is read (a few hundred KB), never the APK.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

const PUBLISHER_PREFIXES: &[&str] = &[
    "com.mihoyo.",
    "com.miHoYo.",
    "com.HoYoverse.",
    "com.hoyoverse.",
    "com.tencent.tmgp.",
    "com.tencent.ig",
    "com.kurogame.",
    "com.hypergryph.",
    "com.papegames.",
    "com.YoStarEN.",
    "com.YoStarJP.",
    "com.yostar.",
    "com.supercell.",
    "com.mojang.",
    "com.roblox.",
    "com.innersloth.",
    "com.riotgames.",
    "com.activision.",
    "com.ea.gp.",
    "com.ea.game.",
    "com.gameloft.",
    "com.king.",
    "com.lilithgame.",
    "com.lilith.",
    "com.sunborn.",
    "com.bandainamcoent.",
    "jp.co.cygames.",
    "com.sega.",
    "com.square_enix.",
    "com.nexon.",
    "com.netmarble.",
    "com.ncsoft.",
    "com.levelinfinite.",
    "com.proximabeta.",
    "com.dts.freefire",
    "com.krafton.",
    "com.pubg.",
    "com.garena.game",
    "com.gryphline.",
    "com.bilibili.azurlane",
    "com.bilibili.fatego",
    "com.bilibili.star.",
    "com.netease.onmyoji",
    "com.netease.mrzh",
    "com.netease.dwrg",
    "com.netease.sky",
    "com.netease.party",
    "com.netease.ma100",
    "com.playdigious.",
    "com.chucklefish.",
    "com.nintendo.",
    "com.humble.",
];

/// Native libraries / asset paths that only game engines ship.
const ENGINE_MARKERS: &[&str] = &[
    "libunity.so",
    "libil2cpp.so",
    "libue4.so",
    "libunreal.so",
    "libcocos2dcpp.so",
    "libcocos2djs.so",
    "libcocos2dlua.so",
    "libcocos.so",
    "libgodot_android.so",
    "libxlua.so",
    "libtolua.so",
    "libslua.so",
    "libfmod.so",
    "libfmodstudio.so",
    "libgamecore.so",
    "liblove.so",
    "libdefold.so",
];

pub fn is_publisher_game(package: &str) -> bool {
    PUBLISHER_PREFIXES.iter().any(|p| package.starts_with(p))
}

/// Does this zip entry name betray a game engine?
pub fn is_engine_entry(name: &str) -> bool {
    if name.starts_with("assets/bin/Data/") {
        return true; // Unity player data
    }
    let Some(file) = name
        .strip_prefix("lib/")
        .and_then(|rest| rest.rsplit('/').next())
    else {
        return false;
    };
    let lower = file.to_ascii_lowercase();
    ENGINE_MARKERS.contains(&lower.as_str())
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn u64_at(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?))
}

/// File names in a zip's central directory (supports ZIP64).
pub fn zip_entry_names(path: &str) -> io::Result<Vec<String>> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "not a zip");
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let tail_len = len.min(65_557 + 20);
    f.seek(SeekFrom::Start(len - tail_len))?;
    let mut tail = vec![0u8; tail_len as usize];
    f.read_exact(&mut tail)?;

    let eocd = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| u32_at(&tail, i) == Some(0x0605_4b50))
        .ok_or_else(bad)?;
    let mut cd_size = u64::from(u32_at(&tail, eocd + 12).ok_or_else(bad)?);
    let mut cd_offset = u64::from(u32_at(&tail, eocd + 16).ok_or_else(bad)?);
    if (cd_offset == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF) && eocd >= 20 {
        // ZIP64 end-of-central-directory locator sits right before the EOCD.
        let loc = eocd - 20;
        if u32_at(&tail, loc) != Some(0x0706_4b50) {
            return Err(bad());
        }
        let rec_off = u64_at(&tail, loc + 8).ok_or_else(bad)?;
        let mut rec = [0u8; 56];
        f.seek(SeekFrom::Start(rec_off))?;
        f.read_exact(&mut rec)?;
        if u32_at(&rec, 0) != Some(0x0606_4b50) {
            return Err(bad());
        }
        cd_size = u64_at(&rec, 40).ok_or_else(bad)?;
        cd_offset = u64_at(&rec, 48).ok_or_else(bad)?;
    }
    if cd_size > 64 * 1024 * 1024 || cd_offset + cd_size > len {
        return Err(bad());
    }
    let mut cd = vec![0u8; cd_size as usize];
    f.seek(SeekFrom::Start(cd_offset))?;
    f.read_exact(&mut cd)?;

    let mut names = Vec::new();
    let mut i = 0usize;
    while u32_at(&cd, i) == Some(0x0201_4b50) {
        let n = usize::from(u16_at(&cd, i + 28).ok_or_else(bad)?);
        let m = usize::from(u16_at(&cd, i + 30).ok_or_else(bad)?);
        let k = usize::from(u16_at(&cd, i + 32).ok_or_else(bad)?);
        let name = cd.get(i + 46..i + 46 + n).ok_or_else(bad)?;
        names.push(String::from_utf8_lossy(name).into_owned());
        i += 46 + n + m + k;
    }
    Ok(names)
}

/// `pm path <pkg>` output → APK paths (base + splits).
pub fn parse_pm_path(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(str::to_owned)
        .collect()
}

/// Scan the given APKs for engine markers.
pub fn apks_contain_engine(apks: &[String]) -> bool {
    apks.iter()
        .any(|apk| zip_entry_names(apk).is_ok_and(|names| names.iter().any(|n| is_engine_entry(n))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Build a minimal zip (stored, empty files) with the given names.
    fn write_zip(path: &std::path::Path, names: &[&str]) {
        let mut body = Vec::new();
        let mut cd = Vec::new();
        for name in names {
            let off = body.len() as u32;
            body.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            body.extend_from_slice(&[0u8; 22]);
            body.extend_from_slice(&(name.len() as u16).to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(name.as_bytes());

            cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            cd.extend_from_slice(&[0u8; 24]);
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes()); // name len @28
            cd.extend_from_slice(&0u16.to_le_bytes()); // extra @30
            cd.extend_from_slice(&0u16.to_le_bytes()); // comment @32
            cd.extend_from_slice(&[0u8; 8]);
            cd.extend_from_slice(&off.to_le_bytes()); // local header offset @42
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_offset = body.len() as u32;
        let mut eocd = Vec::new();
        eocd.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        eocd.extend_from_slice(&[0u8; 4]);
        eocd.extend_from_slice(&(names.len() as u16).to_le_bytes());
        eocd.extend_from_slice(&(names.len() as u16).to_le_bytes());
        eocd.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        eocd.extend_from_slice(&cd_offset.to_le_bytes());
        eocd.extend_from_slice(&0u16.to_le_bytes());
        let mut f = std::fs::File::create(path).unwrap();
        f.write_all(&body).unwrap();
        f.write_all(&cd).unwrap();
        f.write_all(&eocd).unwrap();
    }

    #[test]
    fn reads_central_directory_and_spots_engines() {
        let dir = std::env::temp_dir().join(format!("neko-apk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let game = dir.join("game.apk");
        let app = dir.join("app.apk");
        write_zip(
            &game,
            &[
                "AndroidManifest.xml",
                "classes.dex",
                "lib/arm64-v8a/libil2cpp.so",
            ],
        );
        write_zip(
            &app,
            &[
                "AndroidManifest.xml",
                "classes.dex",
                "lib/arm64-v8a/libflutter.so",
            ],
        );
        assert_eq!(
            zip_entry_names(game.to_str().unwrap()).unwrap(),
            vec![
                "AndroidManifest.xml",
                "classes.dex",
                "lib/arm64-v8a/libil2cpp.so"
            ]
        );
        assert!(apks_contain_engine(&[game.to_string_lossy().into_owned()]));
        assert!(!apks_contain_engine(&[app.to_string_lossy().into_owned()]));
        assert!(!apks_contain_engine(&["/nonexistent.apk".into()]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn markers_and_publishers() {
        assert!(is_engine_entry("lib/arm64-v8a/libUE4.so"));
        assert!(is_engine_entry("assets/bin/Data/data.unity3d"));
        assert!(!is_engine_entry("lib/arm64-v8a/libc++_shared.so"));
        assert!(
            !is_engine_entry("assets/libunity.so"),
            "only native lib dirs count"
        );
        assert!(is_publisher_game("com.miHoYo.Yuanshen"));
        assert!(is_publisher_game("com.tencent.tmgp.sgame"));
        assert!(!is_publisher_game("com.tencent.mm"));
        assert!(!is_publisher_game("com.netease.cloudmusic"));
        assert_eq!(
            parse_pm_path(
                "package:/data/app/~~a/com.x-1/base.apk\npackage:/data/app/~~a/com.x-1/split_config.arm64_v8a.apk\n"
            ),
            vec![
                "/data/app/~~a/com.x-1/base.apk",
                "/data/app/~~a/com.x-1/split_config.arm64_v8a.apk"
            ]
        );
    }
}
