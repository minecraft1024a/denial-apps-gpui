# 架构决策记录（ADR）

重要且不容易回退的技术选择写成短 ADR，放在本目录：
`NNNN-<kebab-topic>.md`，编号从 `0001` 递增，不复用。已接受的 ADR 不修改结论；
结论变化时新建一份并标注取代关系。

## 模板

```markdown
# NNNN. <标题>

- 状态：提议 / 已接受 / 已被 NNNN 取代
- 日期：YYYY-MM-DD
- 相关：[链接到文档 / issue]

## 背景

要解决什么问题，有哪些约束（Denial 能力、版本基线、性能、许可）。

## 选项

1. 方案 A：做法、优点、缺点
2. 方案 B：做法、优点、缺点
3. 方案 C：……

## 决定

选择哪个方案，为什么。

## 影响

- 对目录 / 依赖 / 配置 / bridge 协议的影响
- 需要同步更新的文档与检查
- 已知风险与后续工作
```

## 已登记的待定决策

以下决策在第一个应用落地前必须完成（背景见
[`../architecture.md`](../architecture.md) 第 10 节）：

- `0001-bridge-transport.md`：Rust ↔ Flutter bridge 的传输与代码生成方案
- `0002-flutter-embedding.md`：Flutter 引擎嵌入方式（Rust 宿主直嵌 vs 无装饰
  GTK runner）
- `0003-config-schema-toolchain.md`：配置 schema 格式与生成工具链
- `0004-first-app-boundaries.md`：第一个应用与共享 crate / package 的拆分边界
