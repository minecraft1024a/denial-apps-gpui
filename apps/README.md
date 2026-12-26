# apps/

每个子目录是一个独立的 Denial 应用，目录名使用小写短名（`snake_case`）。

标准结构、命名与必需文件见 [`../docs/conventions.md`](../docs/conventions.md)；
新建应用流程见 [`../docs/development.md`](../docs/development.md)。

规则：

- 每个应用必须有 `README.md`、`config.schema.json`、`rust/`、`flutter/`。
- 应用之间不得互相依赖；共享代码提升到 `../crates/` 或 `../packages/`。
- 系统能力先查 [`../docs/reuse.md`](../docs/reuse.md)，不重复造轮子。

| 应用 | 用途 | 状态 |
| --- | --- | --- |
| （暂无） | | |
