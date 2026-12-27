# denial-oobe

Denial 的首次启动向导（OOBE）：在设备还没有任何用户时运行，由 greetd 以
`greeter` 用户启动，完成语言与时区、Wi-Fi、软件更新，并创建第一个本地管理员
账号，最后请 greetd 启动新用户的会话。

与 Denial Welcome 的关系见
[`docs/decisions/0003-oobe-vs-welcome.md`](../../docs/decisions/0003-oobe-vs-welcome.md)：
两者并存、不重叠。OOBE 面向“设备还没有用户”的第一次开机；新用户首次登录后，
Denial Welcome 仍会按自己的标记运行。

## 已知限制（请先读）

- **没有实际上机验证**：目前只通过了单元测试与 `--offline` 离线演示，没有在真实
  greetd + PAM + systemd + D-Bus 的测试机或 VM 上跑过完整首次开机，也没有做
  视觉验收。更新后端按发行版选择包管理器，但只在单元测试中验证了命令构造与输出
  解析，尚未在各发行版真实镜像上运行。请先在可丢弃的 VM / 测试镜像里验证，不要
  直接装到日常系统。
- **内置软键盘（OSK）**：登录前没有 Denial shell，Denial 自带的屏幕键盘不会运行。
  OOBE 自带一个 GPUI 软键盘（`src/app/osk.rs` + `ui/view.rs`），照 Denial
  `ShellOskPanel` 的布局与外观实现，作为窗口底部面板在字段聚焦时滑入，覆盖
  ASCII 字母、数字、符号与常用编辑键（Shift / 锁定 Shift / Backspace / Enter /
  `?123` 符号层），不依赖宿主合成器提供 text-input-v3 屏幕键盘，也不再向宿主
  请求软键盘（字段聚焦时调用 `window.dismiss_virtual_keyboard()` 压住宿主 OSK）。
  这是对 AGENTS.md“禁止实现 / 内嵌 / 打包屏幕键盘”的**例外**，见
  [`docs/decisions/0008-oobe-builtin-osk.md`](../../docs/decisions/0008-oobe-builtin-osk.md)；
  其他组件仍遵守原规则。**带物理键盘的设备默认不自动弹出内置 OSK**：启动时读取
  `/sys/class/input/input*/capabilities/key`，发现同时带字母 / 空格 / 退格 / 回车键
  的实体键盘（排除 `virtual` / `uinput` 等虚拟设备）就关闭自动弹出，物理键盘照常
  输入；内置 OSK 在任意步骤都能打开：窗口底部有一条类似 Android 桌面的手势条
  （悬浮在页面与弹窗之上，始终可见），从手势条处上滑即可拉起并跟随手指动画打开，
  即使检测到物理键盘也能这样唤起；键盘拉起时这条手势条随面板一起升到键盘顶部，
  变成同一个顶部手势栏，下拉即可收起键盘；没有输入框的步骤也能打开，只是按键
  没有目标字段；`never` 模式下手势条与手势都隐藏。
  管理员可用配置 `keyboard.show_osk = "auto" | "always" | "never"` 覆盖默认行为。
  键盘操作照 Denial 的边缘面板：从窗口底部手势区上滑打开（拖过约 86 lp 或快速上滑），
  从键盘顶部 handle 下拉关闭，拖拽时面板跟随手指、handle 加宽并取 accent 色；按键有
  按下高亮、accent 发光与描边，释放后短暂回弹（最短点亮 90 ms、回弹 280 ms），不再
  是“按了没反应”。
  语言步骤切换语言会**立即**更新界面文案、步骤条、占位符与欢迎页问候，不需要重启
  （内置 OSK 文案、`Enter` 等也跟随切换）；同时调用系统服务设置系统语言
  （`org.denialwm.Oobe1` 的 `SetLocale` 转成 `locale1.SetLocale(["LANG=<locale>"], true)`）。
  **已知限制**：没有中文 / 日文等输入法（登录前没有
  fcitx5 与候选栏），显示名只能用 ASCII 输入；输入框仍用
  `denial_look_gpui::input` 共享输入框（Wayland `text-input-v3`），物理键盘与宿主
  键盘同样可用。内置 OSK 只做了单元测试与离线演示，尚未在真实触屏设备上验证。
- **合成器宿主尚未提供**：`denial-oobe` 是 Wayland 客户端，只需要一个 Wayland
  display；`packaging/greetd.toml` 里的 `denial-greeter-host` 是 ADR-0001 的宿主
  入口占位，本仓库不提供。移植方需要自备登录前 Wayland 宿主（或临时用
  cage / sway 等，自行承担风险）。

## 步骤

| 步骤 | 做什么 | 依赖 |
| --- | --- | --- |
| 欢迎 | 页面正中显示当前系统语言的问候，其他语言在周围环上向外扩散、淡出并瞬移成别的语言（尊重 reduced motion），介绍将要设置的内容 | 无 |
| 语言与时区 | 选择界面语言（English / 简体中文）与时区，立即调用系统服务设置系统语言与系统时区 | `org.denialwm.Oobe1` → `org.freedesktop.locale1.SetLocale(["LANG=<locale>"], true)` / `timedate1.SetTimezone` |
| Wi-Fi | 显示已连接的有线网络（读取 `/sys/class/net` 的物理以太网接口与 carrier，排除 USB gadget 接口）；扫描并加入 Wi-Fi，按 SSID 去重并忽略隐藏 / 空名网络；开放网络直接加入，加密网络在密码 sheet 中输入；加入前按 SSID 重新解析当前 AccessPoint 路径，扫描列表过期时重新扫描重试 | NetworkManager 或 iwd（系统总线）；有线检测读取 sysfs，无 Wi-Fi 管理器时也有效 |
| 更新 | 由用户决定“立即更新”或“暂时跳过”；没有已知网络连接（既无已加入的 Wi-Fi 也无有线连接）时页面直接显示“未连接网络”，只提供重试 / 跳过；开始后由系统服务再次检查默认路由、检测发行版并调用其包管理器升级；页面下方有可展开 / 收起的“命令输出”框，显示固定命令与包管理器输出 | `org.denialwm.Oobe1` → 发行版包管理器（pacman / apt-get / dnf / zypper / apk / xbps-install）；没有网络时显示“未连接网络”且不启动包管理器；没有受支持的包管理器时显示“不可用”并允许继续（ADR-0009） |
| 账号 | 创建第一个本地用户（用户名、显示名、密码、登录 shell、附加组），用户名与显示名各有用途说明（用户名用于登录并作为主目录名，显示名可选），密码框内有眼睛按钮可切换明文 / 掩码，用户密码与可选的 root 密码分两块显示，然后启动会话 | `org.denialwm.Oobe1` + greetd IPC |

配置可以关闭除账号外的任意步骤（见下）；账号步骤不能关闭。

## 运行方式

- greetd greeter，二进制 `/usr/bin/denial-oobe`，以 `greeter` 用户运行，**永不**
  以 root 运行。
- 通过环境变量 `GREETD_SOCK` 与 greetd 交换 JSON IPC：`create_session`（可能收到
  一次 PAM `secret` 询问，用账号步骤刚设置的密码回答一次；第二次询问即失败，避免
  重试错误密码）→ `start_session`，命令来自配置 `finish.command`。
- 登录前没有 `deniald`、Denial Settings、控制协议、portal、通知中心或 Denial
  shell；`Look::load()` 取默认调色板，文本输入使用
  `denial_look_gpui::input` 共享输入框（走 GPUI fork 的 Wayland text-input-v3），
  软键盘由 OOBE 内置的 GPUI OSK 提供（见“已知限制”与 ADR-0008）。
- 登录前的合成器宿主属于 ADR-0001（上游 Denial 提供）；本仓库不新写合成器。没有
  宿主时可在任意 Wayland 合成器下以普通窗口运行调试（不接 greetd）。
- 账号步骤创建第一个管理员账号，并可选择设置 root 密码（留空保持 root 锁定）；
  显示名为空时不传 GECOS `--comment`，账号只显示用户名；
  root 密码与新用户密码一样只经内存传给 `org.denialwm.Oobe1`，不落盘、不日志。
- greetd 配置示例见 [`packaging/greetd.toml`](packaging/greetd.toml)。
- 界面按窗口尺寸适配：竖屏 / 窄窗口 / 矮窗口使用移动端边距与底部手势安全区、紧凑步骤条和全宽按钮；同时使用 `under_status_bar` 处理状态栏安全区。
- **触控适配**：所有可点的行与按钮至少 `TOUCH`（48 lp）高；触屏紧凑布局不启用
  sticky hover，只保留按压反馈；滚动区域走 GPUI fork 的触摸 / fling / cancel
  手势（`restrict_scroll_to_axis`、`cull_offscreen`、`replay_scroll`），Wi-Fi 列表
  用 `island_list` 虚拟化；通过 `Window::handle_keyboard_inset` /
  `observe_keyboard_inset` 避让软键盘，高度和动画时长取自宿主的
  `inset(height, duration)` 事件（不写死），底部命令区与 Wi-Fi 密码 sheet 随键盘
  抬升（手机上密码 sheet 是底部 sheet），步骤内容区收缩并保持可滚动；Back /
  关闭 sheet 先收起键盘并让字段失焦，用户把键盘拖下后字段也失焦，再点一次即可
  重新弹出。输入框旁不再有键盘按钮，改为窗口底部 Android 风格手势条，悬浮在
  弹窗之上始终显示；任意步骤（包括没有输入框的欢迎 / 语言 / 更新步骤）都能从
  手势条或底部手势区上滑打开内置 OSK，键盘拉起后同一条手势条升到键盘顶部成为
  顶部手势栏，下拉即可关闭。有效键盘高度取宿主 `inset` 与内置 OSK 可见高度中的
  较大值；账号步骤字段聚焦时用 `ScrollHandle` / `ScrollAnchor` 把该字段滚到滚动区
  顶部，避免被内置 OSK 挡住。内置 OSK 的键同时响应鼠标与触摸（GPUI 把触摸 tap
  合成为鼠标按下 / 抬起），键帽有按压反馈。
- 有线网络：Wi-Fi 步骤通过 `/sys/class/net` 检测有 carrier 的物理以太网接口（排除 `lo`、无线、虚拟接口与 `DEVTYPE=gadget` / `device -> gadget.*` 的 USB gadget 接口，如 `usb0`），状态栏显示“已连接有线网络”并改用有线图标；无 Wi-Fi 硬件但有有线时不再显示“此设备没有 Wi-Fi”的提示，仍可继续下一步。离线演示也会读取宿主机的有线状态（只读）。
- Wi-Fi 列表：NetworkManager 每个 BSSID 一个 AccessPoint 对象，读取时按 SSID 去重只保留信号最强的接入点，并跳过 SSID 为空 / 纯空白的隐藏网络；`Nm::join` 不再使用扫描时缓存的 AccessPoint 路径，而是每次加入前从当前对象树按 SSID 解析，遇到 NetworkManager 的 `not in the scan list` 错误会重新扫描并重试一次。
- 步骤条：下划线指示器与步骤列使用同一内容宽度（左右各缩进步骤条的 padding），切换动画按内容区宽度插值。
- 更新步骤的“命令输出”框默认收起；有输出行后出现，点击标题行展开 / 收起（紧凑布局高度 ≥ `TOUCH`）。展开后是等宽字体的终端样式框，用 GPUI `list` 虚拟化显示最近 1000 行（单行 500 字符上限，ANSI / 控制字符清理），新行自动跟随到底部；服务通过 `Progress` 信号的 `output <line>` 传行。
- 动效：步骤前进 / 后退方向滑动切换（含 Wi-Fi 步骤）、步骤条滑块弹簧跟随、Wi-Fi 列表逐行错峰进入、选中标记弹簧淡入、更新进度条弹簧推进、Wi-Fi 密码 sheet 打开 / 关闭过渡、忙碌状态图标呼吸脉冲；全部尊重 reduced motion。
- **离线演示模式**：`denial-oobe --offline` 在进程内使用本地假服务（不连系统总线、
  不调用 `useradd` / `chpasswd`、不碰 Wi-Fi 管理器或 greetd），可以在普通 Wayland
  桌面上试玩完整的 5 步流程；离线模式仍读取系统配置，但创建的用户、设置的
  语言 / 时区、更新进度与启动会话都只发生在内存里。

## 系统配置

唯一配置文件：`$XDG_CONFIG_DIRS/denial-oobe/config.toml`（通常
`/etc/xdg/denial-oobe/config.toml` 或 `/etc/denial-oobe/config.toml`，取决于
`XDG_CONFIG_DIRS`；未设置时按 `/etc` 搜索）。由管理员维护，OOBE 只读，不读任何
用户配置。

Schema 唯一事实来源：[`config.schema.json`](config.schema.json)。每个叶子都有
默认值，所以只有 `schema_version = 1` 的文件即完整配置。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `schema_version` | 必填，`1` | 其它版本整份拒绝 |
| `steps.welcome` / `language` / `wifi` / `updates` / `account` | `true` | 是否显示该步骤；`account = false` 整份拒绝（无法在没有账号时完成） |
| `account.shell` | `/bin/bash` | 新用户的登录 shell（绝对路径） |
| `account.groups` | `["wheel", "video", "input", "audio"]` | 附加组；系统上不存在的组由服务过滤掉 |
| `keyboard.show_osk` | `"auto"` | 内置 OSK 显示策略：`auto` 检测到物理键盘时不自动显示（底部手势条上滑 / 顶部手势栏下拉手势仍可随时手动唤起 / 收起，任意步骤可用）、`always` 总是自动显示、`never` 从不显示且隐藏手势条与手势 |
| `finish.command` | `/usr/bin/denial-session` | 完成后请 greetd 启动的会话命令（绝对路径） |

非法字段值按字段回退默认值并告警；未知键保留在 `Config::unknown` 并告警；语法、
结构、版本错误或关闭账号步骤时告警并回退默认值（不静默忽略，也不阻断首次启动）；
文件存在但不可读时同样告警并回退默认值。配置文件只读，不写回、不生成 `.bak`。
加载与校验在 `src/config/mod.rs`，有单元测试覆盖。

## 特权操作：`org.denialwm.Oobe1`

OOBE 自身以 `greeter` 用户运行，创建用户、设置系统语言 / 时区和安装更新由随包
安装的 root 系统服务 `denial-oobe-service`（[`../oobe-service/`](../oobe-service/)）
完成，接口与状态词定义在共享 crate
[`crates/denial-greeter-oobe-protocol`](../../crates/denial-greeter-oobe-protocol/)：

- 调用方必须是 `greeter` 用户（服务端校验 uid + 系统总线策略）；
- 方法返回状态字符串（`ok`、`taken`、`unavailable`、`checking`、`up-to-date`、
  `finished`、`progress <done> <total>`、`output <line>`、`offline`、`failed <why>`）；
  更新进度中 `total == 0` 表示包管理器不报告总数，界面显示不定进度条；`output <line>`
  进入更新步骤的命令输出框；`offline` 表示没有网络连接、服务未启动包管理器，界面
  显示未连接网络并提供重试 / 暂时跳过；
- 服务未安装时，语言 / 时区与更新步骤显示不可用或跳过；账号步骤必须服务可用。

密码只在内存中：账号步骤提交时把密码交给服务，随后清空界面字段与 `Flow` 中的
副本；服务通过 `chpasswd` 的 stdin 写入，不进入 argv、环境变量、日志或磁盘上的
其他位置。

## 移植到第三方 Linux 发行版

把 OOBE 接到一个非 Denial 发行版上，需要打包两个二进制、一个 root 系统服务，
并准备 greetd、`greeter` 用户与一个能跑 Wayland 客户端的登录前宿主。先看上面的
“已知限制”：**没有实际上机验证**；内置 OSK 只覆盖 ASCII / 数字 / 符号，没有中文
输入法。

### 1. 构建与安装

工具链固定 Rust `1.98.0`（edition 2024）；`Cargo.toml` 用 git commit 固定
`denialwm/gpui` 与 `denialwm/denial-apps` 依赖，发行版打包时建议 `cargo vendor`
或预先拉取，避免构建环境无网络。

```sh
cargo build --release -p denial-oobe -p denial-oobe-service

install -Dm755 target/release/denial-oobe /usr/bin/denial-oobe
install -Dm755 target/release/denial-oobe-service /usr/bin/denial-oobe-service
install -Dm644 greeters/oobe-service/packaging/denial-oobe-service.service \
  /usr/lib/systemd/system/denial-oobe-service.service
install -Dm644 greeters/oobe-service/packaging/org.denialwm.Oobe1.service \
  /usr/share/dbus-1/system-services/org.denialwm.Oobe1.service
install -Dm644 greeters/oobe-service/packaging/org.denialwm.Oobe1.conf \
  /usr/share/dbus-1/system.d/org.denialwm.Oobe1.conf
```

`denial-oobe-service` 由 D-Bus 按需激活，不需要手动 `systemctl enable`。不要放宽
`org.denialwm.Oobe1.conf` 或服务内的调用方校验：它只接受 `greeter` 用户。

### 2. 用户、greetd 与 PAM

- 系统里必须有 `greeter` 用户（greetd 的默认 greeter 用户）。服务从 `/etc/passwd`
  读取 `greeter` 的 uid，并通过 `GetConnectionUnixUser` 校验 D-Bus 调用方；换用户名
  需要同时改服务代码与总线策略，默认不支持。
- 安装 greetd，并让 PAM（通常是 `/etc/pam.d/greetd`）能认证本地密码账号（例如
  `pam_unix`）。OOBE 最后通过 greetd IPC 做 `create_session`，最多回答一次
  `secret` 询问（用账号步骤刚设置的密码），然后 `start_session` 启动
  `finish.command`；第二次 `secret` 询问直接失败。
- 准备登录前 Wayland 宿主，以 `greeter` 用户启动 `/usr/bin/denial-oobe`，并保留
  greetd 传入的 `GREETD_SOCK`。示例见
  [`packaging/greetd.toml`](packaging/greetd.toml)；把其中的
  `denial-greeter-host` 换成你的宿主入口（ADR-0001 的上游入口尚未落地）。
- 纯触屏设备不再需要宿主提供 text-input-v3 屏幕键盘（OOBE 自带内置 OSK）；若宿主
  同时实现 `denial_insets_manager_v1` v2 的 keyboard inset，OOBE 会取它与内置 OSK
  高度中的较大值做避让；否则只用内置 OSK 高度。
- **什么时候进入 OOBE**：OOBE 自己不写首次启动标记，也不修改 greetd 配置（它只以
  `greeter` 用户运行）。注意 greetd 的 `initial_session` 是“每次开机只跑一次”，
  不是“仅首次安装才跑”。推荐在 `default_session` 用发行版包装脚本判断系统里是否
  已有普通用户（或你自己的首次启动标记）：没有就启动宿主 + `denial-oobe`，有就
  启动正常的 Denial 登录管理器。OOBE 完成后 greetd 会直接进入新用户会话；注销后
  greetd 回到 `default_session`，此时应切到正常 greeter，否则会再次进入 OOBE。

### 3. 运行时依赖

| 能力 | 需要什么 | 缺失 / 不可用时 |
| --- | --- | --- |
| 启动会话 | greetd（`GREETD_SOCK`）+ PAM 本地密码认证 | 最后一步无法启动会话 |
| 显示 | Wayland display；文本输入 `text-input-v3`；内置 GPUI OSK（有物理键盘时默认不自动弹出，底部手势条上滑可随时唤起，可用 `keyboard.show_osk` 覆盖；可选 `denial-keyboard-inset-v1` 避让宿主键盘） | 无法运行；无物理键盘时用内置 OSK（仅 ASCII / 符号） |
| 语言、时区 | systemd-localed（`org.freedesktop.locale1`）与 timedated（`org.freedesktop.timedate1`） | 服务返回 `unavailable`，步骤可继续 |
| Wi-Fi | NetworkManager 或 iwd（系统总线） | 步骤显示 Wi-Fi 不可用，可继续 |
| 更新（可选） | 网络连接（默认路由）与发行版包管理器：`pacman` / `apt-get` / `dnf` / `zypper` / `apk` / `xbps-install`（由 `denial-oobe-service` 检查网络后按 `/etc/os-release` 检测并直接调用） | 无网络时显示未连接网络、不启动包管理器，可重试或跳过；无包管理器显示不可用，可跳过；Gentoo / NixOS 等暂不支持 |
| 创建账号 | `useradd` / `userdel` / `chpasswd`（shadow-utils）与 `/usr/share/zoneinfo` | 账号步骤失败 |
| 启动的会话 | `finish.command` 指向的会话启动器（默认 `/usr/bin/denial-session`，必须是绝对路径） | 无法进入桌面 |

Wi-Fi 由 `greeter` 用户直接调用系统总线上的 NetworkManager / iwd；登录前没有
polkit agent，不能依赖交互授权。Denial 镜像默认允许 `greeter` 调用它们，其它发行版
需要确认自己的 D-Bus / polkit 规则允许（NetworkManager 的 Device、Device.Wireless、
AccessPoint 与 Settings.Connection / AddAndActivateConnection2，或 iwd 的 Device、
Station、Network 与 AgentManager / Agent 接口）。

### 4. 系统配置

配置文件为 `$XDG_CONFIG_DIRS/denial-oobe/config.toml`（未设置 `XDG_CONFIG_DIRS`
时按 `/etc/denial-oobe/config.toml`），由管理员维护，OOBE 只读。最小配置：

```toml
schema_version = 1
```

没有无线网卡或没有受支持的包管理器的发行版可以关闭对应步骤：

```toml
schema_version = 1

[steps]
wifi = false
updates = false

[account]
shell = "/bin/bash"
groups = ["wheel", "video", "input", "audio"]

[finish]
command = "/usr/bin/denial-session"
```

`schema_version` 必须显式为 `1`；`steps.account` 不能关闭；非法字段值按字段回退
默认值并告警，未知键保留并告警。完整字段见 [`config.schema.json`](config.schema.json)。

### 5. 先在普通桌面试玩

```sh
./target/release/denial-oobe --offline
```

离线演示在进程内使用假服务，不连系统总线、不调用 `useradd` / `chpasswd`、不碰
Wi-Fi 管理器或 greetd，可以以普通用户在任意 Wayland 会话下看完整 5 步流程；它
仍然读取系统配置。它**不能**验证 greetd、PAM、D-Bus 策略、真实账号创建、真实
Wi-Fi / 更新或会话启动。

不要在真实模式下拿日常系统试：真实模式会连系统总线、请求 root 服务并尝试通过
greetd 启动会话。完整验证只在 VM / 测试机 / 可丢弃镜像上进行。

### 6. 上机验证清单

- [ ] 首次开机进入 OOBE，各步骤前进 / 后退与竖屏 / 横屏布局正常（视觉由人验收）
- [ ] 语言、时区设置实际生效
- [ ] Wi-Fi 扫描与连接（开放网络与加密网络）；列表没有重复 SSID 或空名网络；输入密码期间若扫描列表刷新，加入仍能成功（按 SSID 重新解析 AccessPoint，必要时重扫重试）
- [ ] Wi-Fi 步骤在插网线时显示“已连接有线网络”，无 Wi-Fi 硬件时也能看到并继续；USB gadget（`usb0`）不显示为有线网络
- [ ] 更新可跳过，也可执行；pacman / apk 显示计数进度，apt / dnf / zypper / xbps 显示不定进度条；命令输出框可展开 / 收起并实时显示命令与输出；没有网络时页面直接显示未连接网络、不启动包管理器且可重试 / 跳过；没有受支持的包管理器时显示不可用并可继续
- [ ] 创建的第一个用户可登录；root 密码留空时 root 仍锁定，填写后可 `su`；显示名留空也能创建，账号名与主目录名只用用户名；密码框的眼睛按钮能把圆点换成明文再换回，切换步骤或换一个 Wi-Fi 网络后自动回到掩码
- [ ] 完成后 greetd 直接进入新用户会话；注销 / 重启后进入正常登录管理器，而不是
      再次进入 OOBE
- [ ] 非 `greeter` 用户调用 `org.denialwm.Oobe1` 被拒绝
- [ ] 纯触屏设备：确认点字段弹出内置 OSK、点键输入正确（Shift / 锁定 / 符号层 / Backspace / Enter）、OSK 弹出 / 收起时布局与 Wi-Fi 密码 sheet 正确避让、账号步骤字段自动滚到可见、列表惯性滚动正常；底部 Android 风格手势条在普通页面与 Wi-Fi 密码 sheet 上都始终可见，键盘拉起时它随面板升到键盘顶部成为顶部手势栏（不再另有一个底部条）；在任意步骤（含没有输入框的步骤）从手势条或底部手势区上滑都能打开 OSK（拖过约 86 lp 或快速上滑，面板跟随手指动画），从键盘顶部手势栏下拉能关闭，按键有明显的按下高亮 / 发光 / 回弹；Wi-Fi 密码 sheet 打开时上滑拉起键盘，sheet 保持打开（底部手势区属于键盘，不会被当成点外部而关闭）
- [ ] 带物理键盘的设备：确认内置 OSK 默认不自动出现，物理键盘可直接输入；从底部手势条上滑可手动唤起 OSK（输入框旁不再有键盘按钮）；鼠标从窗口底部上拖也能打开、拖 handle 可关闭；用 `keyboard.show_osk = "always"` / `"never"` 验证覆盖生效
- [ ] 步骤条下划线在各栏目（含左右两端）居中对齐，切换动画不偏移
- [ ] 在语言步骤切换 English / 简体中文：确认整个界面（步骤条、标题、按钮、占位符、OSK 的 Enter、欢迎页问候）立即切换，无需重启

## 模块

```text
greeters/oobe/
├── config.schema.json       配置唯一事实来源
├── packaging/greetd.toml    greetd 配置示例
├── src/
│   ├── main.rs              参数、日志、调用 lib::run
│   ├── lib.rs               启动与模块声明
│   ├── app/
│   │   ├── mod.rs           GPUI Application / Window / 后台任务
│   │   ├── flow.rs          纯状态机（步骤、导航、校验、事件），不依赖 GPUI
│   │   ├── greeting.rs      欢迎页多语言问候动画（纯函数，可测试）
│   │   └── osk.rs           内置软键盘：布局、指标、Shift / 符号层状态（纯逻辑，可测试）
│   ├── config/mod.rs        系统配置解析、字段级回退与未知键保留
│   ├── greetd/mod.rs        greetd IPC 客户端与状态机
│   ├── platform/
│   │   ├── mod.rs           系统能力 trait 与测试 fake
│   │   ├── ethernet.rs      有线网络检测（/sys/class/net，排除 USB gadget）
│   │   ├── keyboard.rs      物理键盘检测（/sys/class/input），用于决定内置 OSK 是否自动弹出
│   │   ├── service.rs       org.denialwm.Oobe1 代理与 Accounts 实现
│   │   └── wifi.rs          NetworkManager / iwd 的 zbus 子集
│   └── ui/
│       ├── mod.rs
│       ├── view.rs          Islands 布局、步骤条、5 个步骤、Wi-Fi 虚拟列表与密码 sheet
│       └── words.rs         简体中文翻译表
└── README.md
```

## 复用与性能

- 材料、颜色、圆角、动效、输入框、图标、虚拟列表全部来自
  `denial-look` / `denial-look-gpui`，不自定义调色板或控件。
- Wi-Fi 列表用 `island_list` + `list_state` 虚拟化；页面滚动用
  `cull_offscreen` + `replay_scroll`。
- `render()` 只读已算好的状态并构建元素，不排序、不读文件、不调 D-Bus。
- 后台任务（Wi-Fi、服务、greetd）通过 `cx.spawn` / 线程运行，结果作为
  `flow::Event` 回到 view；`cx.notify()` 只在状态变化时调用。

## 构建与测试

```sh
cargo fmt --all --check
cargo clippy -p denial-oobe --all-targets -- -D warnings
cargo test -p denial-oobe
```

- 单元测试覆盖配置解析与回退、步骤状态机、greetd 消息交换、服务状态词解析、
  NetworkManager / iwd 快照解析、SSID 去重与 AccessPoint 重新解析、名称 / 密码校验、
  内置 OSK 的布局 / 指标 / Shift / 符号层 / 可见高度，以及物理键盘、USB gadget 排除
  与运行时语言切换。
- 未做视觉验证：界面与交互由用户在真实设备 / 测试机验收；不启动应用做截图或
  合成输入测试。
- 登录前集成（greetd、合成器宿主、真实用户创建）只在测试机 / VM 上经用户同意后
  进行，不修改当前会话。
