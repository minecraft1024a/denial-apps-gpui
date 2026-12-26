# denial-oobe

Denial 的首次启动向导（OOBE）：在设备还没有任何用户时运行，由 greetd 以
`greeter` 用户启动，完成语言与时区、Wi-Fi、软件更新，并创建第一个本地管理员
账号，最后请 greetd 启动新用户的会话。

与 Denial Welcome 的关系见
[`docs/decisions/0003-oobe-vs-welcome.md`](../../docs/decisions/0003-oobe-vs-welcome.md)：
两者并存、不重叠。OOBE 面向“设备还没有用户”的第一次开机；新用户首次登录后，
Denial Welcome 仍会按自己的标记运行。

## 步骤

| 步骤 | 做什么 | 依赖 |
| --- | --- | --- |
| 欢迎 | 页面正中显示当前系统语言的问候，其他语言在周围环上向外扩散、淡出并瞬移成别的语言（尊重 reduced motion），介绍将要设置的内容 | 无 |
| 语言与时区 | 选择界面语言（English / 简体中文）与时区，立即调用系统服务设置 | `org.denialwm.Oobe1` → `org.freedesktop.locale1` / `timedate1` |
| Wi-Fi | 扫描并加入网络；开放网络直接加入，加密网络在密码 sheet 中输入 | NetworkManager 或 iwd（系统总线） |
| 更新 | 由用户决定“立即更新”或“暂时跳过”；开始后刷新软件源、计划升级并安装 | `org.denialwm.Oobe1` → `org.denialwm.Packages1`；服务不存在时显示“不可用”并允许继续 |
| 账号 | 创建第一个本地用户（用户名、显示名、密码、登录 shell、附加组），用户密码与可选的 root 密码分两块显示，然后启动会话 | `org.denialwm.Oobe1` + greetd IPC |

配置可以关闭除账号外的任意步骤（见下）；账号步骤不能关闭。

## 运行方式

- greetd greeter，二进制 `/usr/bin/denial-oobe`，以 `greeter` 用户运行，**永不**
  以 root 运行。
- 通过环境变量 `GREETD_SOCK` 与 greetd 交换 JSON IPC：`create_session`（可能收到
  一次 PAM `secret` 询问，用账号步骤刚设置的密码回答一次；第二次询问即失败，避免
  重试错误密码）→ `start_session`，命令来自配置 `finish.command`。
- 登录前没有 `deniald`、Denial Settings、控制协议、portal、通知中心或 Denial
  shell；`Look::load()` 取默认调色板，文本输入使用
  `denial_look_gpui::input` 共享输入框（走 GPUI fork 的 Wayland text-input-v3）。
- 登录前的合成器宿主与软键盘方案属于 ADR-0001（上游 Denial 提供）；本仓库不新写
  合成器或键盘。没有宿主时可在任意 Wayland 合成器下以普通窗口运行调试（不接
  greetd）。
- 账号步骤创建第一个管理员账号，并可选择设置 root 密码（留空保持 root 锁定）；
  root 密码与新用户密码一样只经内存传给 `org.denialwm.Oobe1`，不落盘、不日志。
- greetd 配置示例见 [`packaging/greetd.toml`](packaging/greetd.toml)。
- 界面按窗口尺寸适配：竖屏 / 窄窗口使用移动端边距与底部手势安全区、紧凑步骤条和全宽按钮；同时使用 `under_status_bar` 处理状态栏安全区。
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
  `finished`、`progress <done> <total>`、`failed <why>`）；
- 服务未安装时，语言 / 时区与更新步骤显示不可用或跳过；账号步骤必须服务可用。

密码只在内存中：账号步骤提交时把密码交给服务，随后清空界面字段与 `Flow` 中的
副本；服务通过 `chpasswd` 的 stdin 写入，不进入 argv、环境变量、日志或磁盘上的
其他位置。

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
│   │   └── greeting.rs      欢迎页多语言问候动画（纯函数，可测试）
│   ├── config/mod.rs        系统配置解析、字段级回退与未知键保留
│   ├── greetd/mod.rs        greetd IPC 客户端与状态机
│   ├── platform/
│   │   ├── mod.rs           系统能力 trait 与测试 fake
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
  NetworkManager / iwd 快照解析与名称 / 密码校验。
- 未做视觉验证：界面与交互由用户在真实设备 / 测试机验收；不启动应用做截图或
  合成输入测试。
- 登录前集成（greetd、合成器宿主、真实用户创建）只在测试机 / VM 上经用户同意后
  进行，不修改当前会话。
