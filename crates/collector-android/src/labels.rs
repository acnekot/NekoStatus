//! Built-in package → display name table (no aapt on device). Users can
//! add more under `[app_labels]` in agent.toml.

const LABELS: &[(&str, &str)] = &[
    ("com.tencent.mm", "微信"),
    ("com.tencent.mobileqq", "QQ"),
    ("com.xingin.xhs", "小红书"),
    ("com.ss.android.ugc.aweme", "抖音"),
    ("com.ss.android.ugc.aweme.lite", "抖音极速版"),
    ("com.zhiliaoapp.musically", "TikTok"),
    ("com.smile.gifmaker", "快手"),
    ("tv.danmaku.bili", "哔哩哔哩"),
    ("com.bilibili.app.in", "bilibili"),
    ("com.sina.weibo", "微博"),
    ("com.zhihu.android", "知乎"),
    ("com.douban.frodo", "豆瓣"),
    ("com.coolapk.market", "酷安"),
    ("com.netease.cloudmusic", "网易云音乐"),
    ("com.tencent.qqmusic", "QQ音乐"),
    ("com.kugou.android", "酷狗音乐"),
    ("com.spotify.music", "Spotify"),
    ("com.apple.android.music", "Apple Music"),
    ("com.google.android.youtube", "YouTube"),
    ("com.google.android.apps.youtube.music", "YouTube Music"),
    ("com.netflix.mediaclient", "Netflix"),
    ("com.qiyi.video", "爱奇艺"),
    ("com.youku.phone", "优酷"),
    ("com.tencent.qqlive", "腾讯视频"),
    ("com.taobao.taobao", "淘宝"),
    ("com.jingdong.app.mall", "京东"),
    ("com.xunmeng.pinduoduo", "拼多多"),
    ("com.sankuai.meituan", "美团"),
    ("me.ele", "饿了么"),
    ("com.eg.android.AlipayGphone", "支付宝"),
    ("com.autonavi.minimap", "高德地图"),
    ("com.baidu.BaiduMap", "百度地图"),
    ("com.android.chrome", "Chrome"),
    ("org.mozilla.firefox", "Firefox"),
    ("com.twitter.android", "X"),
    ("com.instagram.android", "Instagram"),
    ("com.reddit.frontpage", "Reddit"),
    ("org.telegram.messenger", "Telegram"),
    ("com.discord", "Discord"),
    ("com.whatsapp", "WhatsApp"),
    ("com.miHoYo.Yuanshen", "原神"),
    ("com.miHoYo.hkrpg", "崩坏：星穹铁道"),
    ("com.miHoYo.Nap", "绝区零"),
    ("com.tencent.tmgp.sgame", "王者荣耀"),
    ("com.tencent.tmgp.pubgmhd", "和平精英"),
    ("com.hypergryph.arknights", "明日方舟"),
    ("com.termux", "Termux"),
    ("com.github.android", "GitHub"),
    ("com.google.android.apps.maps", "Google Maps"),
    ("com.google.android.gm", "Gmail"),
    ("com.sukisu.ultra", "SukiSU Ultra"),
    ("me.weishu.kernelsu", "KernelSU"),
    ("com.rifsxd.ksunext", "KernelSU Next"),
    ("com.topjohnwu.magisk", "Magisk"),
    ("me.bmax.apatch", "APatch"),
    ("com.miui.home", "桌面"),
    ("com.android.settings", "设置"),
    ("com.android.camera", "相机"),
    ("com.android.camera2", "相机"),
];

/// Display name for a package: table hit, else a tidy last segment.
pub fn label_for(package: &str) -> String {
    if let Some((_, l)) = LABELS.iter().find(|(p, _)| *p == package) {
        return (*l).to_owned();
    }
    let seg = package
        .rsplit('.')
        .find(|s| {
            !matches!(
                *s,
                "android" | "app" | "mobile" | "client" | "phone" | "lite"
            )
        })
        .unwrap_or(package);
    let mut c = seg.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => package.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(label_for("com.xingin.xhs"), "小红书");
        assert_eq!(label_for("com.example.notes"), "Notes");
        assert_eq!(label_for("org.foo.app"), "Foo");
    }
}
