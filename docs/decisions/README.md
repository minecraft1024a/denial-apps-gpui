# 架构决策记录（ADR）

重要且不容易回退的技术选择写成短 ADR，放在本目录：
`NNNN-<kebab-topic>.md`，编号从 `0001` 递增，不复用。已接受的 ADR 不修改结论；
结论变化时新建一份并标注取代关系。

## 模板

```markdown
# NNNN. <标题>

- 状态：提议 / 已接受 / 已被 NNNN 取代
- 日期：YYYY-MM-DD
- 相关：[链接到文档 / issue]

## 背景

要解决什么问题，有哪些约束（Denial 能力、GPUI / 共享库、性能、安全、许可）。

## 选项

1. 方案 A：做法、优点、缺点
2. 方案 B：做法、优点、缺点
3. 方案 C：……

## 决定

选择哪个方案，为什么。

## 影响

- 对目录 / 依赖 / 配置 / 协议的影响
- 需要同步更新的文档与检查
- 已知风险与后续工作
```

## 已登记的待定决策

以下决策在对应组件落地前必须完成：

- `0001-greeter-compositor-and-osk.md`：greeter 的合成器宿主（cage / sway / 专用
  最小合成器 / 复用 Denial 登录形态）与登录前软键盘方案（如何复用已有 OSK 而不是
  新写键盘）；OOBE 的内置 OSK 例外见 0008。
- `0002-greeter-auth-session-security.md`：greeter 的认证与会话模型（greetd IPC
  边界、PAM 由 greetd 处理、会话白名单、用户发现、logind 电源、凭据生命周期与
  清零、崩溃转储 / 日志安全、最低 greetd 版本）。
- `0003-oobe-vs-welcome.md`：已决定，见 [0003-oobe-vs-welcome.md](0003-oobe-vs-welcome.md)
  ——OOBE 是 greetd greeter，与 Welcome 并存不重叠；特权操作走 `org.denialwm.Oobe1`
  系统服务；包更新后端已由 0009 取代。
- `0004-control-panels-scope.md`：控制面板的范围及与 Denial Settings 的边界（哪些
  面板做在本仓库、哪些应提交到 `denial-apps/apps/settings` 上游）。
- `0005-config-schema-toolchain.md`：配置 schema 格式、`build.rs` 生成 Rust 类型
  与 GPUI 设置页的方案。
- `0006-gpui-and-shared-libs-pinning.md`：`denialwm/gpui` 与 `denial-apps` 共享库的
  固定方式、本地覆盖方式与升级节奏。
- `0007-shared-crate-boundaries.md`：第一批共享 crate（config / config-gpui /
  platform / greetd 等）的拆分与命名边界。
- `0008-oobe-builtin-osk.md`：已决定，见 [0008-oobe-builtin-osk.md](0008-oobe-builtin-osk.md)
  ——OOBE 内置 GPUI 软键盘（照 Denial 软键盘实现，仅 ASCII / 数字 / 符号，无中文
  IME），作为“禁止内嵌 OSK”规则的例外；不再依赖宿主提供 text-input-v3 OSK。
- `0009-oobe-distro-package-managers.md`：已决定，见
  [0009-oobe-distro-package-managers.md](0009-oobe-distro-package-managers.md)
  ——OOBE 更新由系统服务直接调用各发行版的包管理器（pacman / apt-get / dnf /
  zypper / apk / xbps-install），彻底移除对 `org.denialwm.Packages1` 与
  `denial-packages` 的依赖。
- `0010-extensible-panel.md`：已决定，见
  [0010-extensible-panel.md](0010-extensible-panel.md)
  ——`denial-panel` 是默认无内置页面的设置风格外壳，内容由声明式
  `extension.json` 扩展包（pacman `.pkg.tar.zst` / apt `.deb`，安装到
  `/usr/share/denial-panel/extensions/<id>/`）提供；动态页面与动作逻辑由脚本
  提供者（JSON over stdin/stdout）提供，面板不内嵌运行时、不加载原生代码；动作
  直接执行绝对路径程序且不经 shell；可选的 `--install` 用户级导入按不可信输入
  校验并只写用户目录（该用户级导入与界面安装入口已由 0012 取代）。脚本提供者的
  外部解释器形式已由 0014 删除，只保留 QuickJS。
- `0011-panel-quickjs-helper.md`：已决定，见
  [0011-panel-quickjs-helper.md](0011-panel-quickjs-helper.md)
  ——JavaScript 脚本提供者使用独立的 `denial-panel-js` QuickJS helper 子进程
  （`rquickjs 0.15.0`），面板保持外部进程 JSON 协议与进程组超时 / 输出上限，
  不链接 QuickJS；helper 配置内存 / 栈 / 时间限制，只暴露显式 `panel` 宿主 API。
  外部解释器形式与初始宿主 API 已由 0014 扩展 / 取代。
- `0012-panel-package-manager-only.md`：已决定，见
  [0012-panel-package-manager-only.md](0012-panel-package-manager-only.md)
  ——部分取代 0010：删除 `--install` / `--remove`、界面安装 / 移除按钮、portal
  `FileChooser` 与归档解析依赖，只保留 pacman / apt 包管理器安装；空状态居中；
  界面文字经 `denial_look::words` 跟随 Denial 语言 / 系统 locale。
- `0013-panel-i18n-and-control-motion.md`：已决定，见
  [0013-panel-i18n-and-control-motion.md](0013-panel-i18n-and-control-motion.md)
  ——部分取代 0012 中“扩展 manifest 文字不做自动翻译”的说明：扩展文本字段与脚本
  `describe` 页面支持字符串或语言映射对象，脚本请求带 `language` / QuickJS
  `panel.language`；滑块拖拽改为全分辨率连续跟随、松手按 `step` 提交，开关与分段
  选择使用共享 `denial_look_gpui::motion` 弹簧动效对齐 Settings。
- `0014-panel-quickjs-only-scripts.md`：已决定，见
  [0014-panel-quickjs-only-scripts.md](0014-panel-quickjs-only-scripts.md)
  ——部分取代 0010 / 0011：彻底删除外部解释器脚本提供者，`script` 只接受
  `{ "engine": "quickjs", "entry": "..." }`；QuickJS 新增 `panel.run` 选项、
  `panel.storage`、`panel.getenv`、`panel.paths`、`panel.readFile` / `writeFile`、
  `console.*` 与脚本日志转发 / 落盘（0600，256 KiB 轮转）；`action.command` 保持
  直接执行绝对路径程序、不经 shell。
- `0015-panel-curve-slider-list-text.md`：已决定，见
  [0015-panel-curve-slider-list-text.md](0015-panel-curve-slider-list-text.md)
  ——在 `schema_version = 1` 下新增 `curve`（多段对数频率曲线，可选
  `showRows` 联动滑条）、`slider-list`（同一卡片内的多行数值滑条）与 `text`
  （复用共享 `TextInput` 的单行文本）；值进入现有 `values` 存储与脚本协议，
  动作写回继续校验并在成功后刷新动态 `describe`。
