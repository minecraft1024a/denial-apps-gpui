# denial-apps-gpui

为 [Denial](https://github.com/denialwm/denial) 桌面制作的系统级与配套组件，使用
**Rust + GPUI**。

范围包括但不限于：

- **OOBE / 首次启动向导**：新用户或新设备第一次进入桌面时的引导流程。
- **登录管理器 / greeter**：登录前的用户选择、认证、会话选择与电源操作。
- **控制面板**：补充 Denial Settings 的专用面板（控制中心、系统监视、网络 / 音频 /
  显示等），以及后续的会话内应用。

## 为什么是 GPUI

Denial 自己的原生应用（Settings、Welcome、Polkit agent、Files、Gallery、Clock、
Camera 等）全部在 `denialwm/denial-apps` 中用 GPUI 编写，并维护了自己的 GPUI fork
（[`denialwm/gpui`](https://github.com/denialwm/gpui)）。这个 fork 带有 Denial 专属的
Wayland 能力：触摸 / fling / 取消修正、`Window::activate_window_with_token`、
键盘 inset、`Styled::backdrop_blur`、IME surrounding text、滚动重放、阴影 / 模糊
优化等。

`denial-apps` 还把应用共享能力抽成了库：

- `denial-look`：调色板、Denial 设置与壁纸强调色的实时监听（`SettingsWatch`）、
  motion / springs、移动端布局 token。
- `denial-look-gpui`：Islands 材料（island / glass group / chip / modal）、共享
  文本输入框、图标、`island_list` 虚拟列表、motion 辅助、`under_status_bar` /
  `zoom_app` 等。

使用 GPUI 可以直接复用这些库和 fork 的 Wayland 能力，与 Denial 自带应用保持同一套
视觉、输入、insets 与性能模型；不需要额外打包 Flutter 引擎，也没有跨语言 bridge。
Denial 的 Flutter 仍用于 shell 与插件，不属于本仓库。

> 状态：已建立根 Cargo workspace，并落地第一个组件——OOBE 首次启动向导
> （`greeters/oobe/`，二进制 `denial-oobe`）、其 root 系统服务
> （`greeters/oobe-service/`，`org.denialwm.Oobe1`）与共享协议 crate
> （`crates/denial-greeter-oobe-protocol/`）。已做触控适配（触控目标、惯性滚动、
> 键盘 inset 避让）并内置 GPUI 软键盘（ADR-0008，照 Denial 软键盘实现，仅 ASCII /
> 数字 / 符号，无中文 IME；检测到物理键盘时自动关闭，可用 `keyboard.show_osk`
> 覆盖），语言步骤切换语言会立即更新界面；但尚未实际上机验证、未做视觉验证；
> `tools/` 脚本待补。
> 移植到第三方 Linux 发行版的步骤与已知缺口见
> [`greeters/oobe/README.md`](greeters/oobe/README.md)。
>
> 另已落地可扩展面板 [`apps/panel/`](apps/panel/README.md)（二进制
> `denial-panel` 与独立的 QuickJS helper `denial-panel-js`）：默认不提供任何
> 页面，页面由声明式 `extension.json` 的 pacman（`.pkg.tar.zst`）/ apt
> （`.deb`）扩展包安装到 `/usr/share/denial-panel/extensions/` 后提供，动态页面与
> 动作逻辑只由独立的 QuickJS helper（`denial-panel-js`）执行，提供显式宿主 API
> 与扩展私有存储 / 日志；只保留包管理器安装，界面文字跟随 Denial / 系统语言，
> 扩展文本支持语言映射对象、脚本请求带 `language`，滑块拖拽连续并复用共享弹簧
> 动效（ADR-0010、ADR-0011、ADR-0012、ADR-0013、ADR-0014）；未做视觉验证。

## 安装（Arch Linux / pacman）

推送到 `main` 后由 GitHub Actions 自动构建 `x86_64` 与 `aarch64` 的 Arch 包
（`denial-panel`、`denial-oobe`、`denial-oobe-service`），并发布到 GitHub Release
作为 pacman 软件源。在 `/etc/pacman.conf` 中添加：

```ini
[denial-apps-gpui]
SigLevel = Optional TrustAll
Server = https://github.com/minecraft1024a/denial-apps-gpui/releases/download/pacman-$arch
```

然后安装：

```sh
sudo pacman -Sy
sudo pacman -S denial-panel denial-oobe
```

软件源未签名；本地构建、发布流程与包内容见
[`tools/packaging/README.md`](tools/packaging/README.md)。

## 文档

先读 [`AGENTS.md`](AGENTS.md)（agent 与协作者的硬性规则），再按需阅读：

| 文档 | 内容 |
| --- | --- |
| [`docs/README.md`](docs/README.md) | 文档索引与阅读顺序 |
| [`docs/architecture.md`](docs/architecture.md) | GPUI 单进程架构、会话组件与 greeter 两种运行形态 |
| [`docs/reuse.md`](docs/reuse.md) | Denial 已有能力清单：GPUI fork、共享库、桌面服务、禁止重复造什么 |
| [`docs/configuration.md`](docs/configuration.md) | 配置 schema、XDG 路径、优先级、迁移、设置页、快捷键 |
| [`docs/conventions.md`](docs/conventions.md) | 目录结构、命名、应用解剖、资源与测试约定 |
| [`docs/development.md`](docs/development.md) | 环境、命令、新增组件流程、测试、排错 |
| [`docs/compatibility.md`](docs/compatibility.md) | Denial / GPUI / denial-apps / Rust 版本基线及升级流程 |
| [`docs/decisions/README.md`](docs/decisions/README.md) | 架构决策记录（ADR）模板与待定决策 |
| [`apps/panel/docs/plugins.md`](apps/panel/docs/plugins.md) | `denial-panel` 扩展（插件）开发指南：manifest、本地化、动作、脚本协议、QuickJS API 与打包 |

## 目录结构

```text
apps/<app>/          会话内组件：OOBE、控制面板、其他应用
greeters/<greeter>/  登录前组件：登录管理器（greetd greeter）
crates/              共享 Rust crate（denial-app-*、denial-greeter-*）
docs/                仓库级开发说明与 ADR
tools/               仓库级脚本（new-app、check、package 等）
```

完整说明见 [`docs/conventions.md`](docs/conventions.md)。

## 版本基线

| 组件 | 版本 |
| --- | --- |
| Denial | commit `3ad35d8718a6000a3343ff802e4b6fbf1976f07c`（2026-12-25） |
| GPUI fork (`denialwm/gpui`) | commit `559328586ce062d375fa6e79be13d8a8468b5ac4`（2026-12-24） |
| `denial-apps` 共享库 | commit `1a91d9e3749c487d2a04b1e8fa43e889bb9f244f`（2026-12-25） |
| Rust | `1.98.0`（edition 2024，clippy + rustfmt） |

更新流程见 [`docs/compatibility.md`](docs/compatibility.md)。

## 许可

本仓库原创代码采用 **GPL-3.0-or-later**，与 Denial 一致，见 [`LICENSE.md`](LICENSE.md)
与 [`LICENSES/GPL-3.0-only.txt`](LICENSES/GPL-3.0-only.txt)。`denial-look-gpui` 的共享
文本输入包含改编自 Zed GPUI 示例的代码（Apache-2.0），复用这些库时保留其归属声明。
第三方组件与资源保留各自许可，并在对应目录中注明归属。

Denial™ 与 Denial 标志是 Doctor Logix 的商标，不在 GPL 授权范围内；使用规范见
Denial 仓库的
[TRADEMARKS.md](https://github.com/denialwm/denial/blob/main/TRADEMARKS.md)。
