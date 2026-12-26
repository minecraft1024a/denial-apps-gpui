# greeters/

登录前组件（由 greetd 以 `greeter` 用户启动），目前包括 OOBE 首次启动向导与
配套的 root 系统服务；登录管理器 / greeter 为后续目标。目录名使用小写短名
（`snake_case`）。

标准结构见 [`../docs/conventions.md`](../docs/conventions.md) 第 4 节；运行形态与
安全要求见 [`../docs/architecture.md`](../docs/architecture.md) 第 4 节；开工前先完成
[`../docs/decisions/README.md`](../docs/decisions/README.md) 的 ADR-0001 与 ADR-0002。

硬性要求：

- 以 `greeter` 用户运行，永远不以 root 运行；认证通过 greetd IPC，PAM 由 greetd
  处理。唯一例外是 OOBE 的配套 root 系统服务 `oobe-service/`（最小接口、只接受
  `greeter` 调用，见 ADR-0003）。
- 不读取用户家目录；不持久化、不记录凭据；不执行未认证 UI 传来的任意命令。
- 会话列表只暴露白名单内的 Denial 会话；电源操作走 logind。
- 登录前的合成器宿主由 ADR-0001 决定；其他 greeter 的软键盘方案优先复用 Denial
  已有能力，不新写一套键盘。例外：OOBE 按 ADR-0008 内置自己的 GPUI 软键盘（仅
  ASCII / 数字 / 符号，无中文 IME）。
- 集成测试只在测试机 / VM 上、经用户同意后进行；不重启用户当前会话。

| 组件 | 用途 | 状态 |
| --- | --- | --- |
| [`oobe/`](oobe/README.md)（`denial-oobe`） | 首次启动向导（OOBE）：greetd greeter，以 `greeter` 用户运行；语言与时区、Wi-Fi、更新、创建首个账号并启动会话 | 已实现（已做触控适配并内置 GPUI OSK（ADR-0008，仅 ASCII / 数字 / 符号）；未实际上机、未做视觉验证；移植说明见其 README） |
| [`oobe-service/`](oobe-service/README.md)（`denial-oobe-service`） | OOBE 的 root 系统服务 `org.denialwm.Oobe1`：创建用户、设置系统语言 / 时区、调用发行版包管理器更新（pacman / apt-get / dnf / zypper / apk / xbps-install）；只接受 `greeter` 用户调用 | 已实现（未实际上机） |
