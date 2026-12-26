# crates/

共享 Rust crate，供 `apps/*` 与 `greeters/*` 复用。

命名：

- 会话组件共享：`denial-app-<topic>`
- greeter 共享：`denial-greeter-<topic>`

规则：

- 不得依赖任何具体组件（`apps/`、`greeters/`）；只依赖通用 crate、GPUI fork 与
  固定 commit 的 `denial-apps` 共享库。
- 每个 crate 有 `README.md`、公开 API 说明与最小测试。
- 版本号用 `0.0.0`（`publish = false`）；需要跨仓库复用时再讨论发布。
- 新增第三方依赖按 [`../docs/reuse.md`](../docs/reuse.md) 的流程登记。

已建立的共享 crate：

- `denial-greeter-oobe-protocol`：`denial-oobe` 与 `denial-oobe-service` 之间的
  契约（`org.denialwm.Oobe1` 名字 / 路径、状态词、输入校验），见
  [`denial-greeter-oobe-protocol/README.md`](denial-greeter-oobe-protocol/README.md)

计划中的共享能力（第一个组件落地时按需建立，不预先造空壳）：

- `denial-app-config`：schema 加载、校验、迁移、监听、原子写入
- `denial-app-config-gpui`：按 schema 渲染 GPUI 设置页
- `denial-app-platform`：Denial 设置监听封装、控制协议 v1 客户端、单实例、
  通知 / portal / logind 辅助（按需拆分）
- `denial-greeter-greetd`：greetd IPC 客户端与消息类型
- `denial-greeter-platform`：用户 / 会话发现、logind 电源、系统级配置（按需拆分）
