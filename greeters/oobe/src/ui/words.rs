//! denial-oobe's words in Simplified Chinese, by their English
//! (`denial_look::words`). Names of things stay as they are: Wi-Fi,
//! NetworkManager, iwd.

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
    ("Welcome", "欢迎"),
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
    ("Language", "语言"),
    ("Time zone", "时区"),
    ("English", "English"),
    ("简体中文", "简体中文"),
    // Wi-Fi.
    ("Connect to Wi-Fi", "连接 Wi-Fi"),
    (
        "Join a network to bring the device up to date now. You can also go on and connect \
         later.",
        "连接网络以立即更新设备。您也可以先跳过，稍后再连接。",
    ),
    ("Wi-Fi is turned off", "Wi-Fi 已关闭"),
    ("Turn on", "打开"),
    ("Scanning…", "正在扫描…"),
    ("Scan again", "重新扫描"),
    ("No networks found", "未找到网络"),
    ("Connected", "已连接"),
    ("Connecting…", "正在连接…"),
    ("Password", "密码"),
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
    ("Updates", "更新"),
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
        "The package service is not installed, so there is nothing to update here.",
        "未安装软件包服务，此处无可更新内容。",
    ),
    ("The update failed", "更新失败"),
    // Account.
    ("Your account", "您的账号"),
    (
        "The first account is an administrator: it can install software and change the system. \
         The system starts in it when setup is done.",
        "第一个账号是管理员：可以安装软件和更改系统。设置完成后系统将以此账号启动。",
    ),
    ("Username", "用户名"),
    ("Your name", "您的姓名"),
    ("Password", "密码"),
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
