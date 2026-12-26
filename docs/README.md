# 文档索引

建议阅读顺序：

1. [`../AGENTS.md`](../AGENTS.md)：agent 与协作者的硬性规则（先读）
2. [`reuse.md`](reuse.md)：Denial 已提供什么、本仓库怎么复用、禁止重复造什么
3. [`architecture.md`](architecture.md)：Rust 宿主 + Flutter UI 的分层、bridge、生命周期
4. [`configuration.md`](configuration.md)：配置 schema、优先级、XDG 路径、主题与自定义
5. [`conventions.md`](conventions.md)：目录、命名、应用解剖、资源、测试
6. [`development.md`](development.md)：环境、命令、新增应用流程、排错
7. [`compatibility.md`](compatibility.md)：版本基线与升级流程
8. [`decisions/README.md`](decisions/README.md)：架构决策记录（ADR）模板

## 按任务查找

| 我要…… | 看 |
| --- | --- |
| 新建一个应用 | `conventions.md` → `development.md` 的“新增应用” |
| 加一个文本输入框 / 处理软键盘 | `reuse.md` 的“软键盘与文本输入”、`architecture.md` 的“输入与 insets” |
| 让界面跟随 Denial 主题、玻璃、圆角 | `reuse.md` 的“主题与材料”、`architecture.md` 的“主题与材料” |
| 加一个配置项或设置页 | `configuration.md` |
| 加一个 Rust / Dart 依赖 | `reuse.md` 的“新增依赖流程” |
| 升级 Flutter / Denial 基线 | `compatibility.md` |
| 确认目录与命名 | `conventions.md` |
| 做架构取舍 | `decisions/README.md` |

## 上游资料（固定基线）

Denial 仓库：<https://github.com/denialwm/denial>，基线 commit 见
[`compatibility.md`](compatibility.md)。重点参考：

- `docs/architecture.md`：合成器与 shell 架构、设置文档、portal
- `docs/APPLICATION_MATERIALS.md`、`docs/GLASS_UI_DESIGN_SKILL.md`：Flutter 应用材料
- `docs/MOBILE_APP_MATERIALS.md`、`docs/MOBILE_APP_INSETS.md`：手机材料与 insets 协议
- `docs/TEXT_INPUT_POLICY.md`、`docs/protocol/text-input-v3.md`：软键盘激活策略
- `docs/PLUGIN_DEVELOPMENT.md`、`packages/denial_flutter_sdk/README.md`：Flutter SDK 用法
- `docs/DENIALCTL.md`、`docs/protocol/control-v1.md`：控制协议 v1
- `docs/APPLICATION_THEMING.md`：桌面对外观应用的同步方式
- `docs/README.md`：Denial 全部文档入口

`denial-apps`（GPUI 原生应用）仅作为 Rust 侧实现参考（如 `libraries/denial-look` 的
设置监听、调色板与动效 token），不要把 GPUI 依赖引入本仓库。
