# 复用清单：Denial 已经提供了什么

Denial 的设计原则之一是“No ten-package glue stack”：软键盘、通知中心、启动器、
锁屏、polkit、portal、设置都由桌面自带。应用开发者必须先查本页，确认能力已经
存在就直接复用，而不是自己实现或引入一个第三方替代品。

本页中的上游路径均相对于 Denial 仓库（基线 commit 见
[`compatibility.md`](compatibility.md)）。相关文档请以该 commit 为准。

## 1. 软键盘与文本输入

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | 内置多布局屏幕键盘（OSK），由 shell 绘制并通过 Wayland `text-input-v3` 与客户端交互 |
| 上游文档 | `docs/TEXT_INPUT_POLICY.md`、`docs/protocol/text-input-v3.md`、`compositor/protocol/denial-text-input-panel-v1.xml` |
| 本仓库怎么用 | 用标准 `text-input-v3` 声明文本输入（Flutter `TextField` / `EditableText` 的标准路径，或由宿主实现 `text-input-v3` 后经 bridge 暴露状态）；在手机触摸场景依赖 Denial 的触摸授权自动弹出 |
| 禁止 | 在应用内实现、内嵌或打包任何软键盘 / 候选栏 / 按键面板；用 `zwp_virtual_keyboard_v1` 伪造键盘；无触摸授权时程序化强制弹出；复制 shell 的键盘代码 |

补充规则：

- Denial 的激活策略是“客户端触摸授权”：焦点变化、shell 触摸、显式 hide 会撤销
  授权；空 commit 不消耗授权。应用不要假设键盘会立即出现，也不要自己维护一份
  “键盘是否可见”的假状态。
- 普通文本输入不需要额外协议。只有需要“用户拖下键盘后再次点击同一编辑器仍能
  弹出”的自定义编辑器，才绑定可选的 `denial-text-input-panel-v1`，并校验
  activation serial 与 commit serial。
- 桌面端（物理键盘）与手机端使用同一输入路径，不写两套。

## 2. 手机 insets 与键盘避让

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | `denial-insets-v1`：`denial_insets_manager_v1`（状态栏安全区、自管理声明）与 v2 的 `denial_keyboard_inset_v1`（键盘高度与动画时长事件） |
| 上游文档 | `docs/MOBILE_APP_INSETS.md`、`compositor/protocol/denial-insets-v1.xml` |
| 本仓库怎么用 | 默认让 shell 抬升窗口；需要应用自己布局时绑定 v2 `get_keyboard_inset(id, surface)`，按 `inset(height, duration)` 移动内容；需要自绘顶部时在首次 buffer commit 前调用 `set_self_managed(surface)` |
| 禁止 | 写死键盘高度（如 `368`）或抬升比例（如 `30%`）、写死动画时长（约 450ms）；自己画假状态栏；在顶部重复叠加系统 inset |

手机端状态条高度、手势区、触摸目标等 token 参考 `denial-look`（Rust）与 Denial
移动端材料文档，不要在各应用里各写一套常量。

## 3. 主题、材料与动效

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | `denial_flutter_sdk` 的 `theme.dart`、`materials.dart`、`tokens.dart`、`motion.dart`、`effects.dart`、`controls.dart` 等；设置文档中的明暗、强调色、玻璃透明度、圆角、字体、缩放、动画减弱 |
| 上游文档 | `docs/APPLICATION_MATERIALS.md`、`docs/GLASS_UI_DESIGN_SKILL.md`、`docs/MOBILE_APP_MATERIALS.md`、`docs/LIQUID_MOTION.md`、`docs/APPLICATION_THEMING.md` |
| 本仓库怎么用 | `DenialApplicationTheme.fromShell(shell)` 获取应用主题；用 `DenialApplicationFrame`、`DenialMaterial`、`DenialContentPane`、`DenialContentSwitcher`、`DenialSurfaceGeometry` 组合界面；语义角色取 SDK 提供的值；动效取 SDK token / 弹簧，尊重 reduced motion |
| 禁止 | 硬编码十六进制颜色、圆角、透明度、阴影、动画时长；自造模糊 / 玻璃背景；在应用里复制壁纸或截图伪造桌面；使用已废弃的 `forWindowSurfaces()` 重映射面板透明度；把用户主题存进应用配置 |

注意：

- `denial_flutter_sdk` 的应用材料 API 在 Denial 中仍标为 “repository-local API
  under active design”。依赖它时锁定 Denial commit，升级时按
  [`compatibility.md`](compatibility.md) 的流程重新验证。
- 应用是透明 / 玻璃窗口时，原生宿主必须保留 alpha、不声明 opaque region；独立
  Rust / GTK runner 在图形启动前禁用 `GL_EXT_shader_framebuffer_fetch`（保留
  `MESA_EXTENSION_OVERRIDE` 的其他项）。
- Denial 的 `denial-apps` 原生应用使用 `denial-look`（GPUI 无关的 Rust crate：
  调色板、`SettingsWatch`、motion/springs、移动端 token）。Rust 宿主需要读取
  Denial 设置或对齐 token 时可以固定 commit 复用 `denial-look` 的纯 Rust 部分；
  **不要** 引入 `denial-look-gpui` 或 GPUI。

## 4. Denial 设置与标准外观

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | 运行中的 `deniald` 把“有效设置文档”（含全部默认值）原子发布到 `$XDG_RUNTIME_DIR/denial/settings.json`；用户文档在 `$XDG_CONFIG_HOME/denial/settings.json`；`denial-portal` 通过 XDG Settings portal 暴露 `org.freedesktop.appearance`（`color-scheme`、`accent-color`） |
| 上游文档 | `docs/architecture.md`（设置层级与发布）、`docs/APPLICATION_THEMING.md`、`compositor/denial-portal` |
| 本仓库怎么用 | 优先读 `$XDG_RUNTIME_DIR/denial/settings.json` 并监听原子替换；无 Denial 会话时回退读用户配置或 portal；普通 Wayland 应用同时遵守 Settings portal 的明暗与强调色 |
| 禁止 | 写回 Denial 设置；读取合成器私有文件；把主题 / 玻璃 / 字体 / 缩放 / 语言 / reduced motion 复制成应用配置项；自己实现设置同步协议 |

## 5. 窗口装饰与启动器入口

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | shell 绘制窗口外框、圆角、标题栏、阴影与焦点态；启动器索引 `.desktop` 文件与 hicolor 图标 |
| 上游文档 / 代码 | `plugins/denial_desktop/lib/src/desktop/desktop_window_frame.dart`、`packages/denial_flutter_sdk/lib/src/launcher/`、`denial-apps/README.md`（图标规范） |
| 本仓库怎么用 | 内容 edge-to-edge；安装 `.desktop`、512px 图标与 AppStream metainfo；`Exec=` 指向 `denial-<app>` |
| 禁止 | 自绘标题栏 / 窗口按钮 / 阴影；Flutter 默认 Linux runner 的 GTK header bar 必须关闭；自建应用网格或启动器 |

## 6. 通知

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | 实现 `org.freedesktop.Notifications` 的通知中心（含通知提示扩展） |
| 上游文档 | `docs/NOTIFICATIONS_PLAN.md`、`docs/protocol/NOTIFICATION_HINTS.md` |
| 本仓库怎么用 | 通过 D-Bus 发送标准通知；进度、操作按钮等用标准字段与 Denial 支持的 hints |
| 禁止 | 为系统级事件自造应用内 toast 冒充通知；实现通知守护进程 |

## 7. Portal、文件选择、权限与屏幕共享

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | `xdg-desktop-portal` 路由；`denial-portal` 实现 `org.freedesktop.impl.portal.desktop.denial` 的 `Settings`、`Access`、`RemoteDesktop`；文件选择、打开 URI、屏幕共享等走标准 portal 接口（按桌面路由到对应 backend） |
| 上游文档 | `docs/architecture.md` 的 “Desktop portal”、`docs/SCREEN_CAPTURE.md` |
| 本仓库怎么用 | 系统文件选择 / 保存用 FileChooser portal；打开外部链接用 OpenURI；屏幕捕获用 ScreenCast；需要用户授权时用 Access / polkit；远程输入用 RemoteDesktop |
| 禁止 | 自写系统文件对话框；直接抓屏；绕过 portal 读取其他应用数据；自己弹密码 / PIN 框 |

## 8. 权限确认与认证

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | Denial polkit agent（`denial-polkit-agent`）与 portal Access 对话框；锁屏与认证由桌面负责 |
| 上游文档 | `denial-apps/apps/polkit/README.md`、`docs/architecture.md` |
| 本仓库怎么用 | 需要特权操作时发起 polkit 请求；需要确认时走 portal Access；应用自身永远不以 root 运行 |
| 禁止 | 在应用里实现密码 / PIN 输入弹窗；保存用户密码；自行提权 |

## 9. Denial 控制协议与 `denialctl`

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | 控制协议 v1：Unix socket `$XDG_RUNTIME_DIR/denial/control.sock`（`DENIAL_SOCKET` 可覆盖），一行 JSON 请求 / 一行 JSON 响应；`denialctl` CLI 与 `--json` 输出 |
| 上游文档 | `docs/DENIALCTL.md`、`docs/protocol/control-v1.md`、`compositor/src/bin/denialctl` |
| 本仓库怎么用 | 查询输出、窗口、设置、快捷键等 Denial 状态；执行 Denial 公开的控制操作；Rust 侧可直接实现该 JSON 协议，或调用 `denialctl --json` |
| 禁止 | 访问合成器内部 socket / 状态；假装 Denial 是 Sway / Hyprland / Niri；用私有 D-Bus 接口替代已公开的控制协议 |

## 10. 共享模型、协议与 SDK

| 来源 | 提供 | 用法 |
| --- | --- | --- |
| `denial/packages/denial_sdk` | 纯 Dart 模型：`DesktopApp`、`DenialWindowAction`、系统状态模型、`@Plugin()` 声明注解 | 需要这些共享模型时依赖它，不复制类型 |
| `denial/packages/denial_flutter_sdk` | Flutter 契约与展示原语：平台 bridge、状态、服务、主题、材料、控件、启动器契约 | Flutter UI 的首选依赖 |
| `denial/protocol/generated/dart` | 生成的 `denial_wire_protocol`（FlatBuffers） | 需要与 Denial 线协议交互时复用 |
| `denial-apps/libraries/denial-look` | 纯 Rust 的调色板、`SettingsWatch`、motion / springs、移动端 token | 固定 commit 复用纯 Rust 部分；不引入 GPUI |
| `denial-apps/libraries/denial-wallpaper` | 壁纸设置的纯函数与 D-Bus 代理 | 仅当应用确实需要读写壁纸设置时复用 |

依赖方式：

- Dart：在 `pubspec.yaml` 中锁定 Denial commit（git 依赖）或使用与已安装 Denial
  匹配的版本；本地开发用不提交的 `pubspec_overrides.yaml` 指向 Denial checkout。
  禁止在提交的 `pubspec.yaml` 中写绝对路径。
- Rust：在 workspace `Cargo.toml` 中用 `git = "...", rev = "<commit>"` 固定版本；
  本地调试用 `[patch]` 指向本地 checkout，不提交。
- SDK 版本号目前是源码元数据（`0.0.0`），不是 semver 承诺；兼容性以 Denial
  commit 为准。

## 11. 什么不属于本仓库

- **Shell 插件**（顶栏、任务栏、启动器、桌面小组件、锁屏样式等）：属于 Denial
  插件体系，见 Denial 的 `docs/PLUGIN_DEVELOPMENT.md`、`docs/CUSTOM_SHELLS.md`。
  不要用普通应用去冒充 shell 组件。
- **GPUI 原生应用**（Settings、Files、Gallery 等）：属于
  `denialwm/denial-apps`，不要在本仓库重复实现或引入 GPUI。
- **合成器 / 桌面服务**：不 fork、不 patch Denial。确实需要改桌面时，先向用户
  说明并单独在 Denial 仓库处理。

## 12. 新增依赖流程

1. **先查**：本页、Denial 源码、现有 `crates/` 与 `packages/`、workspace 依赖。
2. **证明必要**：写清现有能力为什么不够用；优先复用或扩展共享 crate / package。
3. **检查许可**：必须与 GPL-3.0-or-later 兼容；记录归属。
4. **锁定版本**：Cargo 用精确版本或 `rev`；pub 用 caret 范围并提交 lockfile；不
   使用浮动分支。
5. **登记**：更新本页“已引入的第三方依赖”表，说明用途、版本、许可、替代方案。
6. **验证**：跑完 `docs/development.md` 的检查清单。

### 已引入的第三方依赖

| 依赖 | 位置 | 版本 | 用途 | 许可 |
| --- | --- | --- | --- | --- |
| （暂无） | | | | |
