# 0010. 可扩展面板（denial-panel）的边界、扩展格式与包安装

- 状态：已被 0014 部分取代（删除外部解释器脚本提供者，只保留 QuickJS）
- 日期：2026-12-31
- 相关：[`docs/reuse.md`](../reuse.md)、[`docs/configuration.md`](../configuration.md)、
  [`docs/decisions/README.md`](README.md)、
  [`apps/panel/README.md`](../../apps/panel/README.md)、
  [ADR-0011](0011-panel-quickjs-helper.md)（JavaScript helper 扩展）、
  [ADR-0012](0012-panel-package-manager-only.md)（取代用户级导入与界面安装入口）、
  [ADR-0014](0014-panel-quickjs-only-scripts.md)（删除外部解释器脚本提供者）、
  ADR-0004（待写）

## 背景

需求是一个“类似 Denial 设置页面、但默认不提供任何内容”的面板：页面与功能由
其他软件包（`.deb` / `.tar.zst`）安装的扩展提供。约束：

- 本仓库是 Rust + GPUI，单进程；不能为每个扩展加载原生代码或再引入运行时。
- Denial Settings（`denial-apps/apps/settings`）已经覆盖桌面设置主入口；本面板
  不能重复实现 Settings 的页面，也不能复制 Denial 的明暗、强调色、玻璃、圆角、
  字体、缩放、语言、reduced motion 等设置（AGENTS.md 1.1）。
- 扩展包是外部输入（可能来自第三方），安装与加载都必须按不可信数据处理。
- 配置 schema 是唯一事实来源，用户数据放 XDG 目录；主题与输入完全复用
  `denial-look` / `denial-look-gpui` 与固定 commit 的 GPUI fork。

## 选项

1. **插件动态库 / 子进程协议**：扩展可写任意原生 UI 或服务。能力最强，但需要
   稳定 ABI、进程隔离 / 权限模型与版本兼容，且会在面板里出现第二套 UI 语言，
   违背“单进程 Rust + GPUI”与统一材料规则；不选。
2. **Flutter / Web 扩展页面**：复用 Denial shell 的 Flutter 插件生态，但本仓库
   不使用 Flutter / Dart，也不内置第二运行时；不选。
3. **声明式 `extension.json` + 可选直接执行的 action 命令 + 可选脚本提供者**：
   扩展描述页面、分组与少量标准控件（开关、选择、滑块、动作、信息）；动作可以
   通过绝对路径程序 + 参数数组直接执行（不经 shell，值通过受控占位符传入），也
   可以交给外部脚本提供者（Python / JavaScript / shell 等解释器进程，JSON over
   stdin/stdout）。页面视觉始终由面板用 `denial-look-gpui` 渲染，面板不内嵌
   解释器、不加载原生代码，安全边界清晰；不选之外的复杂能力按需扩展 schema。

## 决定

采用方案 3：

- **组件**：`apps/panel/`，crate / 二进制 `denial-panel`，应用 ID
  `org.denialwm.Panel`，配置目录 `denial-panel`。
- **与 Denial Settings 的边界**：面板自身没有内置页面，只提供扩展宿主与导航
  （首页、搜索、页面、空状态、安装 / 移除入口）。桌面全局设置仍属于 Denial
  Settings；面板是“由软件包投放页面的设置风格外壳”，不接管 Settings 已有页面，
  也不修改 Denial 设置。专门的系统控制面板仍按 ADR-0004 评估是否应上游实现。
- **扩展格式**：`extension.json`（`schema_version = 1`）声明 `pages → sections →
  items`；控件限定为 `toggle` / `choice` / `slider` / `action` / `info`。所有
  id、字符串、数量、数值范围与命令行参数有硬上限与校验（见
  `apps/panel/extension.schema.json` 与 `src/platform/manifest.rs`）。不加载原生
  代码。
- **动作执行**：`command.program` 必须是绝对路径且不含 `.` / `..`；`args` 是参数
  数组，不经过 shell；支持 `{id}`、`{extension}`、`{extension_dir}` 与
  `{value:<item-id>}`，未知 / 格式错误占位符直接报错；stdin/stdout/stderr 关闭，
  默认 30 秒超时（配置 1–600 秒），非零退出或超时视为失败并在界面提示。动作不
  提权，以当前用户权限运行。`handler` 动作交给脚本提供者处理。
- **脚本提供者**：manifest 可声明 `script { program, args }`（`program` 必须是绝对
  路径、无 `.` / `..`；`args` 只展开 `{extension}` / `{extension_dir}`，不经
  shell）与 `dynamic`（省略 `pages` 时自动为 true）。面板把外部解释器（如
  `/usr/bin/python3`、`/usr/bin/node`、`/bin/sh`）作为独立进程组启动，stdin 写一个
  请求 JSON（`protocol: 1`、`op: describe|action`、`extension`、`extension_dir`、
  可选 `handler`/`item`、`values`），stdout 读一个响应 JSON：`describe` 返回
  `pages`（与 manifest pages 同样校验），`action` 返回可选 `message` 与 `values`
  （逐项按当前 manifest 校验）。`dynamic` 扩展在加载、值变化与动作完成后重新
  describe；失败保留上一次页面并在首页显示警告。超时由 `scripts.timeout_seconds`
  （默认 5 秒，1–120）控制，超时杀掉整个进程组；stdout 上限 1 MiB、stderr 保留
  前 16 KiB 用于错误提示。面板不内嵌任何脚本运行时，解释器与依赖由扩展包声明；
  脚本以当前用户权限运行，不能提权。JavaScript 的独立 QuickJS helper 形式由
  [ADR-0011](0011-panel-quickjs-helper.md) 补充。
- **发现与遮蔽**：先扫 `$XDG_DATA_HOME/denial-panel/extensions/*`，再扫
  `$XDG_DATA_DIRS/denial-panel/extensions/*`；同一扩展 id 用户副本遮蔽系统副本。
  损坏的 manifest 记录告警并跳过，不影响其他扩展。
- **分发包格式**：扩展以普通发行版包分发——Arch 的 pacman 包
  （`.pkg.tar.zst`，由 PKGBUILD / `makepkg` 生成）与 Debian / Ubuntu 的 apt 包
  （`.deb`，由 `debian/control` / `dpkg-buildpackage` 生成）。包把
  `extension.json` 安装到 `/usr/share/denial-panel/extensions/<id>/`，面板经
  `$XDG_DATA_DIRS` 发现；安装、升级、卸载与签名由 pacman / apt 负责，面板不
  重新实现包管理器，也不向系统目录写入。
- **可选的用户级导入**：`denial-panel --install` 接受 `.deb`（ar 内的
  `data.tar` / `.gz` / `.xz` / `.zst`）与 `.pkg.tar.zst` / `.tar.zst`（zstd tar，
  忽略 pacman 的 `.PKGINFO` / `.MTREE` 等元数据），只提取唯一 `extension.json`
  所在子树并写入 `$XDG_DATA_HOME/denial-panel/extensions/<id>`；`--remove` 只删
  用户副本。导入按不可信输入处理：限制包大小（64 MiB）、解压大小（32 MiB）、
  条目数（256）与路径长度；拒绝绝对路径、`..`、链接、设备 / 特殊文件、重复路径、
  非 UTF-8 / 控制字符 / 反斜杠；先校验 manifest，再在扩展目录内的临时目录组装，
  最后原子替换，失败保留旧版本。界面里的文件选择走 xdg-desktop-portal
  `FileChooser`（`ashpd`）。
- **值存储**：用户改过的控件值按 `扩展 id → item id` 存入
  `$XDG_CONFIG_HOME/denial-panel/values.json`（原子写入、0600）；只存与默认值
  不同的项，未改动的取 manifest 默认值，重装扩展不丢值。
- **面板配置**：`config.schema.json` 为唯一事实来源；优先级为默认值 < 系统
  `$XDG_CONFIG_DIRS/denial-panel/config.toml` < 用户
  `$XDG_CONFIG_HOME/denial-panel/config.toml` < `DENIAL_PANEL_*` 环境变量 <
  `--set`。字段仅限面板自身行为（`extensions.show_system`、`extensions.hidden`、
  `actions.timeout_seconds`、`scripts.timeout_seconds`、`ui.sidebar_width`、
  `ui.show_versions`）；不包含任何
  Denial 外观设置。非法值逐字段回退并告警，未知键保留并告警，不写回配置文件。
- **界面与复用**：沿用 Denial Settings 的侧栏 / 详情布局、island / chip /
  glass group、共享文本输入框、`Look::load()` + `SettingsWatch`、
  `under_status_bar`、`handle_keyboard_inset` / `observe_keyboard_inset` 与
  `zoom_app`；主题、材料、图标、输入框、动效全部来自共享库，不自造。

## 影响

- 目录：新增 `apps/panel/`（含 `config.schema.json`、`extension.schema.json`、
  `examples/`、`assets/`、`packaging/`）。
- 依赖：新增归档与压缩解析 `flate2`、`tar`、`zstd`、`xz2`、临时目录
  `tempfile`；复用 `ashpd`（FileChooser portal）、`serde` / `serde_json` /
  `toml` / `log` / `libc`。脚本提供者不引入新的运行时依赖（只使用标准库进程与
  JSON）。均已登记到 `docs/reuse.md`。
- 文档：`apps/panel/README.md`、`apps/README.md`、`docs/reuse.md`、
  `docs/decisions/README.md`。
- 已知风险与后续：声明式控件有限，复杂设置需要扩展 schema；脚本提供者每次调用
  重新启动、无流式进度或常驻状态；未做视觉与真实桌面端到端验证；单实例 /
  `--page` 转交尚未实现；系统级 pacman / apt 包安装到
  `/usr/share/denial-panel/extensions` 由发行版打包负责，面板只读发现；示例
  PKGBUILD / debian 配方见 `apps/panel/examples/hello/` 与
  `apps/panel/examples/scripted-js/`。
