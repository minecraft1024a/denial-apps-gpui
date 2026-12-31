# 文档索引

建议阅读顺序：

1. [`../AGENTS.md`](../AGENTS.md)：agent 与协作者的硬性规则（先读）
2. [`reuse.md`](reuse.md)：Denial / GPUI fork / `denial-apps` 共享库已提供什么、怎么复用、禁止重复造什么
3. [`architecture.md`](architecture.md)：GPUI 单进程架构、会话组件与 greeter 两种运行形态
4. [`configuration.md`](configuration.md)：配置 schema、XDG 路径、优先级、设置页、快捷键
5. [`conventions.md`](conventions.md)：目录、命名、组件解剖、资源、测试
6. [`development.md`](development.md)：环境、命令、新增组件流程、排错
7. [`compatibility.md`](compatibility.md)：版本基线与升级流程
8. [`decisions/README.md`](decisions/README.md)：架构决策记录（ADR）模板与待定决策

## 按任务查找

| 我要…… | 看 |
| --- | --- |
| 新建一个组件（应用 / 控制面板 / OOBE） | `conventions.md` → `development.md` 的“新增组件” |
| 做登录管理器 / greeter | `architecture.md` 的“Greeter 运行形态”、`reuse.md` 的“登录管理器”、`decisions/README.md` 的 0001 / 0002 |
| 做 OOBE，确认和 Denial Welcome 的关系 | `reuse.md` 的“已有组件”、`decisions/README.md` 的 0003 |
| 做控制面板，确认和 Denial Settings 的关系 | `reuse.md` 的“已有组件”、`decisions/README.md` 的 0004 |
| 写 denial-panel 扩展（插件） | [`../apps/panel/docs/plugins.md`](../apps/panel/docs/plugins.md) |
| 用主题、材料、岛屿、输入框、虚拟列表 | `reuse.md` 的“GPUI 共享库”、`architecture.md` 的“界面与材料” |
| 处理软键盘、IME、手机 insets | `reuse.md` 的“软键盘与输入 / insets”、`architecture.md` 的“输入与 insets” |
| 读写 Denial 设置 | `reuse.md` 的“Denial 设置”、`architecture.md` 的“设置集成” |
| 加一个配置项或设置页 | `configuration.md` |
| 加一个 Rust 依赖 | `reuse.md` 的“新增依赖流程” |
| 升级 Denial / GPUI / 共享库基线 | `compatibility.md` |
| 做架构取舍 | `decisions/README.md` |

## 上游资料（固定基线）

commit 见 [`compatibility.md`](compatibility.md)。

**Denial**（<https://github.com/denialwm/denial>）

- `docs/architecture.md`：合成器与 shell 架构、设置文档、portal
- `docs/MOBILE_APP_MATERIALS.md`、`docs/GLASS_UI_DESIGN_SKILL.md`：Islands 材料与设计规则
- `docs/MOBILE_APP_INSETS.md`：状态栏 / 键盘 insets 协议
- `docs/TEXT_INPUT_POLICY.md`、`docs/protocol/text-input-v3.md`：软键盘激活策略
- `docs/WELCOME_APP.md`：Welcome（首次启动向导）的流程、标记与自启动
- `docs/DENIALCTL.md`、`docs/protocol/control-v1.md`：控制协议 v1
- `docs/SESSION_STARTUP.md`：会话启动、greetd / 显示管理器关系、`--start-locked`
- `docs/APPLICATION_THEMING.md`：桌面对外观应用的同步方式
- `docs/README.md`：Denial 全部文档入口

**denial-apps**（<https://github.com/denialwm/denial-apps>）

- `AGENTS.md`：性能、弹层、测量规则（本仓库直接沿用）
- `README.md`：共享库与动效说明
- `libraries/denial-look`：调色板、`SettingsWatch`、motion / springs、mobile token
- `libraries/denial-look-gpui`：island / glass group / chip / modal、input、icons、`island_list`、motion、`under_status_bar`、`zoom_app`
- `apps/settings`（含 Welcome、`src/settings/welcome.rs`、`src/welcome.rs`）
- `apps/polkit`（polkit / Access / 文件选择 / 屏幕共享对话框）
- 其他应用与库（`denial-wallpaper`、`denial-contacts`、`denial-clock` 等）按需参考

**denialwm/gpui**（<https://github.com/denialwm/gpui>）

- `crates/gpui`、`crates/gpui_platform`（`wayland` feature）：Denial 的 GPUI fork；
  `apps/phone/Cargo.toml` 的注释列出了它相对上游增加的能力。
