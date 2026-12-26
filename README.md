# denial-apps-flutter

为 [Denial](https://github.com/denialwm/denial) 桌面（以及 Denial Mobile）制作的
Rust + Flutter 应用集合。

Denial 是 Rust（Smithay）写的 Wayland 合成器，外壳与桌面服务使用 Flutter / GPUI，
并自带软键盘、通知中心、启动器、锁屏、polkit、portal、设置等基础设施。本仓库的
应用是 Denial 上的普通 Wayland 客户端：**复用桌面已有的服务与 SDK，不重复造轮子，
不 fork 或修改 Denial 本身。**

> 状态：初始仓库，目前只有约定与文档，尚未包含应用代码。第一个应用的落地会同时
> 建立根 Cargo workspace、Dart 依赖策略和 `tools/` 脚本。

## 目标

1. **复用优先**：软键盘、主题、窗口装饰、通知、文件对话框、权限确认、启动器入口、
   控制协议全部使用 Denial 已提供的能力。
2. **高度可配置**：每个应用的配置由版本化 schema 驱动，生成绑定与设置界面；支持
   热重载、校验、迁移、快捷键自定义、响应式布局。
3. **结构统一**：应用、共享 crate、共享 Dart package、文档、工具位置固定，命名与
   模块划分一致。
4. **与桌面对齐**：Rust 宿主 + Flutter UI，版本与 Denial 基线一致。

## 文档

先读 [`AGENTS.md`](AGENTS.md)（agent 与协作者的硬性规则），再按需阅读：

| 文档 | 内容 |
| --- | --- |
| [`docs/README.md`](docs/README.md) | 文档索引与阅读顺序 |
| [`docs/architecture.md`](docs/architecture.md) | Rust 宿主 + Flutter UI 架构、bridge、生命周期、主题与 insets |
| [`docs/reuse.md`](docs/reuse.md) | Denial 已有能力清单：用什么、怎么用、禁止做什么 |
| [`docs/configuration.md`](docs/configuration.md) | 配置 schema、优先级、XDG 路径、迁移、主题与自定义契约 |
| [`docs/conventions.md`](docs/conventions.md) | 目录结构、命名、应用解剖、资源与测试约定 |
| [`docs/development.md`](docs/development.md) | 环境、日常命令、新增应用流程、测试、排错 |
| [`docs/compatibility.md`](docs/compatibility.md) | 与 Denial / Flutter / Dart / Rust 的版本基线及升级流程 |
| [`docs/decisions/README.md`](docs/decisions/README.md) | 架构决策记录（ADR）模板 |

## 目录结构

```text
apps/<app>/        应用：rust/ 宿主、flutter/ UI、assets/、packaging/、config.schema.json
crates/            共享 Rust crate（denial-app-*）
packages/          共享 Dart / Flutter package（denial_app_*）
docs/              仓库级开发说明与 ADR
tools/             仓库级脚本（new-app、check、package 等）
assets/            共享品牌与占位资源（可选）
```

完整说明见 [`docs/conventions.md`](docs/conventions.md)。

## 版本基线

| 组件 | 版本 |
| --- | --- |
| Denial | commit `3ad35d8718a6000a3343ff802e4b6fbf1976f07c`（2026-12-25） |
| Flutter | `3.50.3` |
| Dart SDK | `^3.13.0` |
| Rust | `1.98.0`（edition 2024，clippy + rustfmt） |

更新流程见 [`docs/compatibility.md`](docs/compatibility.md)。

## 许可

本仓库原创代码采用 **GPL-3.0-or-later**，与 Denial 一致，见 [`LICENSE.md`](LICENSE.md)
与 [`LICENSES/GPL-3.0-only.txt`](LICENSES/GPL-3.0-only.txt)。第三方组件与资源保留各自
许可，并在对应应用目录中注明归属。

Denial™ 与 Denial 标志是 Doctor Logix 的商标，不在 GPL 授权范围内；使用规范见
Denial 仓库的
[TRADEMARKS.md](https://github.com/denialwm/denial/blob/main/TRADEMARKS.md)。
