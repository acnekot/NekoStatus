//! Built-in blacklist shipped with every agent.

use crate::config::PrivateReason;

/// `(app wildcard, reason)`
pub const DENY_APPS: &[(&str, PrivateReason)] = &[
    // Password managers
    ("*1password*", PrivateReason::PasswordManager),
    ("com.agilebits.*", PrivateReason::PasswordManager),
    ("*bitwarden*", PrivateReason::PasswordManager),
    ("com.x8bit.bitwarden", PrivateReason::PasswordManager),
    ("*keepass*", PrivateReason::PasswordManager),
    ("*lastpass*", PrivateReason::PasswordManager),
    ("*dashlane*", PrivateReason::PasswordManager),
    ("*enpass*", PrivateReason::PasswordManager),
    ("com.apple.keychainaccess", PrivateReason::PasswordManager),
    ("com.apple.Passwords", PrivateReason::PasswordManager),
    ("Keychain Access", PrivateReason::PasswordManager),
    ("org.gnome.seahorse*", PrivateReason::PasswordManager),
    ("org.kde.kwalletmanager*", PrivateReason::PasswordManager),
    // Banking / payment
    ("*bank*", PrivateReason::Finance),
    ("*银行*", PrivateReason::Finance),
    ("com.eg.android.AlipayGphone", PrivateReason::Finance),
    ("*alipay*", PrivateReason::Finance),
    ("*支付宝*", PrivateReason::Finance),
    ("com.unionpay*", PrivateReason::Finance),
    ("cmb.pb", PrivateReason::Finance),
    ("com.chinamworld.*", PrivateReason::Finance),
    ("com.icbc*", PrivateReason::Finance),
    ("com.paypal.*", PrivateReason::Finance),
    ("*paypal*", PrivateReason::Finance),
    // Chat — the title reveals who you are talking to
    ("com.tencent.xinWeChat", PrivateReason::Chat),
    ("com.tencent.mm", PrivateReason::Chat),
    ("WeChat", PrivateReason::Chat),
    ("微信", PrivateReason::Chat),
    ("com.tencent.qq", PrivateReason::Chat),
    ("com.tencent.mobileqq", PrivateReason::Chat),
    ("com.tencent.tim", PrivateReason::Chat),
    ("ru.keepcoder.Telegram", PrivateReason::Chat),
    ("org.telegram.*", PrivateReason::Chat),
    ("telegram*", PrivateReason::Chat),
    ("com.whatsapp*", PrivateReason::Chat),
    ("net.whatsapp.*", PrivateReason::Chat),
    ("whatsapp*", PrivateReason::Chat),
    ("org.whispersystems.*", PrivateReason::Chat),
    ("org.thoughtcrime.securesms", PrivateReason::Chat),
    ("signal*", PrivateReason::Chat),
    ("com.apple.MobileSMS", PrivateReason::Chat),
    ("com.google.android.apps.messaging", PrivateReason::Chat),
    ("jp.naver.line*", PrivateReason::Chat),
    // Windows executables (app id = exe stem)
    ("weixin", PrivateReason::Chat),
    ("qq", PrivateReason::Chat),
    ("tim", PrivateReason::Chat),
    ("credentialuibroker", PrivateReason::PasswordManager),
];

/// Raw-title regexes that mark a window private no matter which app.
pub const DENY_TITLES: &[(&str, PrivateReason)] = &[
    (r"(?i)\bincognito\b", PrivateReason::Incognito),
    (r"(?i)private browsing", PrivateReason::Incognito),
    (r"(?i)\binprivate\b", PrivateReason::Incognito),
    (r"无痕", PrivateReason::Incognito),
    (r"隐私浏览", PrivateReason::Incognito),
    (r"隐身(窗口|模式)", PrivateReason::Incognito),
];
