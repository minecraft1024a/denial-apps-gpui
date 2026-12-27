# 架构

本仓库的每个组件都是**单进程 Rust + GPUI** 程序：一个二进制，一棵 GPUI 视图树，
直接复用 Denial 的 GPUI fork 与 `denial-apps` 共享库。没有跨语言 bridge，也没有
第二个运行时。

组件按运行阶段分两类：

| 类别 | 位置 | 运行环境 | 典型组件 |
| --- | --- | --- | --- |
| 会话组件 | `apps/<name>/` | 已登录用户的 Denial 会话内，作为普通 Wayland 客户端 | 控制面板、其他应用 |
| 登录前组件 | `greeters/<name>/` | 登录前，由 greetd 以 `greeter` 用户启动 | OOBE 首次启动向导（及配套系统服务）、登录管理器 / greeter |

两类共用同一套目录解剖、配置、主题与 UI 规则；greeter 额外有认证、会话启动和
安全边界要求。

## 1. 目标与非目标

**目标**

- 像 Denial 自带应用（Settings、Welcome、Polkit）一样融入桌面：同一套 Islands
  材料、输入框、图标、动效、insets、性能模型。
- 直接复用 `denial-look` / `denial-look-gpui` / GPUI fork 与桌面服务，不重造。
- 配置 schema 驱动、可热重载、可迁移、快捷键可自定义、手机与桌面一套代码。
- 登录管理器安全、可审计、不碰用户数据，认证只经过 greetd。

**非目标**

- 不实现合成器、shell、面板、启动器（属于 Denial 或 Denial 插件）。
- 不重复 Denial Settings / Welcome / Polkit / 锁屏 / 通知中心 / portal。
- 不支持非 Linux 平台。

## 2. 单进程分层

```text
┌──────────────────────────────────────────────────────────────┐
│ GPUI 视图树（同一进程）                                        │
│   app/          Application / Window、生命周期、单实例、Action  │
│   features/     view / entity / 状态 / 交互                     │
│   ui/           基于 denial-look-gpui 组合的应用内元素           │
│   config/       schema 绑定 + 自动生成的设置页                  │
└───────────────▲──────────────────────────────┬───────────────┘
                │ 直接函数调用 / GPUI Entity      │
┌───────────────┴──────────────────────────────▼───────────────┐
│ 平台与领域层（可测试，不依赖 GPUI 渲染）                        │
│   platform/     SettingsWatch / Look、控制协议、D-Bus、portal、 │
│                 通知、logind、greetd、会话发现                   │
│   config/       加载、校验、迁移、监听、原子写入                 │
│   auth/         （greeter）认证状态机，凭据不落盘、不日志         │
└───────────────▲──────────────────────────────┬───────────────┘
                │                              │
     Denial compositor / shell          D-Bus / portal / 文件系统
     control.sock / settings.json       greetd.sock / logind / XDG
```

### 模块职责

| 目录 | 职责 |
| --- | --- |
| `src/main.rs` | 仅做参数解析、日志初始化、调用 `lib.rs` 的启动入口 |
| `src/app/` | GPUI `Application` / `Window` 创建、窗口选项（透明、无装饰、尺寸）、`zoom_app`、`under_status_bar`、`handle_keyboard_inset`、单实例、Action / KeyBinding 注册、退出 |
| `src/features/<name>/` | 一个功能的 view / entity、状态、事件处理与后台任务；不直接做 D-Bus / 文件 I/O，调用 `platform/` |
| `src/ui/` | 应用内复用元素，只组合 `denial-look-gpui` 与 `denial-look` 的值，不定义新颜色 / 圆角 / 动效 |
| `src/config/` | `config.schema.json` 生成的类型、加载 / 校验 / 迁移 / 热重载、schema 驱动的设置页 |
| `src/platform/` | 设置监听（`denial-look`）、控制协议 v1 客户端、D-Bus / portal / 通知 / logind / 会话发现；用 trait 隔离以便测试 |
| `src/auth/`（greeter） | 认证状态机；只把必要状态交给 UI，凭据只在内存中短暂存在并清零 |
| `src/greetd/`（greeter） | greetd IPC 消息模型与客户端 |

### 硬性边界

- `render()` 及它调用的函数只读取已算好的状态并构建元素；I/O、解析、排序、D-Bus
  都在事件处理或后台任务里完成（见 `AGENTS.md` 1.6）。
- 平台层不依赖 GPUI 的 `Window` / `Context`；GPUI 层通过 entity / channel 接收
  平台事件并 `cx.notify()`。
- 不新增跨进程 bridge；如果某个能力需要独立进程，先写 ADR。

## 3. 启动与生命周期（会话组件）

1. 解析 CLI / 环境（优先级见 `configuration.md`）。
2. 初始化日志（`tracing` 或与 `denial-apps` 一致的日志方式；默认 stderr，
   `RUST_LOG` 控制级别；不输出用户内容或密钥）。
3. 单实例检查：以应用 ID 在会话总线申请名字，或在
   `$XDG_RUNTIME_DIR/denial-<name>/` 加锁；第二实例把参数转交主实例后退出。
4. 加载并校验配置，执行迁移，启动文件监听。
5. 读取 Denial 设置（`denial_look::Look::load()`），启动 `SettingsWatch`。
6. 初始化 GPUI：在创建第一个窗口前调用
   `denial_look_gpui::zoom_app(denial_look::Surface::...)`（不要直接
   `gpui::set_app_zoom`）；创建无客户端装饰、保留 alpha 的窗口。
7. 构建根 view：按需调用 `under_status_bar`、`window.handle_keyboard_inset()` +
   `observe_keyboard_inset`；订阅 `SettingsWatch` 与平台事件。
8. 处理 Action、快捷键、配置 / 主题变更、后台任务结果。
9. 退出：先落盘状态（窗口尺寸等放 state，不写进 config），再退出 GPUI。

启动失败要有明确退出码与可读错误（配置迁移失败、单实例冲突、Wayland 连接失败、
主题读取失败等），不要留下空白窗口。

## 4. Greeter 运行形态

登录管理器运行在**用户会话之前**，约束完全不同：

- **启动者**：greetd（`[terminal]` / `[default_session]` 配置）。greetd 以
  `greeter` 用户启动 greeter，并通过 Unix socket（默认 `/run/greetd.sock`，以实际
  配置为准）交换 JSON 消息：`create_session`、`post_auth_message_response`、
  `start_session`、`cancel_session` 等。PAM 与用户切换由 greetd 完成。
- **合成器宿主**：greeter 是 Wayland 客户端，但登录前没有 Denial 会话。它需要
  运行在一个受控的 kiosk / 登录合成器会话里（候选：cage / sway / 专用最小合成器，
  或复用 Denial 的某种登录形态）。**具体选型、以及登录前的软键盘方案，先写
  ADR-0001；在 ADR 之前不要写死某一种宿主。**
- **没有用户会话服务**：不能依赖 `deniald`、shell、portal、通知中心、`settings.json`
  或用户家目录。不能读取其他用户的文件。
- **主题**：没有用户 Denial 设置可读。默认使用 `denial-look` 的默认调色板 / token；
  管理员可以通过系统级配置或系统级 Denial 默认文件
  （`$XDG_CONFIG_DIRS/denial/settings.json`，只读）指定明暗 / 强调色回退。不要
  尝试读取用户家目录里的设置。
- **UI**：仍使用 `denial-look-gpui` 的元素与材料规则；窗口 / layer-shell 形态由
  ADR-0001 决定（桌面全屏窗口或 layer-shell 背景 + 面板）。使用
  `denial-look-gpui::input` 共享文本输入框；没有 Denial shell 时，键盘由 ADR-0001
  选定的方案提供，**不得新写一套键盘**。例外：OOBE 内置自己的 GPUI 软键盘
  （见 ADR-0008，仅 ASCII / 数字 / 符号，无中文 IME），因为登录前宿主尚未落地且
  用户明确授权；其他 greeter 仍须遵守原规则。
- **认证状态机**（`auth/`）：`idle → authenticating → awaiting_message →
  starting_session → done/failed/cancelled`；错误信息来自 greetd / PAM，只显示必要
  内容；超时、取消、多次失败后的提示遵循 greetd 响应。密码只在内存中，尽快清零，
  不进入日志 / 配置 / 崩溃报告 / 任何子进程。
- **用户与会话发现**：用户列表来自 AccountsService（如可用）或只读的
  `/etc/passwd`；隐藏系统账号；显示名、头像按 Denial Polkit 对话框的规则处理。
  会话列表只接受白名单内的 Denial `.desktop`（`Exec=` 指向 `denial-session` 或
  管理员配置的会话）；不接受任意命令。
- **电源操作**：通过 logind（`org.freedesktop.login1`）执行重启 / 关机 / 挂起，
  需要 polkit 授权的操作由系统处理；greeter 不以 root 运行。
- **安全**：不执行来自未认证 UI 的任意命令；不把 greetd socket 暴露给其他进程；
  不保存认证结果；窗口不截屏、不录制；环境变量最小化；禁止 core dump 含凭据
  （或尽快清零 + 关闭相关转储，具体在 ADR-0002 明确）。

### 4.1 OOBE（首次启动向导）

OOBE 是第一个按上述形态落地的登录前组件，位于 `greeters/oobe/`（`denial-oobe`）：

- 五步：欢迎、语言与时区、Wi-Fi、更新、账号；状态机在 `flow.rs`（纯逻辑、可单测），
  GPUI 视图在 `app.rs` / `view.rs`，`render()` 不做 I/O。
- 以 `greeter` 用户运行，通过 `GREETD_SOCK` 与 greetd 交换 JSON；账号创建后
  `create_session` → 回答一次 PAM `secret`（用刚设置的密码）→ `start_session`。
- 特权操作交给随包安装的 root 系统服务 **`org.denialwm.Oobe1`**
  （`greeters/oobe-service/`，`denial-oobe-service`）：服务只接受 `greeter` 用户
  （服务内 uid 校验 + 系统总线策略），接口为 `CreateUser` / `SetLocale` /
  `SetTimezone` / `UpdatePackages` 与 `Progress` 信号，状态词与输入校验在共享 crate
  `crates/denial-greeter-oobe-protocol/`。`SetLocale` 调用
  `org.freedesktop.locale1.SetLocale(["LANG=<locale>"], true)` 设置系统语言（locale1
  接收 `VARIABLE=VALUE` 字符串数组）；OOBE 自身文案在语言步骤立即切换。密码只在
  内存与 D-Bus 消息中，服务经 `chpasswd` 的 stdin 写入，不进入 argv / 日志。
- Wi-Fi 由 OOBE 自己经系统总线调用 NetworkManager 或 iwd（`wifi.rs`），扫描结果按
  SSID 去重并跳过隐藏 / 空名网络，加入前按 SSID 从当前对象树重新解析 AccessPoint
  （列表刷新导致 `not in the scan list` 时重扫重试）；同时读取 `/sys/class/net`
  检测有 carrier 的物理以太网接口（`ethernet.rs`，排除 `usb0` 等 USB gadget），在
  Wi-Fi 步骤显示已连接有线网络；更新步骤在没有已知网络连接（无 Wi-Fi 连接且无
  有线）时直接显示未连接网络。更新由服务
  读取 `/etc/os-release`，直接运行发行版包管理器（pacman / apt-get / dnf / zypper /
  apk / xbps-install）的固定非交互命令，不经过 shell；没有受支持的包管理器时返回
  `unavailable`，更新步骤跳过而不是失败（ADR-0009）。启动包管理器前先检查默认
  路由，没有网络时返回 `offline` 且不启动包管理器，更新步骤显示未连接网络并可
  重试或跳过。更新输出以 `output <line>` 经 `Progress` 信号流式发回，OOBE 更新
  步骤的可折叠“命令输出”框用虚拟列表显示。
- 与 Denial Welcome 并存、不重叠（ADR-0003）；登录前合成器宿主仍待 ADR-0001。
- 内置 GPUI 软键盘（ADR-0008）：字段聚焦时从窗口底部滑入，覆盖 ASCII / 数字 / 符号
  与 Shift / Backspace / Enter / 符号层，没有中文 IME；不依赖宿主提供 OSK，并把
  内置 OSK 高度接入键盘避让。启动时读取 `/sys/class/input`，检测到物理键盘时默认
  不自动弹出。输入框旁不再有键盘按钮，窗口底部有一条 Android 风格的悬浮手势条
  （普通页面与弹窗之上都显示），从手势条上滑并在任意步骤打开键盘；键盘拉起时同一
  条手势条随面板升到键盘顶部成为顶部手势栏，下拉关闭键盘；没有字段的步骤打开为空
  键盘。配置 `keyboard.show_osk` 可覆盖为 `auto` / `always` / `never`。键盘也照
  Denial 的边缘面板操作：从底部手势区上滑打开（拖过 86 lp 或快速上滑），从键盘顶部
  handle 下拉关闭，拖拽时面板跟随手指；按键有按压高亮、accent 发光、边框与轻微回弹。
  触屏与鼠标都可以这样拉动面板。这是“禁止内嵌 OSK”规则在 OOBE 的例外。
- 账号步骤：用户名与显示名各有一行用途说明（用户名用于登录并作为主目录名；显示名
  可选，是登录界面与应用显示的名字，留空时 `useradd` 不带 `--comment`，账号只显示
  用户名）。密码字段（用户密码、重复、root 密码、重复、Wi-Fi 密码）的输入框内有一个
  眼睛按钮，可在圆点与明文之间切换，且不抢焦点；切换步骤、创建账号后或换一个网络时
  自动恢复掩码。
- 界面语言：语言步骤切换 English / 简体中文时立即更新全部文案、步骤条、输入框
  占位符、内置 OSK 的 `Enter` 与欢迎页问候，无需重启；同时通过 `SetLocale` 设置
  系统语言。

## 5. 界面与材料

遵循 Denial 的 `docs/MOBILE_APP_MATERIALS.md`、`docs/GLASS_UI_DESIGN_SKILL.md` 与
`denial-apps/AGENTS.md`。实现要点：

- **取值**：`denial_look::Look` 提供调色板、圆角、间距、玻璃 alpha、阴影、动效、
  移动端 token；应用里不出现硬编码颜色 / 圆角 / alpha / 时长。
- **材料选择顺序**：Bare（头像、图片、媒体、spinner）→ Island（长文本、可操作
  行、表单、对话框）→ Glass group（固定导航与命令）→ Chip（短标签、状态、分组
  名）。都不符合就放进 island。具体填充 / 圆角 / 边缘 / 阴影规则以
  `MOBILE_APP_MATERIALS.md` 与 `denial-look-gpui` 为准。
- **元素**：用 `denial-look-gpui` 的 `island()`、`island_run()`、`glass_group()`、
  `glass_island()`、`chip()`、`modal_island()`、`modal_sheet()`、`modal_layer()`、
  `control_fill()`、`control_radius()` 等，不重复写填充 / 边缘 / 阴影。
- **窗口背景**：`denial_look_gpui::backing(&look)`；窗口不声明 opaque region；
  桌面模糊由 Denial 合成器提供；应用内需要模糊的组（玻璃组、带发送按钮的输入框、
  tab bar）用 GPUI fork 的 `Styled::backdrop_blur`（等价于 Flutter 的
  `BackdropFilter`），不要自己画壁纸或截图。
- **弹层**：对话框、sheet、picker 一律 `modal_island` 放在 `modal_layer` 上，
  不用普通 `island` 盖在页面上（普通 island 是烟玻璃，会让下面的滚动穿透）。
- **动效**：`denial_look_gpui::motion` 的 `drive`、`Presence`、`Shake`、`Pulse`、
  `Blink` 与 `denial_look` 的 `Tween` / `Spring`；遵守 reduced motion（tween /
  spring 首帧完成，无 stagger）。只在东西移动时请求帧。
- **字体与缩放**：`denial_look::app_zoom` / `denial_look_gpui::zoom_app`；字体
  `Look::font_family`；界面缩放与 Denial 一致，不写死字号体系。
- **本地化**：`denial_look::words` 与 `denial_look_gpui::say`；文案按 Denial 语言
  设置显示，不硬编码单一语言。
- **宽窗口（桌面）**：沿用 Settings 的响应式规则：列表在左、页面在右（有宽度上限），
  窄窗口切换为单栏；手机（`DENIAL_SHELL_PROFILE=mobile`）使用 Islands 布局与
  `under_status_bar`。同一套 view，不分叉两套 UI。

## 6. 输入与 insets

背景见 Denial 的 `docs/TEXT_INPUT_POLICY.md`、`docs/MOBILE_APP_INSETS.md`、
`docs/protocol/text-input-v3.md`。

- **文本输入**：统一用 `denial_look_gpui::input` 的共享文本输入框（已处理 IME、
  surrounding text、选择 / 光标、密码圆点等）；它走 GPUI fork 的 Wayland
  text-input-v3，Denial OSK 在触摸授权后弹出。不要自己实现输入框或输入法逻辑。
- **软键盘**：不实现、不内嵌键盘；不用 `zwp_virtual_keyboard_v1`；不程序化强制
  弹出。失焦 / hide / 触摸规则由协议与 shell 决定。**唯一例外**：OOBE 在登录前
  没有 shell，按 ADR-0008 内置自己的 GPUI OSK（照 Denial 软键盘实现，仅 ASCII /
  数字 / 符号，无中文 IME）；其他组件仍禁止。
- **dismissed 反馈**：只有需要“拖下键盘后再点同一编辑器仍能弹出”的自定义编辑器
  才绑定 `denial-text-input-panel-v1`，并校验 activation / commit serial。
- **手机键盘避让**：`window.handle_keyboard_inset()` 后在 `cx.observe_keyboard_inset`
  中读取 `window.keyboard_inset()`，按事件里的高度与时长布局；或交给 shell 抬升。
  不要写死 `368` / `30%` / `450ms`。
- **状态栏安全区**：`denial_look_gpui::under_status_bar(window, cx, top)`；它会调用
  `window.handle_system_insets()` 并订阅 `observe_system_insets`。只在需要窗口
  延伸到屏幕顶部时使用。
- **触摸与手势**：依赖 GPUI fork 的触摸 / fling / cancel 修正；不拦截系统边缘
  手势；滚动区域按轴隔离（`.restrict_scroll_to_axis()`）；触摸目标与间距用
  `denial-look` 的移动端 token。
- **物理键盘与快捷键**：GPUI `Action` + `KeyBinding`；绑定来自 action 注册表
  （见 `configuration.md`），不做全局按键抓取。

## 7. 设置集成

- **读取**：`denial_look::settings()` / `Look::load()` 已按“运行时
  `$XDG_RUNTIME_DIR/denial/settings.json` 优先，否则用户文件”的顺序读取；
  `SettingsWatch::new()` 用 inotify 监听原子替换并同时跟随壁纸强调色。变化时重新
  `Look::load()` 并 notify 相关 view，不需要重启。
- **修改**：通过控制协议 v1（`denialctl` 或 `control.sock`）提交，遵循 revision
  校验；不直接编辑 `settings.json`。需要的设置提交 / 查询方法以 Denial 的
  `docs/protocol/control-v1.md` 为准；如果控制协议没有某个写操作，说明该设置不应
  由应用修改，或先在上游补充。
- **不要复制**：明暗、强调色、玻璃、圆角、字体、缩放、语言、reduced motion、
  输入法布局属于 Denial；应用配置只放应用自己的行为。
- **OOBE / Welcome**：Denial Welcome 完成时写 `$XDG_CONFIG_HOME/denial/welcome`，
  每次完整启动以 `--autostart` 启动并在标记存在时直接退出。OOBE 若扩展 / 替代它，
  必须复用同一标记与自启动语义，避免两个向导同时弹出（ADR-0003）。
- **控制面板**：设置页的增补优先考虑是否应该做进 Denial Settings 上游；本仓库的
  面板应聚焦独立场景（如控制中心、系统监视），不重复 Settings 已有页面
  （ADR-0004）。

## 8. 数据与持久化

| 类别 | 位置 | 写入方式 |
| --- | --- | --- |
| 配置（会话组件） | `$XDG_CONFIG_HOME/denial-<name>/config.toml` | 保留注释的 TOML 编辑，临时文件 + 原子重命名 |
| 配置（greeter） | `$XDG_CONFIG_DIRS/denial-<name>/config.toml`（系统级，管理员维护） | 应用只读；CLI / 环境可覆盖 |
| 状态（窗口几何、最近项、会话） | `$XDG_STATE_HOME/denial-<name>/` | 原子写入；损坏时回退默认 |
| 缓存（缩略图、索引） | `$XDG_CACHE_HOME/denial-<name>/` | 可随时删除，不存唯一数据 |
| 运行期（锁、socket） | `$XDG_RUNTIME_DIR/denial-<name>/` | 权限 0700，退出清理 |
| Denial 设置 | `$XDG_RUNTIME_DIR/denial/settings.json` | 只读；修改走控制协议 |
| 认证数据（greeter） | 不落盘 | 只在内存，尽快清零 |

- 路径解析尊重 `XDG_*` 并处理未设置的情况；不把状态写进配置，不把缓存当持久数据。
- 需要数据库时用 SQLite，放状态目录，开启 WAL；迁移带版本号。

## 9. 安全边界

- 所有外部输入（文件、URL、D-Bus、控制协议响应、greetd 消息）按不可信数据校验；
  有大小、路径、编码上限。
- 不拼接 shell 字符串；进程调用用参数数组。
- 不以 root 运行；特权操作走 polkit / portal / logind。唯一例外是 OOBE 的专用
  root 系统服务 `denial-oobe-service`（ADR-0003）：最小接口、只接受 `greeter`
  用户、输入边界校验、凭据不落盘不日志。
- 不保存凭据（greeter 认证输入除外，见第 4 节）；不把密码写进日志 / 配置 / 崩溃
  报告。
- `.desktop` 的 `Exec=` 只指向安装的二进制，不经过 shell。

## 10. 测试接缝

- 平台能力用 trait 隔离：`SettingsSource`、`ControlClient`、`Notifier`、
  `PowerClient`、`GreetdClient`、`UserDirectory`、`SessionCatalog` 等，单元测试注入
  fake。
- 配置：默认值、优先级、非法值回退、未知键保留、迁移链、原子写入、监听防抖。
- 控制协议：请求 / 响应编解码、revision 冲突、错误映射。
- Greeter：认证状态机（消息顺序、取消、超时、失败次数）、会话白名单、用户过滤、
  凭据不落日志测试。
- GPUI view：纯状态 / reducer 可单测；交互与渲染由用户在真实会话中验收；不做
  截图 / golden 视觉验收。
- 集成测试使用临时 `XDG_*` 目录；greeter 集成只在测试机 / VM 上、经用户同意后
  进行。

## 11. 待定决策（落地前写 ADR）

见 [`decisions/README.md`](decisions/README.md)：

- ADR-0001：greeter 的合成器宿主与登录前软键盘方案
- ADR-0002：greeter 的认证 / 会话 / 电源与安全模型
- ADR-0003：OOBE 与 Denial Welcome 的关系
- ADR-0004：控制面板的范围及与 Denial Settings 的边界
- ADR-0005：配置 schema 工具链与设置页生成
- ADR-0006：GPUI fork / `denial-apps` 共享库的依赖固定与本地开发覆盖
- ADR-0007：共享 crate 拆分边界
