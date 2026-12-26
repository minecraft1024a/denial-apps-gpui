# denial-oobe-service

OOBE 的 root 系统服务：在系统总线（system bus）上导出
`org.denialwm.Oobe1`（对象 `/org/denialwm/Oobe1`），替 `greeter` 用户完成它
没有权限做的事——创建第一个本地用户、设置系统语言与时区、通过
`org.denialwm.Packages1` 安装软件更新。

设计决定见
[`docs/decisions/0003-oobe-vs-welcome.md`](../../docs/decisions/0003-oobe-vs-welcome.md)。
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
- 不读取用户家目录，不保存任何凭据或状态；服务没有可配置项，不读取 `config.toml`（
  [`config.schema.json`](config.schema.json) 只声明版本化的空契约）。

## D-Bus 接口

| 方法 / 信号 | 参数 | 返回 / 说明 |
| --- | --- | --- |
| `CreateUser` | `name, real_name, password, root_password, shell, groups` | `ok` / `taken` / `failed <why>`。`useradd --create-home --shell … --comment … --groups … -- <name>`；只加入系统上存在的组；`chpasswd` 通过 stdin 设新用户密码；`root_password` 非空时同一批写入 root 密码，为空则保持 root 锁定 |
| `SetLocale` | `locale` | `ok` / `unavailable` / `failed <why>`；调用 `org.freedesktop.locale1.SetLocale(locale, true)` |
| `SetTimezone` | `zone` | 同上；校验 zoneinfo 后调用 `org.freedesktop.timedate1.SetTimezone(zone, true)` |
| `UpdatePackages` | 无 | 立即返回 `checking`，或已有更新时 `failed an update is already running`；进度由 `Progress` 信号报告 |
| `Progress`（信号） | `status` | `progress <done> <total>`、`up-to-date`、`finished`、`unavailable`、`failed <why>` |

更新流程：调用 `org.denialwm.Packages1` 的 `refresh()` → `plan("upgrade", [])` →
若计划为空发 `up-to-date`；否则先订阅其 `Progress` / `Finished` 信号，再调用
`apply("upgrade", [], plan)`，把 Packages 的进度映射为 `progress <current> <total>`，
最后转发 `finished` 或 `failed <why>`。`org.denialwm.Packages1` 不存在时发
`unavailable`，OOBE 的更新步骤据此跳过而不是失败。本服务以 root 身份调用
Packages1，polkit 对 uid 0 直接授权，登录前不需要 polkit agent。

`failed` 的原因来自工具或 D-Bus 的错误文本，服务只转发不含密码的部分。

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
│   └── update.rs                       Packages1 的刷新 / 计划 / 应用与进度转发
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
  格式、systemd 缺失错误分类。
- 未在测试中运行 `useradd` / `chpasswd` / 系统总线调用：它们会修改真实系统；集成
  测试只在测试机 / VM 上经用户同意后进行，不修改当前会话。
