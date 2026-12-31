# 0012. 面板只保留包管理器安装，界面跟随系统语言

- 状态：已接受（部分取代 [ADR-0010](0010-extensible-panel.md) 的用户级导入与界面安装入口）
- 日期：2026-12-31
- 相关：[ADR-0010](0010-extensible-panel.md)、[ADR-0011](0011-panel-quickjs-helper.md)、
  [`apps/panel/README.md`](../../apps/panel/README.md)、[`docs/reuse.md`](../reuse.md)

## 背景

ADR-0010 为 `denial-panel` 设计了普通发行版包安装，同时额外提供
`denial-panel --install` 用户级导入与界面里的 xdg-desktop-portal `FileChooser`
安装按钮（以及对应的 `--remove` / “Remove extension”）。实际使用后确认：

- 扩展应由发行版包管理器统一安装、升级、卸载与校验，面板再实现一套归档解析与
  安装路径属于重复造轮子，也扩大了解析不可信归档的攻击面。
- 空状态顶部卡片加安装按钮与命令行提示在视觉上过于靠上、像广告，且与“内容只来自
  已安装软件包”的定位冲突。
- 面板界面文字此前硬编码英文，没有接入 `denial-look` 的 `words` 词表与系统语言。

## 选项

1. **保留用户级导入，只改空状态位置**：改动小，但仍有两套安装机制与归档解析代码；
   不选。
2. **完全移除面板内安装 / 移除入口与归档解析，只保留包管理器安装**：扩展包就是
   普通 pacman `.pkg.tar.zst` / apt `.deb`，面板只读发现与校验 manifest；同时把
   界面文字接入 `denial_look::words`，跟随 Denial `localization.locale`，未配置时
   按系统 `LC_ALL` / `LC_MESSAGES` / `LANG`；选此方案。
3. **继续维护 `--install` 但隐藏 UI**：仍保留重复的归档解析与安全面；不选。

## 决定

- **只保留包管理器安装**：删除 `denial-panel --install` / `--remove`、界面里的
  “Install package…” 按钮、xdg-desktop-portal `FileChooser` 调用、用户扩展移除按钮
  与 `platform/package.rs` 归档解析模块；移除 `ashpd`、`flate2`、`tar`、`zstd`、
  `xz2` 依赖。扩展仍由 pacman / apt 安装到
  `/usr/share/denial-panel/extensions/<id>/`，面板经 `$XDG_DATA_DIRS` 只读发现。
  `$XDG_DATA_HOME/denial-panel/extensions` 继续用于本地测试 / 遮蔽，但不是安装
  入口。发现、遮蔽与 manifest 校验规则不变。
- **空状态居中**：宽屏与窄屏在没有可见扩展且未搜索时，把空状态 island 在内容区
  垂直、水平居中；去掉安装按钮与 `--install` 提示，只说明用包管理器安装扩展包。
- **界面语言**：新增 `apps/panel/src/words.rs` 简体中文词表，启动时
  `register_chinese` + `words::load()`，所有面板自有界面字符串经
  `denial_look::words::tr` / `fill` 输出；`Look::load()` / `SettingsWatch` 更新时
  同步刷新搜索框占位符与窗口标题。Denial 设置 `localization.locale` 优先，未配置时按系统
  locale（中文 → 简体中文，其余英文）。扩展 manifest 自身的名称 / 描述 / 页面文字
  不做自动翻译，由扩展作者提供。
- **文档同步**：更新 `apps/panel/README.md`、`examples/README.md`、
  `packaging/README.md`、metainfo、`docs/reuse.md` 与 ADR 索引；ADR-0010 的结论
  保留为历史，用户级导入与界面安装部分由本 ADR 取代。

## 影响

- 依赖减少：workspace 移除 `ashpd`、`flate2`、`tar`、`zstd`、`xz2`；`tempfile` 仅作为
  `apps/panel` 的 dev-dependency 用于测试。`Cargo.lock` 同步更新。
- 测试：更新 CLI 测试（拒绝 `--install` / `--remove`）、发现测试（不再测试删除用户
  扩展）；新增词表完整性测试（`denial_look::words::faults`）。移除归档解析测试。
- 已知限制：没有面板内安装入口，试用示例包必须走 `PKGBUILD` / `debian/` 配方或
  测试时手动复制到临时 `$XDG_DATA_HOME`；界面视觉与系统语言切换未做视觉验证。
