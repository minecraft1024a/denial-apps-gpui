//! Panel's words in Simplified Chinese, by their English
//! (`denial_look::words`), and the language tag extensions see.

use denial_look::words::Language;

/// The language the panel currently shows, as Denial's settings last said.
pub fn language() -> Language {
    denial_look::words::language()
}

/// The BCP-47-like tag sent to extensions and used to pick manifest text.
pub fn language_tag() -> &'static str {
    match language() {
        Language::English => "en",
        Language::Chinese => "zh-Hans",
    }
}

pub static CHINESE: &[(&str, &str)] = &[
    ("Panel", "面板"),
    ("Search extensions", "搜索扩展"),
    ("Select a page", "选择一个页面"),
    ("This page is no longer installed", "此页面已不再安装"),
    ("Nothing found", "未找到内容"),
    ("Loading extensions…", "正在加载扩展…"),
    (
        "Running installed extension scripts to load their pages.",
        "正在运行已安装扩展的脚本以加载页面。",
    ),
    ("No extensions installed", "未安装扩展"),
    (
        "Panel has no pages of its own. Install a .deb or .pkg.tar.zst extension package with your package manager to add pages here.",
        "面板本身不提供页面。请使用包管理器安装 .deb 或 .pkg.tar.zst 扩展包来添加页面。",
    ),
    ("Extensions could not be loaded", "无法加载扩展"),
    (
        "An installed extension script failed; check the warnings below.",
        "某个已安装扩展的脚本运行失败；请查看下方的警告。",
    ),
    ("No extensions visible", "没有可见的扩展"),
    (
        "Every installed extension is hidden by the current configuration.",
        "当前配置隐藏了所有已安装的扩展。",
    ),
    ("Some extensions could not be loaded", "部分扩展无法加载"),
    ("Installed", "已安装"),
    ("System", "系统"),
    ("An action is already running", "已有动作正在运行"),
    ("Running {title}…", "正在运行 {title}…"),
    ("{title} finished", "{title} 已完成"),
];

#[cfg(test)]
mod tests {
    #[test]
    fn table_is_sound() {
        assert_eq!(
            denial_look::words::faults(super::CHINESE),
            Vec::<String>::new()
        );
    }
}
