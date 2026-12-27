# denial-oobe-service

OOBE 的 root 系统服务：在系统总线（system bus）上导出
`org.denialwm.Oobe1`（对象 `/org/denialwm/Oobe1`），替 `greeter` 用户完成它
没有权限做的事——创建第一个本地用户、设置系统语言与时区、调用发行版自己的包
管理器安装软件更新。

设计决定见
[`docs/decisions/0003-oobe-vs-welcome.md`](../../docs/decisions/0003-oobe-vs-welcome.md)
与 [`docs/decisions/0009-oobe-distro-package-managers.md`](../../docs/decisions/0009-oobe-distro-package-managers.md)
（包更新后端）。
协议常量、状态词与输入校验规则在共享 crate
[`crates/denial-greeter-oobe-protocol`](../../crates/denial-greeter-oobe-protocol/) 中，OOBE 与服务
共用同一份。

## 安全边界

- 启动时检查 `geteuid() == 0`，否则拒绝运行。
- 每个方法都校验 D-Bus 发送者的 uid 必须是 `greeter` 用户（读取
  `/etc/passwd` 的 `greeter` 行，再用 `org.freedesktop.DBus.GetConnectionUnixUser`
  查发送者）；不是则返回 `AccessDenied`。系统总线策略
  `packaging/org.denialwm.Oobe1.conf` 在总线层再做一次同样的限制。
- 输入边界校验：用户名规则与 `useradd` / `NAME_REGEX` 一致；密码非空、长度上限、
  不含换行；显示名不含控制字符；shell 必须是存在的绝对路径；组名与 locale / 时区
  名只允许安全字符，时区还必须在 `/usr/share/zoneinfo` 下存在。
- 进程调用使用绝对路径与参数数组，不经过 shell；密码只通过 `chpasswd` 的 stdin
  传入，不进入 argv、环境变量、日志或错误信息；失败时清理半成品账号
  （`userdel --remove`）。
- 包更新使用固定绝对路径、固定非交互参数与环境变量，不经过 shell，不拼接任何来自
  UI / 文件 / 网络的内容；stdin 关闭；启动包管理器前先检查 `/proc/net/route` /
  `/proc/net/ipv6_route` 是否有非回环默认路由，没有网络时返回 `offline`、不启动
  任何包管理器；每行输出去掉 ANSI 转义与控制字符、限制 500 字符后以
  `output <line>` 发给向导；失败仍只把包管理器最后一行非空输出清理为单行摘要
  （限制 240 字符）作为 `failed <why>` 返回。
- 不读取用户家目录，不保存任何凭据或状态；服务没有可配置项，不读取 `config.toml`（
  [`config.schema.json`](config.schema.json) 只声明版本化的空契约）。

## D-Bus 接口

| 方法 / 信号 | 参数 | 返回 / 说明 |
| --- | --- | --- |
| `CreateUser` | `name, real_name, password, root_password, shell, groups` | `ok` / `taken` / `failed <why>`。`useradd --create-home --shell … --comment … --groups … -- <name>`；`real_name` 为空时不传 `--comment`（GECOS 留空）；只加入系统上存在的组；`chpasswd` 通过 stdin 设新用户密码；`root_password` 非空时同一批写入 root 密码，为空则保持 root 锁定 |
| `SetLocale` | `locale` | `ok` / `unavailable` / `failed <why>`；调用 `org.freedesktop.locale1.SetLocale(["LANG=<locale>"], true)`（locale1 需要 `VARIABLE=VALUE` 字符串数组，不是裸 locale 名） |
| `SetTimezone` | `zone` | 同上；校验 zoneinfo 后调用 `org.freedesktop.timedate1.SetTimezone(zone, true)` |
| `UpdatePackages` | 无 | 立即返回 `checking`，或已有更新时 `failed an update is already running`；后台检测并运行发行版包管理器，进度由 `Progress` 信号报告 |
| `Progress`（信号） | `status` | `progress <done> <total>`（`total == 0` 表示包管理器不报告总数）、`output <line>`（清理后的命令或包管理器输出行，供向导的命令输出框显示）、`up-to-date`、`finished`、`unavailable`、`offline`（没有网络连接，未启动包管理器）、`failed <why>` |

### 包更新后端

`UpdatePackages` 不再调用 `org.denialwm.Packages1`，也不依赖 `denial-packages`：
服务读取 `/etc/os-release` 的 `ID` / `ID_LIKE` 选择发行版家族，再在固定绝对路径中
确认包管理器存在，然后运行固定命令（`LC_ALL=C`，关闭 stdin，不经过 shell）：

| 发行版家族 | 包管理器 | 命令 | 进度 |
| --- | --- | --- | --- |
| Arch、Manjaro、EndeavourOS、CachyOS 等 | `pacman` | `pacman -Syu --noconfirm --color never` | 解析 `(n/m)` 计数 |
| Debian、Ubuntu、Linux Mint、Pop!_OS 等 | `apt-get` | `apt-get update`，然后 `DEBIAN_FRONTEND=noninteractive apt-get -y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold full-upgrade`（另设 `APT_LISTCHANGES_FRONTEND=none`、`NEEDRESTART_MODE=a`、`UCF_FORCE_CONFFOLD=1`） | 检测到升级工作时发 `progress 0 0` |
| Fedora、RHEL、Rocky、AlmaLinux 等 | `dnf`（或 `dnf5`） | `dnf -y --refresh upgrade` | 检测到升级工作时发 `progress 0 0` |
| openSUSE、SLES 等 | `zypper` | `zypper --non-interactive --gpg-auto-import-keys refresh`，然后 `zypper --non-interactive --auto-agree-with-licenses update` | 检测到升级工作时发 `progress 0 0` |
| Alpine、postmarketOS | `apk` | `apk update`，然后 `apk upgrade --available` | 解析 `(n/m)` 计数 |
| Void Linux | `xbps-install` | `xbps-install -S -u -y` | 检测到升级工作时发 `progress 0 0` |

- 已知发行版缺少对应包管理器时返回 `unavailable`，不跨家族兜底；未知发行版或没有
  `/etc/os-release` 时按固定优先级（pacman、apt-get、dnf、zypper、apk、
  xbps-install）探测第一个存在的包管理器；都没有则返回 `unavailable`，OOBE 的
  更新步骤据此跳过而不是失败。
- 不需要 polkit：本服务已经是 root，且只接受 `greeter` 调用。Gentoo `emerge`、
  NixOS 等特殊模型暂不支持，返回 `unavailable`。
- 开始前先检查默认路由：没有网络连接时不启动包管理器，直接报告 `offline`，向导
  显示未连接网络并允许重试或跳过；有网络时才检测并运行包管理器。
- 每个步骤开始前先发一条 `output $ <命令>`，随后流式转发包管理器的输出行；行内
  ANSI 转义与控制字符会被清理，单行限制 500 字符。`Progress` 信号最后发一个终态
  状态词；`failed` 的原因仍只取最后一行非空输出的清理摘要（限制 240 字符）。

## 模块

```text
greeters/oobe-service/
├── config.schema.json                  无配置项的空契约（仅 schema_version）
├── packaging/
│   ├── denial-oobe-service.service     systemd 单元（Type=dbus）
│   ├── org.denialwm.Oobe1.service      D-Bus 按需激活文件
│   └── org.denialwm.Oobe1.conf         系统总线策略（仅 greeter 可调用）
├── src/
│   ├── main.rs                         参数、日志、调用 lib::serve
│   ├── lib.rs                          启动、root 检查、总线注册
│   ├── bus.rs                          #[interface] 实现、调用方校验、locale/timedate 代理、信号
│   ├── users.rs                        校验、useradd / chpasswd、组过滤（纯函数 + 系统调用）
│   ├── network.rs                      默认路由检查（IPv4 / IPv6，纯解析函数 + 系统文件）
│   └── update.rs                       发行版检测、固定包管理器命令、输出清理与进度
└── README.md
```

## 安装（打包用路径）

- 二进制：`/usr/bin/denial-oobe-service`
- systemd：`/usr/lib/systemd/system/denial-oobe-service.service`
- D-Bus 激活：`/usr/share/dbus-1/system-services/org.denialwm.Oobe1.service`
- 总线策略：`/usr/share/dbus-1/system.d/org.denialwm.Oobe1.conf`

不需要手动 enable：OOBE 第一次调用 `org.denialwm.Oobe1` 时由 D-Bus / systemd
按需启动。

## 构建与测试

```sh
cargo fmt --all --check
cargo clippy -p denial-oobe-service --all-targets -- -D warnings
cargo test -p denial-oobe-service -p denial-greeter-oobe-protocol
```

- 单元测试覆盖：协议状态词与进度解析、用户名 / 密码 / 组 / locale / 时区校验、
  `/etc/passwd` 与 `/etc/group` 解析、组过滤、`useradd` 参数与 `chpasswd` stdin
  格式、systemd 缺失错误分类；包更新的发行版检测、命令 / 环境构造、计数与不定进度
  解析、刷新 / 升级失败、无可用包管理器等（用 fake runner）。
- 未在测试中运行 `useradd` / `chpasswd` / 系统总线调用 / 任何包管理器：它们会修改
  真实系统；集成测试只在测试机 / VM 上经用户同意后进行，不修改当前会话。
