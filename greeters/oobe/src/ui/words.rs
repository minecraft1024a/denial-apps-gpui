//! denial-oobe's words in Simplified Chinese, by their English
//! (`denial_look::words`). Names of things stay as they are: Wi-Fi,
//! NetworkManager, iwd.
//!
//! The wizard keeps its own language so choosing one in the language step
//! changes the words at once. `denial_look::words` is set from Denial's
//! settings (or the system locale) once at start and has no setter; the
//! wizard therefore does not register its table there and translates
//! through [`say`] itself. Shared widgets such as `TextInput` then pass
//! their placeholder through untouched, and the wizard sets the
//! translated placeholder when the language changes.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use denial_look::words::Language;
use gpui::SharedString;

static LANGUAGE: AtomicU8 = AtomicU8::new(0);
static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();

/// The language the wizard is showing right now.
pub fn language() -> Language {
    match LANGUAGE.load(Ordering::Relaxed) {
        1 => Language::Chinese,
        _ => Language::English,
    }
}

/// Switches the wizard's words; the view redraws on the next frame.
pub fn set_language(language: Language) {
    LANGUAGE.store(
        match language {
            Language::English => 0,
            Language::Chinese => 1,
        },
        Ordering::Relaxed,
    );
}

/// The language a `LANG` value asks for, as the wizard offers them.
pub fn language_of_locale(locale: &str) -> Language {
    if locale.starts_with("zh") {
        Language::Chinese
    } else {
        Language::English
    }
}

/// `text` in the wizard's current language; a string with no translation
/// stays as it is (a network name, a service's own message).
pub fn say(text: impl Into<SharedString>) -> SharedString {
    let text = text.into();
    if language() == Language::English {
        return text;
    }
    if let Some(translated) = TABLE
        .get_or_init(|| CHINESE.iter().copied().collect())
        .get(text.as_ref())
    {
        return (*translated).into();
    }
    // A fault such as "The language could not be set: ..." keeps its
    // detail after the translated prefix.
    for (english, translated) in CHINESE {
        if english.ends_with(':')
            && let Some(rest) = text.strip_prefix(english)
        {
            return format!("{translated}{rest}").into();
        }
    }
    text
}

/// `text` in the wizard's current language, its named values filled in:
/// `fill("Password for {name}", &[("name", &network)])`.
pub fn fill(text: &'static str, values: &[(&str, &str)]) -> SharedString {
    let mut out = say(text).to_string();
    for (name, value) in values {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out.into()
}

pub static CHINESE: &[(&str, &str)] = &[
    // Steps, as the strip names them.
    ("Welcome", "欢迎"),
    ("Language", "语言"),
    ("Wi-Fi", "Wi-Fi"),
    ("Updates", "更新"),
    ("Account", "账号"),
    // Commands.
    ("Start", "开始"),
    ("Next", "下一步"),
    ("Previous", "上一步"),
    ("Get started", "开始使用"),
    ("Skip for now", "暂时跳过"),
    ("Try again", "重试"),
    // The wizard's on-screen keyboard.
    ("Enter", "回车"),
    // Welcome.
    (
        "Let's set up your device: the language and time zone, Wi-Fi, the latest updates, and \
         your account. It takes a few minutes.",
        "让我们来设置您的设备：语言与时区、Wi-Fi、最新更新和您的账号。只需几分钟。",
    ),
    // Language.
    ("Language and time zone", "语言与时区"),
    (
        "The language the system and its apps show, and the clock's time zone. You can change \
         both later in Settings.",
        "系统及其应用显示的语言，以及时钟的时区。之后可以在设置中更改。",
    ),
    ("Time zone", "时区"),
    ("English", "English"),
    ("简体中文", "简体中文"),
    // Time zones, as the step's list names them.
    ("UTC", "UTC"),
    ("London", "伦敦"),
    ("Berlin, Paris, Rome", "柏林、巴黎、罗马"),
    ("Moscow", "莫斯科"),
    ("Dubai", "迪拜"),
    ("Kolkata", "加尔各答"),
    ("Singapore", "新加坡"),
    ("Shanghai, Beijing", "上海、北京"),
    ("Tokyo, Seoul", "东京、首尔"),
    ("Sydney", "悉尼"),
    ("New York, Toronto", "纽约、多伦多"),
    ("Chicago, Mexico City", "芝加哥、墨西哥城"),
    ("Denver, Phoenix", "丹佛、凤凰城"),
    ("Los Angeles, Vancouver", "洛杉矶、温哥华"),
    ("São Paulo, Buenos Aires", "圣保罗、布宜诺斯艾利斯"),
    // Wi-Fi and wired network.
    ("Connect to a network", "连接网络"),
    (
        "Use a wired connection or join Wi-Fi to bring the device up to date now. You can \
         also go on and connect later.",
        "使用有线连接或加入 Wi-Fi 以立即更新设备。您也可以先跳过，稍后再连接。",
    ),
    ("Connected via wired network", "已连接有线网络"),
    ("Wi-Fi is turned off", "Wi-Fi 已关闭"),
    ("Turn on", "打开"),
    ("Scanning…", "正在扫描…"),
    ("Scan again", "重新扫描"),
    ("No networks found", "未找到网络"),
    ("Connected", "已连接"),
    ("Connecting…", "正在连接…"),
    ("Password for {name}", "{name} 的密码"),
    ("Join", "加入"),
    ("Cancel", "取消"),
    ("The password was wrong", "密码错误"),
    ("The network is no longer in range", "该网络已不在范围内"),
    ("The network did not answer", "网络没有响应"),
    ("The network gave no address", "网络未分配地址"),
    ("Could not connect", "无法连接"),
    ("Not allowed to change Wi-Fi", "不允许更改 Wi-Fi"),
    ("Wi-Fi is not available on this device", "此设备没有 Wi-Fi"),
    ("Wi-Fi could not be reached", "无法访问 Wi-Fi"),
    ("Secured", "已加密"),
    ("Open", "开放"),
    // Updates.
    (
        "Bring the installed packages up to date before you start. This can take a while on a \
         fresh device.",
        "在开始之前更新已安装的软件包。在新设备上可能需要一些时间。",
    ),
    (
        "Update the system now, or skip and do it later.",
        "立即更新系统，或先跳过稍后再说。",
    ),
    ("Update now", "立即更新"),
    ("Checking…", "正在检查…"),
    ("Downloading and installing…", "正在下载并安装…"),
    ("Everything is up to date", "已是最新"),
    ("Updates installed", "更新已安装"),
    (
        "No supported package manager was found, so there is nothing to update here.",
        "未找到受支持的包管理器，此处无可更新内容。",
    ),
    (
        "No network connection. Connect to a network to update, or skip for now.",
        "未连接网络。请连接网络后更新，或先跳过。",
    ),
    ("The update failed", "更新失败"),
    ("Command output", "命令输出"),
    ("Show", "显示"),
    ("Hide", "隐藏"),
    // Account.
    ("Your account", "您的账号"),
    (
        "The first account is an administrator: it can install software and change the system. \
         The system starts in it when setup is done.",
        "第一个账号是管理员：可以安装软件和更改系统。设置完成后系统将以此账号启动。",
    ),
    ("Username", "用户名"),
    ("Your name", "您的姓名"),
    (
        "You sign in with this, and it names your home folder.",
        "用它登录，也是您的主目录名。",
    ),
    (
        "Optional. The name the sign-in screen and apps show.",
        "可选。登录界面和应用里显示的名字。",
    ),
    ("Repeat the password", "再次输入密码"),
    ("Root account", "root 账号"),
    ("Optional", "可选"),
    ("Root password", "root 密码"),
    ("Repeat root password", "再次输入 root 密码"),
    (
        "Leave the root password empty to keep root locked. The first account can use sudo.",
        "root 密码留空则保持 root 锁定。第一个账号可以使用 sudo。",
    ),
    ("Create account", "创建账号"),
    ("Creating the user…", "正在创建用户…"),
    ("Enter a username", "请输入用户名"),
    (
        "The username is too long (32 characters at most)",
        "用户名太长（最多 32 个字符）",
    ),
    (
        "The username must start with a letter",
        "用户名必须以字母开头",
    ),
    (
        "Use lowercase letters, digits, - or _ only",
        "只能使用小写字母、数字、- 或 _",
    ),
    (
        "The username cannot end with - or _",
        "用户名不能以 - 或 _ 结尾",
    ),
    ("Enter a password", "请输入密码"),
    (
        "The password is too short (8 characters at least)",
        "密码太短（至少 8 个字符）",
    ),
    ("The passwords do not match", "两次输入的密码不一致"),
    (
        "The root password is too short (8 characters at least)",
        "root 密码太短（至少 8 个字符）",
    ),
    (
        "The root passwords do not match",
        "两次输入的 root 密码不一致",
    ),
    ("That username is taken", "该用户名已被使用"),
    ("Account created", "账号已创建"),
    ("The OOBE service is not installed", "未安装 OOBE 服务"),
    (
        "The name is too long (128 characters at most)",
        "姓名太长（最多 128 个字符）",
    ),
    (
        "The name cannot contain control characters",
        "姓名不能包含控制字符",
    ),
    // Finishing.
    ("Starting…", "正在启动…"),
    (
        "The wizard is not running under greetd, so it cannot start a session",
        "向导未在 greetd 下运行，无法启动会话",
    ),
    ("The language could not be set", "无法设置语言"),
    ("The language could not be set:", "无法设置语言："),
    ("The time zone could not be set", "无法设置时区"),
    ("The time zone could not be set:", "无法设置时区："),
    (
        "The configured session is not an absolute path",
        "配置的会话命令不是绝对路径",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_english_word_is_unique_and_keeps_its_placeholders() {
        assert_eq!(denial_look::words::faults(CHINESE), Vec::<String>::new());
    }

    #[test]
    fn switching_language_changes_say_at_once() {
        // This test owns the module's language while it runs; no other
        // test reads it.
        set_language(Language::English);
        assert_eq!(say("Next").as_ref(), "Next");
        assert_eq!(say("Next").to_string(), "Next");
        assert_eq!(
            fill("Password for {name}", &[("name", "Home Wi-Fi")]).to_string(),
            "Password for Home Wi-Fi"
        );
        set_language(Language::Chinese);
        assert_eq!(say("Next").to_string(), "下一步");
        assert_eq!(say("Guest Wi-Fi").to_string(), "Guest Wi-Fi");
        assert_eq!(
            fill("Password for {name}", &[("name", "Home Wi-Fi")]).to_string(),
            "Home Wi-Fi 的密码"
        );
        assert_eq!(
            say("The language could not be set: nope").to_string(),
            "无法设置语言： nope"
        );
        set_language(Language::English);
    }

    #[test]
    fn locale_names_its_language() {
        assert_eq!(language_of_locale("zh_CN.UTF-8"), Language::Chinese);
        assert_eq!(language_of_locale("en_US.UTF-8"), Language::English);
    }
}
