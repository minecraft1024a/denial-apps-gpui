# 0009. OOBE 更新改用各发行版自己的包管理器

- 状态：已接受
- 日期：2026-12-26
- 相关：[`0003-oobe-vs-welcome.md`](0003-oobe-vs-welcome.md)、
  [`docs/architecture.md`](../architecture.md)、[`docs/reuse.md`](../reuse.md)、
  [`greeters/oobe-service/README.md`](../../greeters/oobe-service/README.md)

## 背景

OOBE 的“更新”步骤原先经 `org.denialwm.Oobe1.UpdatePackages` 转发给
`org.denialwm.Packages1`。那是 Denial 自己的包服务，底层是 pacman / libalpm，只在
Arch 系 Denial 镜像上存在；Debian、Fedora、openSUSE、Alpine、Void 等发行版上这个
服务不存在，OOBE 只能显示“不可用”并跳过更新。`denial-oobe-service` 也因此依赖
`denial-packages` 共享库与 `org.denialwm.Packages1` 的 D-Bus 协议。

`denial-oobe-service` 本身已经是 root，且只接受 `greeter` 用户调用；登录前没有
polkit agent 的问题对它不适用。用户要求彻底去掉对 `org.denialwm.Packages1` 的
依赖，让 OOBE 能在不同发行版上使用各自的包管理器。

## 选项

1. **保留 `Packages1` 优先，其他发行版用本地包管理器兜底**：Denial 上的集成与进度
   最完整，但仍保留 `denial-packages` 依赖、两套更新路径和两套测试；用户明确要求
   彻底去掉 `Packages1`，因此不选。
2. **由 `denial-oobe-service` 直接调用发行版包管理器**：保持 `org.denialwm.Oobe1`
   协议不变，服务按 `/etc/os-release` 检测发行版并运行固定命令；去掉
   `denial-packages` 依赖，所有发行版走同一条路径。
3. **引入 PackageKit**：能统一多数发行版的 D-Bus 接口，但最小镜像常不安装或未运行
   PackageKit，离线/首次启动环境不可控，还会新增一个较大的运行时依赖；不选。

## 决定

采用方案 2：

- `denial-oobe-service` 读取 `/etc/os-release` 的 `ID` / `ID_LIKE`，匹配已知发行版
  家族，并在固定绝对路径中确认对应包管理器存在：
  - Arch 系（Arch、Manjaro、EndeavourOS、CachyOS 等）→ `pacman`
  - Debian 系（Debian、Ubuntu、Linux Mint、Pop!_OS 等）→ `apt-get`
  - Fedora / RHEL 系（Fedora、RHEL、Rocky、AlmaLinux 等）→ `dnf`（或 `dnf5`）
  - openSUSE / SUSE 系 → `zypper`
  - Alpine / postmarketOS → `apk`
  - Void Linux → `xbps-install`
- 已知发行版缺少对应包管理器时返回 `unavailable`，不跨发行版家族兜底；未知发行版
  或缺少 `/etc/os-release` 时按固定优先级（pacman、apt-get、dnf、zypper、apk、
  xbps-install）探测第一个存在的包管理器。都没有则返回 `unavailable`，更新步骤
  仍可跳过。
- 每个后端的命令、参数与环境变量固定，不经过 shell、不拼接任何用户输入；使用绝对
  路径、关闭 stdin、设置 `LC_ALL=C` 与各自非交互选项（如 apt 的
  `DEBIAN_FRONTEND=noninteractive`、`--force-confdef/--force-confold`，
  zypper 的 `--non-interactive`，pacman 的 `--noconfirm`）。
- `org.denialwm.Oobe1` 的方法与状态词不变。`progress <done> <total>` 中
  `total == 0` 表示包管理器不报告总数：pacman / apk 解析 `(n/m)` 报告真实计数，
  apt / dnf / zypper / xbps 在检测到实际升级工作时报告 `progress 0 0`，OOBE 显示
  不定进度条。
- 启动包管理器前先检查网络连接：读取 `/proc/net/route` 与
  `/proc/net/ipv6_route`，存在非回环默认路由才算有网络。没有网络时返回
  `offline`，不启动任何包管理器；OOBE 显示“未连接网络”并提供重试 / 暂时跳过。
  这里只判断路由，不探测 DNS 或外网；有路由但镜像不可达时仍由包管理器报告
  `failed`。
- 每个步骤开始前发一条 `output $ <命令>`，并把包管理器 stdout / stderr 的每一行
  去掉 ANSI 转义与控制字符、限制 500 字符后以 `output <line>` 流式发给向导。OOBE
  的更新步骤提供可展开 / 收起的“命令输出”框，用 GPUI `list` 虚拟化显示最近 1000 行，
  新行自动跟随到底部。
- 失败仍只把包管理器最后一行非空输出（去掉控制字符、限制长度 240 字符）作为
  `failed <why>` 返回；`failed` 不重复完整日志。
- 不支持 Gentoo `emerge`、NixOS 等特殊模型；这些系统上更新步骤显示不可用并可跳过，
  需要时再按 ADR 增加后端。

## 影响

- 依赖：根 `Cargo.toml` 与 `greeters/oobe-service/Cargo.toml` 移除
  `denial-packages`；`denial-look` / `denial-look-gpui` 仍按基线复用，GPUI 基线不变。
- 协议：`crates/denial-greeter-oobe-protocol` 的 `progress` 文档明确 `total = 0`
  的含义，新增 `offline`、`output <line>` 与 `terminal_line` 清理函数；状态词与
  校验规则不变。
- 服务：`greeters/oobe-service/src/update.rs` 重写为“发行版检测 + 网络检查 + 固定
  命令 + 输出解析 / 清理 + 进程运行器”，新增 `network.rs`；`bus.rs` 的
  `UpdatePackages` 不再依赖 D-Bus 转发。
- OOBE：更新步骤在 `total == 0` 时显示不定进度条、不显示 `done / total`；
  “不可用”文案改为“未找到受支持的包管理器”；新增 `UpdateLog` 与可折叠的命令
  输出框，以及 `Updates::Offline` 状态与“未连接网络”提示、重试 / 跳过。
- 文档：更新 ADR-0003 的更新后端说明、`docs/architecture.md`、`docs/reuse.md`、
  `greeters/README.md`、`greeters/oobe/README.md`、
  `greeters/oobe-service/README.md` 与两个 `config.schema.json` 的描述。
- 测试：发行版检测、命令构造、进度解析、输出清理与截断、失败摘要、刷新/升级失败、
  不可用、无网络不启动包管理器、IPv4 / IPv6 默认路由解析等都在 `update.rs` /
  `network.rs` 单测；OOBE 单测覆盖日志缓冲、`output` / `offline` 状态解析与 Flow
  状态解析与 Flow 路由；不在测试中真正运行任何包管理器。
- 风险：各发行版包管理器的实际输出格式与非交互行为尚未在真机 / VM 上逐一验证；
  更新过程没有取消接口（与之前一致）；包管理器锁或网络失败会作为 `failed` 显示，
  用户可重试或跳过。
