# 复用清单：Denial 已经提供了什么

Denial 自带一整套桌面能力，并且把原生应用的共享部分抽成了 Rust 库
（`denial-apps/libraries`）。本仓库的组件必须先查本页，确认能力已经存在就直接复用，
而不是自己实现或引入第三方替代品。

上游路径相对于各仓库的固定 commit（见 [`compatibility.md`](compatibility.md)）：
Denial、`denialwm/denial-apps`、`denialwm/gpui`。

## 1. GPUI fork 与共享库

### 1.1 `denialwm/gpui`

| 项目 | 内容 |
| --- | --- |
| 来源 | <https://github.com/denialwm/gpui>，固定 commit `559328586ce062d375fa6e79be13d8a8468b5ac4` |
| 使用方式 | `gpui` + `gpui_platform = { ..., features = ["wayland"] }` |
| Denial 专属能力 | Wayland 触摸 / fling / cancel 修正、`Window::activate_window_with_token`、键盘 inset、`Styled::backdrop_blur`、字体 fallback 的彩色 emoji / VS16、claimed touch drag 上的 tap、wgpu shader 的 flat varyings 与 shadow / blur 优化、offscreen culling、scroll replay、输入法 surrounding text、`xdg_activation_v1` token（`open_with_system` 转发）等；完整说明见 `denial-apps/apps/phone/Cargo.toml` 的注释 |
| 禁止 | 换回 `zed-industries/gpui` 上游；自行绕过 fork 的 Wayland 能力重写协议层；修改 fork 但不同步上游 / 不记录 commit |

### 1.2 `denial-look`

纯 Rust，不依赖 GPUI（依赖 `async-io`、`libc`、`serde_json`）。

| 能力 | API |
| --- | --- |
| 读取 Denial 设置 | `settings()`：运行时 `$XDG_RUNTIME_DIR/denial/settings.json` 优先，否则用户文件；`Null` 表示没有 |
| 实时监听 | `SettingsWatch::new()`（inotify 监听目录，兼容原子替换；同时跟随壁纸强调色） |
| 当前外观 | `Look::load()` / `Look::from_settings` / `Look::from_settings_and_wallpaper` |
| 调色板 | `palette::DARK` / `LIGHT`、错误色、destructive / call 填充色 |
| 圆角与间距 | `INSET`、`MIN_RADIUS`、`nested_radius`、`Look::group_radius`、`Look::bubble_radius` |
| 材料 alpha | `Look::backing`、`Look::island_fill`、`Look::group_alpha`、`Look::chip_alpha`、`floating` |
| 移动端 token | `mobile`（状态条、手势区、键盘抬升、触摸目标、组 / tab bar / composer 高度、`bottom_inset`、`content_top`、`content_bottom`、`ScrollAway`） |
| 缩放 | `app_zoom`（`apps.scale`）、`Look::font_family` |
| 动效 | `motion`（时长与距离）、`ease_out_cubic`、decelerate、stagger、`Spring` / `springs`、`Look::tween` / `Look::spring`、`Look::reduced_motion` |
| 本地化 | `words`（`translate`、`follow`） |

### 1.3 `denial-look-gpui`

| 能力 | 元素 / API |
| --- | --- |
| 材料 | `island()`、`island_run()`、`glass_group()`、`glass_island()`、`chip()`、`modal_island()`、`modal_sheet()`、`modal_layer()`、`control_fill()`、`control_radius()`、`backing()`、`shadow()` |
| 共享文本输入 | `denial_look_gpui::input`（改编自 Zed GPUI 示例，Apache-2.0 归属见其源码） |
| 图标 | `icon()`、`Icon`、`Assets` |
| 虚拟列表 | `island_list`、`list_state`、`Item`、`Segment`、`grid_row`、`grid_rows`、`grow_count`、`keep_count`、`OVERDRAW` |
| 动效辅助 | `motion::drive`、`Presence`、`Shake`、`Pulse`、`Blink`、`keep_blinking` |
| 窗口适配 | `zoom_app(surface)`、`under_status_bar(window, cx, top)` |
| 文案 | `say()` |

其他共享库（需要时再引入，固定 commit）：`denial-wallpaper`（壁纸设置）、
`denial-contacts`（联系人）、`denial-clock`（闹钟 / 时区）。

### 1.4 依赖方式

- 根 `Cargo.toml` 用 `git = "...", rev = "<commit>"` 固定 `gpui`、`gpui_platform`、
  `denial-look`、`denial-look-gpui`（以及后续按需引入的共享库）。
- `denial-look-gpui` 的 `Cargo.toml` 对 `gpui` 使用仓库外的相对路径
  （`../../../gpui/crates/gpui`），直接作为 git 依赖会报 `no matching package named
  gpui`；根 `Cargo.toml` 必须同时加：

  ```toml
  [patch."https://github.com/denialwm/denial-apps.git"]
  gpui = { git = "https://github.com/denialwm/gpui.git", rev = "<gpui-commit>" }
  ```

  这样 `denial-look-gpui` 与 `gpui_platform` 解析到同一个 GPUI fork commit。
- 本地开发可临时用 `[patch]` 指向本机 checkout（`~/src/gpui`、`~/src/denial-apps`），
  不提交绝对路径；提交前恢复为固定 rev。
- 需要修改共享库时优先向上游提 PR；临时 fork / vendor 必须写 ADR 并记录差异。

## 2. 主题、材料与动效

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | `denial-look`（值）+ `denial-look-gpui`（元素）；Denial 设置中的明暗、强调色（可取自壁纸）、玻璃透明度、圆角、字体、缩放、reduced motion |
| 上游文档 | Denial `docs/MOBILE_APP_MATERIALS.md`、`docs/GLASS_UI_DESIGN_SKILL.md`、`docs/LIQUID_MOTION.md`；`denial-apps/README.md` 的 Motion 一节 |
| 本仓库怎么用 | `Look::load()` 取当前值；`SettingsWatch` 跟随变化并重建 `Look`；界面只用 `denial-look-gpui` 的元素与 `denial-look` 的 token；窗口背景 `denial_look_gpui::backing(&look)`；玻璃组 / 输入框 / tab bar 用 `Styled::backdrop_blur` |
| 禁止 | 硬编码颜色、圆角、透明度、阴影、动画时长；自造模糊 / 玻璃；在应用里画壁纸或截图伪造桌面；把 Denial 主题存进应用配置；轮询设置文件 |

材料选择顺序与规则以 `MOBILE_APP_MATERIALS.md` 为准：Bare → Island → Glass group →
Chip，都不符合就放进 island；运行中的一组（三个以上）island 去掉阴影；控件在
island / group 内只用前景 0.08 填充或透明；错误用文字 + 图标而不是红底；屏幕
从不声明 opaque region。

弹层规则：对话框、sheet、picker 必须是 `denial_look_gpui::modal_island` 放在
`modal_layer` 上；普通 `island` 是烟玻璃，会让下面的滚动穿透，不能用来盖页面。

## 3. 软键盘、文本输入与 insets

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | 内置多布局 OSK（shell 绘制）；Wayland `text-input-v3`；可选 `denial-text-input-panel-v1` dismissed 反馈；`denial-insets-v1`（`denial_insets_manager_v1`、v2 `denial_keyboard_inset_v1`） |
| 上游文档 | Denial `docs/TEXT_INPUT_POLICY.md`、`docs/protocol/text-input-v3.md`、`docs/MOBILE_APP_INSETS.md`、`compositor/protocol/denial-text-input-panel-v1.xml`、`compositor/protocol/denial-insets-v1.xml` |
| 本仓库怎么用 | 文本输入统一用 `denial_look_gpui::input`（GPUI fork 的 IME / text-input-v3，含 surrounding text）；手机键盘避让用 `window.handle_keyboard_inset()` + `observe_keyboard_inset` 读 `window.keyboard_inset()`，按 `inset(height, duration)` 动画；顶部安全区用 `under_status_bar` |
| 禁止 | 实现 / 内嵌 / 打包屏幕键盘、候选栏、按键面板（OOBE 的登录前内置 OSK 例外见 ADR-0008）；用 `zwp_virtual_keyboard_v1` 伪造键盘；无触摸授权时强制弹出；写死键盘高度（`368`）、抬升比例（`30%`）或动画时长（`450ms`）；自己画假状态栏 |

补充规则：

- Denial 的激活策略是“客户端触摸授权”：焦点变化、shell 触摸、显式 hide 会撤销
  授权；空 commit 不消耗授权。应用不要维护“键盘是否可见”的假状态。
- 普通文本输入不需要额外协议。只有需要“拖下键盘后再点同一编辑器仍能弹出”的
  自定义编辑器才绑定 `denial-text-input-panel-v1`，并校验 activation / commit
  serial。
- 登录前的 greeter 没有 Denial shell 的 OSK；其键盘方案见 ADR-0001，优先复用已有
  实现，不新写键盘。**例外**：OOBE 按 ADR-0008 内置自己的 GPUI OSK（仅 ASCII /
  数字 / 符号，无中文 IME），不再依赖宿主 OSK；其他 greeter 仍遵守原规则。

## 4. Denial 设置（读与写）

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | `deniald` 把有效设置（含全部默认值）原子发布到 `$XDG_RUNTIME_DIR/denial/settings.json`；用户文档在 `$XDG_CONFIG_HOME/denial/settings.json`；控制协议 v1 提供设置查询与带 revision 校验的提交；`denial-look` 已封装读取与监听 |
| 上游文档 | Denial `docs/architecture.md`（设置层级与发布）、`docs/DENIALCTL.md`、`docs/protocol/control-v1.md`、`docs/APPLICATION_THEMING.md` |
| 本仓库怎么用 | 读：`denial_look::settings()` / `Look::load()` / `SettingsWatch`；写：控制协议 v1（Rust 直接实现 JSON over Unix socket，或调用 `denialctl`），提交后由 `deniald` 校验并广播 |
| 禁止 | 直接编辑 `~/.config/denial/settings.json`；绕过 revision 校验；读取合成器私有文件；把 Denial 设置复制成应用配置项；自己实现设置同步协议 |

注意：`denial-look::SettingsWatch` 同时跟随壁纸强调色
（`$XDG_STATE_HOME/denial/accent-color-v1`）；应用只要重新 `Look::load()` 就能拿到
新强调色。

## 5. 窗口装饰与启动器入口

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | shell 绘制窗口外框、圆角、标题栏、阴影与焦点态；启动器索引 `.desktop` 与 hicolor 图标 |
| 上游参考 | Denial `plugins/denial_desktop/lib/src/desktop/desktop_window_frame.dart`；`denial-apps/README.md`（图标规范）；`denial-apps/apps/settings`、`apps/polkit`（窗口选项与 `own_dialogs`） |
| 本仓库怎么用 | GPUI 窗口 edge-to-edge、无客户端装饰、保留 alpha；安装 `.desktop`、512px 图标与 AppStream metainfo；`Exec=` 指向安装的二进制 |
| 禁止 | 自绘标题栏 / 窗口按钮 / 阴影；自建应用网格或启动器 |

## 6. 通知

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | 实现 `org.freedesktop.Notifications` 的通知中心（含通知提示扩展） |
| 上游文档 | Denial `docs/NOTIFICATIONS_PLAN.md`、`docs/protocol/NOTIFICATION_HINTS.md` |
| 本仓库怎么用 | 通过 D-Bus 发送标准通知；进度、操作按钮等用标准字段与 Denial 支持的 hints |
| 禁止 | 为系统级事件自造应用内 toast 冒充通知；实现通知守护进程 |

## 7. Portal、文件选择、权限与屏幕共享

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | `xdg-desktop-portal` 路由；`denial-portal` 实现 Settings、Access、RemoteDesktop、Inhibit，并接管 `org.freedesktop.ScreenSaver`；文件选择 / 打开 URI / 屏幕共享走标准 portal 接口（按桌面路由到对应 backend，`denial-apps/apps/polkit` 提供 Denial 自己的文件选择与屏幕共享对话框） |
| 上游文档 | Denial `docs/architecture.md` 的 “Desktop portal”、`docs/SCREEN_CAPTURE.md`；`denial-apps/apps/polkit/README.md` |
| 本仓库怎么用 | 系统文件选择 / 保存用 FileChooser portal；打开外部链接用 OpenURI；屏幕捕获用 ScreenCast；需要用户授权时用 Access / polkit；远程输入用 RemoteDesktop |
| 禁止 | 自写系统文件对话框；直接抓屏；绕过 portal 读取其他应用数据；自己弹密码 / PIN 框 |

## 8. 权限确认与认证

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | Denial polkit agent 与各类对话框（`denial-polkit-agent`、`--prompt`、`--access`、`--app-chooser`、`--file-chooser`、`--screen-share`）；锁屏与解锁认证由 shell / `deniald` 负责 |
| 上游文档 | `denial-apps/apps/polkit/README.md`、Denial `docs/architecture.md`、`docs/SESSION_STARTUP.md`（`--start-locked` 与 PAM） |
| 本仓库怎么用 | 需要特权操作时发起 polkit 请求；需要确认时走 portal Access；需要登录认证时由 greetd 处理（greeter 自身不实现 PAM） |
| 禁止 | 在应用里实现密码 / PIN 输入弹窗（greeter 的登录输入除外）；保存用户密码；自行提权；以 root 运行 greeter |

## 9. Denial 控制协议与 `denialctl`

| 项目 | 内容 |
| --- | --- |
| Denial 提供 | 控制协议 v1：Unix socket `$XDG_RUNTIME_DIR/denial/control.sock`（`DENIAL_SOCKET` 可覆盖），一行 JSON 请求 / 一行 JSON 响应；`denialctl` CLI 与 `--json` 输出；覆盖输出、窗口、设置、快捷键、键盘、触控板、音频、亮度、颜色、UI 开发等 |
| 上游文档 | Denial `docs/DENIALCTL.md`、`docs/protocol/control-v1.md` |
| 本仓库怎么用 | 查询输出、窗口、设置、快捷键等 Denial 状态；提交 Denial 设置修改；执行 Denial 公开的控制操作；Rust 侧实现该 JSON 协议或调用 `denialctl --json` |
| 禁止 | 访问合成器内部 socket / 状态；假装 Denial 是 Sway / Hyprland / Niri；用私有 D-Bus 接口替代已公开的控制协议 |

## 10. 已有组件：不要重复实现

| 组件 | 上游位置 | 与本仓库的关系 |
| --- | --- | --- |
| Settings | `denial-apps/apps/settings`，`denial-settings` | 桌面设置的主入口；控制面板只做补充或独立场景，不重复已有页面（ADR-0004） |
| 可扩展面板 | 本仓库 `apps/panel`（`denial-panel`、`denial-panel-js`） | 默认无内置页面，只承载包管理器安装的声明式扩展页面（pacman / apt，无面板内安装入口）；脚本提供者只支持独立的 QuickJS helper 进程（`denial-panel-js`，JSON over stdin/stdout），面板进程不内嵌运行时，宿主 API 显式提供 `panel.run`（无 shell）、`storage`、`paths`、`getenv`、`readText` / `readFile` / `writeFile`、日志与 `console`；界面语言经 `denial_look::words` 跟随 Denial / 系统 locale，扩展 manifest 与脚本页面支持语言映射对象、脚本请求带 `language`；滑块拖拽连续、开关 / 分段选择使用 `denial_look_gpui::motion` 弹簧；声明式控件包含 toggle / choice / slider / curve（多段 EQ 曲线，可选联动滑条）/ slider-list（同卡片多行滑条）/ text（复用 `denial_look_gpui::input` 共享文本输入）/ action / info；不接管 Settings 已有页面，也不修改 Denial 设置（ADR-0010、ADR-0011、ADR-0012、ADR-0013、ADR-0014、ADR-0015） |
| Welcome（首次启动向导） | `settings --welcome`，`denial-apps/apps/settings/src/settings/welcome.rs`、`src/welcome.rs`；文档 `docs/WELCOME_APP.md` | 写 `$XDG_CONFIG_HOME/denial/welcome`，每次启动以 `--welcome --autostart` 拉起；OOBE 必须先确定与它的关系（ADR-0003），不得同时运行两个向导 |
| Polkit agent / Access / AppChooser / FileChooser / ScreenShare 对话框 | `denial-apps/apps/polkit` | 直接复用，不在本仓库重写 |
| 锁屏 / 解锁 / 认证 | Denial shell + `deniald`（`--start-locked`、`denial-pin` PAM） | 登录后的认证由桌面负责；greeter 只处理登录前的 greetd 认证 |
| 启动器 / 通知中心 / 快速设置 / 锁屏 | Denial shell（Flutter） | 本仓库不替换 shell；需要改 shell 属于 Denial 插件 / 上游 |
| 插件管理 | `denial-plugin-manager` / `denial-plugins` | 不重写 |
| 壁纸 / 联系人 / 时钟等数据 | `denial-wallpaper`、`denial-contacts`、`denial-clock` | 需要时固定 commit 复用共享库，不重写 D-Bus 代理与数据模型 |

## 11. 登录管理器（greeter）可复用的部分

| 需求 | 来源 | 用法 |
| --- | --- | --- |
| 认证与会话启动 | greetd（`greetd(5)` / `greetd-ipc(7)`） | 通过 Unix socket 发送 `create_session` / `post_auth_message_response` / `start_session` / `cancel_session`；PAM 由 greetd 负责 |
| 会话列表 | XDG 数据目录的 `wayland-sessions/*.desktop` | 过滤白名单，只暴露 Denial 会话（`Exec=` 指向 `denial-session` 或管理员配置） |
| 用户列表 | AccountsService（`org.freedesktop.Accounts`）或只读 `/etc/passwd` | 过滤系统账号；显示名 / 头像规则参考 `denial-apps/apps/polkit` |
| 电源操作 | logind（`org.freedesktop.login1`） | 重启 / 关机 / 挂起；polkit 由系统处理 |
| 主题与 UI | `denial-look` + `denial-look-gpui` | 无用户设置时用默认调色板 / 系统级 Denial 默认值；同样的 Islands 材料与控件 |
| 文本输入 | `denial_look_gpui::input` | 走 GPUI fork 的 text-input-v3 / IME |
| 合成器宿主与软键盘 | **上游未提供登录前方案**；OOBE 内置 GPUI OSK（ADR-0008） | 合成器宿主由 ADR-0001 决定；登录管理器仍须复用已有 OSK，不得直接新写一套键盘；OOBE 的例外见 ADR-0008 |
| OOBE 特权操作 | 本仓库 `greeters/oobe-service/`（`org.denialwm.Oobe1`） | 只接受 `greeter` 用户；创建首个用户、locale / timezone、运行发行版包管理器更新；状态词与校验来自 `crates/denial-greeter-oobe-protocol`（ADR-0003） |
| 包更新 | 各发行版包管理器（`pacman` / `apt-get` / `dnf` / `zypper` / `apk` / `xbps-install`） | 仅由 OOBE 系统服务以 root 调用固定非交互命令，不经过 shell；不依赖 `org.denialwm.Packages1` 或 `denial-packages`（ADR-0009） |

## 12. 什么不属于本仓库

- **Shell 插件**（顶栏、任务栏、启动器、桌面小组件、锁屏样式等）：属于 Denial
  插件体系，见 Denial 的 `docs/PLUGIN_DEVELOPMENT.md`、`docs/CUSTOM_SHELLS.md`。
- **Flutter shell / 插件**：使用 Flutter + `denial_flutter_sdk`，不属于本仓库
  （本仓库是 GPUI）。
- **Denial 自带应用的修改**：优先在 `denialwm/denial-apps` 上游完成，再在本仓库
  升级共享库基线。
- **合成器 / 桌面服务**：不 fork、不 patch Denial。

## 13. 新增依赖流程

1. **先查**：本页、`denial-apps` 共享库、GPUI fork、现有 `crates/`、workspace
   依赖。
2. **证明必要**：写清现有能力为什么不够用；优先复用或扩展共享 crate。
3. **检查许可**：必须与 GPL-3.0-or-later 兼容；记录归属。
4. **锁定版本**：Cargo 用精确版本或 git `rev`；不使用浮动分支；提交 `Cargo.lock`。
5. **登记**：更新本页“已引入的第三方依赖”表，说明用途、版本、许可、替代方案。
6. **验证**：跑完 `docs/development.md` 的检查清单。

### 已引入的第三方依赖

| 依赖 | 位置 | 版本 / commit | 用途 | 许可 |
| --- | --- | --- | --- | --- |
| `zbus` | workspace（`greeters/oobe`、`greeters/oobe-service`） | `5.19` | 系统总线客户端 / 服务（OOBE 服务、Wi-Fi、systemd locale / timezone） | MIT |
| `toml` | workspace（`greeters/oobe`、`apps/panel`） | `0.9` | 解析配置 `config.toml` | MIT OR Apache-2.0 |
| `futures-lite` | workspace（两个组件） | `2.6` | 异步 future / stream 组合 | Apache-2.0 OR MIT |
| `async-channel` | workspace（两个组件） | `2.5` | 后台任务与 UI 之间的事件通道 | Apache-2.0 OR MIT |
| `async-io` | workspace（`greeters/oobe`） | `2.6` | 异步 I/O（复用 `denial-look` 同一版本） | Apache-2.0 OR MIT |
| `serde` / `serde_json` | workspace（`greeters/oobe`、`apps/panel`） | `1` | greetd IPC 的 JSON 消息、扩展 manifest 与 `values.json` | MIT OR Apache-2.0 |
| `log` | workspace（两个组件） | `0.4` | stderr 日志，不记录凭据 | MIT OR Apache-2.0 |
| `libc` | workspace（`greeters/oobe-service`、`apps/panel`） | `0.2` | 启动时 `geteuid()` 检查 root；面板终止脚本进程组（`kill(-pgid)`）与设置 glibc 分配器 arena 上限 | MIT OR Apache-2.0 |
| `tempfile` | workspace（`apps/panel` 的 dev-dependency） | `3.27` | 测试用临时隔离目录 | MIT OR Apache-2.0 |
| `rquickjs`（含 `rquickjs-core` / `rquickjs-sys`） | workspace（`apps/panel` 的 `denial-panel-js` helper） | `0.15.0`（`=0.15.0`，`Cargo.lock` 锁定） | 独立 QuickJS helper 子进程执行 JavaScript 脚本提供者；编译 QuickJS-NG C 源码，`denial-panel` 主二进制不链接 | MIT |

`rquickjs` 的替代方案评估见 [ADR-0011](decisions/0011-panel-quickjs-helper.md)：面板
内嵌 QuickJS 会破坏进程隔离；要求系统 Node.js / Deno 依赖过重且暴露过多标准库；
Boa 依赖多且没有直接内存上限，Rhai / mlua 不是 JavaScript，Duktape 绑定维护不足，
V8 / wasm 运行时过重。因此只在独立 helper 中使用 `rquickjs`，并登记其 QuickJS-NG
C 源码归属（MIT）。

共享 crate `crates/denial-greeter-oobe-protocol` 为仓库内部代码（无第三方依赖），定义
`org.denialwm.Oobe1` 的接口名、状态词与输入校验，OOBE 与服务共用。
