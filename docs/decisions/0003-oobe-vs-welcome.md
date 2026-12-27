# 0003. OOBE 作为 greetd greeter 运行，特权操作走专用系统服务

- 状态：已接受（包更新后端已由 [0009](0009-oobe-distro-package-managers.md) 取代；其余结论仍有效）
- 日期：2026-12-26
- 相关：[`docs/architecture.md`](../architecture.md)、[`docs/reuse.md`](../reuse.md)
  第 11 节、Denial `docs/WELCOME_APP.md`、`docs/SESSION_STARTUP.md`、
  ADR-0001（登录前合成器宿主与软键盘，待写）

## 背景

OOBE（首次启动向导）在**设备还没有任何用户**时运行：此时没有登录会话、没有
`deniald`、没有 Denial Settings，Denial Welcome（`settings --welcome --autostart`）
也根本不会启动。因此 OOBE 不是会话内组件，而是登录前组件：

- 由 greetd 启动（`/etc/greetd/config.toml` 的 `initial_session` 或 `default_session`），
  以 `greeter` 用户运行，没有家目录配置、没有 `XDG_RUNTIME_DIR/denial`。
- 登录前没有 shell，所以没有 Denial OSK、没有控制协议、没有 `deniald` 的设置文档；
  `denial-look` 的 `Look::load()` 回退到默认值。
- 创建用户、设置系统语言与时区、安装更新都需要 root；Denial 的 polkit agent 运行在
  用户会话里，登录前不存在。

Denial Welcome 的五步（问候、快捷键、布局、外观、支持）面向**已有用户的首次桌面
登录**；OOBE 的五步（欢迎、语言与时区、Wi-Fi、更新、账号）面向**设备还没有用户的
第一次开机**。两者不会同时运行，也不共享步骤。

## 选项

1. **OOBE 作为 `apps/` 会话组件，替代 Welcome**：不可行——没有用户时没有会话，
   `apps/` 组件无法启动；账号步骤也无法在未登录时创建用户。
2. **OOBE 作为 greetd greeter，特权操作靠 polkit**：不可行——登录前没有 polkit
   agent，所有需要认证的调用都会以 `InteractiveAuthorizationRequired` 失败。
3. **OOBE 作为 greetd greeter，随包安装 root 系统服务**：可行；服务只暴露 OOBE
   所需的最小接口，调用方限制为 `greeter` 用户。

## 决定

采用方案 3：

- OOBE 放在 `greeters/oobe/`，crate / 二进制名 `denial-oobe`，以 `greeter` 用户运行，
  永不以 root 运行；greetd 配置示例随包提供。
- 特权操作由随包安装的系统服务 **`org.denialwm.Oobe1`**（`denial-oobe-service`）
  完成，它以 root 运行，通过系统总线暴露最小接口：
  - `CreateUser(name, real_name, password, root_password, shell, groups)`：创建本地用户
    （`useradd`、`chpasswd` 从 stdin 设密码、过滤后加入存在的组）；`root_password`
    非空时一并设置 root 密码，为空则保持 root 锁定。密码只经内存传入服务，不落盘、
    不日志。
  - `SetLocale(locale)`：`org.freedesktop.locale1.SetLocale(["LANG=<locale>"], true)`，
    同时设置系统语言（locale1 接收 `VARIABLE=VALUE` 字符串数组）。
  - `SetTimezone(zone)`：`org.freedesktop.timedate1.SetTimezone`。
  - `UpdatePackages()` → `Progress` 信号：服务读取 `/etc/os-release` 并运行发行版
    包管理器的固定非交互命令（ADR-0009）；没有受支持的包管理器时报告 `unavailable`
    并允许跳过。输出行经 `output <line>` 发给向导的命令输出框。
  - 方法返回状态字符串（`ok` / `taken` / `unavailable` / `checking` / `up-to-date` /
    `finished` / `progress <done> <total>` / `output <line>` / `offline` /
    `failed <why>`），常量与输入校验在共享 crate `denial-greeter-oobe-protocol`。
  - 调用方校验：只接受 `greeter` 用户（服务内 uid 检查 + 系统总线策略；登录前没有
    agent，所以不靠 polkit）。
- Wi-Fi 由 OOBE 自己通过系统总线完成（`greeter` 用户可访问 NetworkManager /
  iwd 的 D-Bus 接口，与其它 greeter 相同），不经过系统服务。
- 合成器宿主：登录前没有 `deniald`，`deniald` 不带 `--flutter-bundle` 时也不运行
  常规合成器循环，因此 greeter 的合成器宿主沿用 ADR-0001 的结论：由 Denial 提供
  登录形态的宿主入口，本仓库不新写合成器；OOBE 只要求一个 Wayland display。
- 与 Welcome 的关系：**并存、不重叠**。OOBE 完成后创建的用户登录时，Welcome 的
  标记不存在，Welcome 会在首次登录时运行——这是预期行为（快捷键、布局、外观属于
  会话内设置，OOBE 不重复）。

## 影响

- 目录：`greeters/oobe/`（greeter 本体）与 `greeters/oobe-service/`（系统服务，
  含 `packaging/` 的 systemd 单元与 D-Bus 文件）；共享协议与校验在
  `crates/denial-greeter-oobe-protocol/`。
- 依赖：新增 `zbus`（系统总线，GPL-3.0-or-later 兼容，MIT）、`toml`（系统配置）；
  `denial-packages` 共享库仅由服务用于 `Packages1` 代理与 `Plan` 类型。
- 配置：OOBE 只读系统级配置 `/etc/denial-oobe/config.toml`（管理员维护），不读
  用户配置。
- 打包：`denial-oobe-service.service`（系统服务）、`org.denialwm.Oobe1` D-Bus
  激活文件与系统总线策略（仅限 `greeter` 用户）、`greetd` 配置示例。
- 文档：更新 `docs/reuse.md`（系统服务与 zbus 登记）、`docs/architecture.md`、
  `greeters/README.md`。
- 待上游（Denial）解决：登录前合成器宿主入口（见 ADR-0001）；在其落地前 OOBE
  可在任何 Wayland 合成器下以普通窗口运行调试（不接 greetd）。
- 风险：`CreateUser` 以 root 运行，必须严格校验用户名 / 密码长度与字符；密码经
  内存传给服务后立即清零；系统服务的日志不得包含密码。
