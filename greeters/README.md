# greeters/

登录前组件（由 greetd 以 `greeter` 用户启动），目前目标是登录管理器 / greeter。
目录名使用小写短名（`snake_case`）。

标准结构见 [`../docs/conventions.md`](../docs/conventions.md) 第 4 节；运行形态与
安全要求见 [`../docs/architecture.md`](../docs/architecture.md) 第 4 节；开工前先完成
[`../docs/decisions/README.md`](../docs/decisions/README.md) 的 ADR-0001 与 ADR-0002。

硬性要求：

- 以 `greeter` 用户运行，永远不以 root 运行；认证通过 greetd IPC，PAM 由 greetd
  处理。
- 不读取用户家目录；不持久化、不记录凭据；不执行未认证 UI 传来的任意命令。
- 会话列表只暴露白名单内的 Denial 会话；电源操作走 logind。
- 登录前的合成器宿主与软键盘方案必须由 ADR-0001 决定；优先复用 Denial 已有
  能力，不新写一套键盘。
- 集成测试只在测试机 / VM 上、经用户同意后进行；不重启用户当前会话。

| 组件 | 用途 | 状态 |
| --- | --- | --- |
| （暂无） | | |
