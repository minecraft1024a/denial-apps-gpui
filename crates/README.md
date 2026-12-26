# crates/

共享 Rust crate，命名 `denial-app-<topic>`，供 `apps/*/rust` 复用。

规则：

- 不得依赖任何具体应用（`apps/`）；只依赖通用 crate 与固定的 Denial 上游库。
- 每个 crate 有 `README.md`、公开 API 说明与最小测试。
- 版本号用 `0.0.0`（path 依赖）；需要跨仓库复用时再讨论发布。
- 新增第三方依赖按 [`../docs/reuse.md`](../docs/reuse.md) 的流程登记。

计划中的共享能力（第一个应用落地时按需建立，不预先造空壳）：

- `denial-app-host`：窗口、生命周期、单实例、bridge 运行时
- `denial-app-config`：配置加载、校验、迁移、监听、原子写入
- `denial-app-denial`：Denial 设置监听、控制协议客户端、insets 辅助
