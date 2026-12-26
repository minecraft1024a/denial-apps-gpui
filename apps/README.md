# apps/

会话内组件（运行在已登录用户的 Denial 会话中），每个子目录一个组件，目录名使用
小写短名（`snake_case`）。

包括：控制面板，以及其他桌面应用。首次启动向导 OOBE 是登录前组件，位于
[`../greeters/oobe/`](../greeters/oobe/README.md)（见 ADR-0003）。

标准结构、命名与必需文件见 [`../docs/conventions.md`](../docs/conventions.md) 第 3 节；
新建流程见 [`../docs/development.md`](../docs/development.md)；OOBE 与控制面板的
边界先看 [`../docs/decisions/README.md`](../docs/decisions/README.md) 的 0003 / 0004。

规则：

- 每个组件必须有 `README.md`、`Cargo.toml`、`config.schema.json`、`src/`。
- 组件之间不得互相依赖；共享代码提升到 `../crates/`。
- 系统能力先查 [`../docs/reuse.md`](../docs/reuse.md)，不重复造轮子；不重复
  Denial Settings / Welcome / Polkit / 锁屏。

| 组件 | 用途 | 状态 |
| --- | --- | --- |
| （暂无） | | |
