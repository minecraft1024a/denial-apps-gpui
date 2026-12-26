# 架构

本文描述本仓库应用的固定架构：一个应用 = 一个 Rust 原生宿主进程 + 一棵 Flutter UI
树，二者通过统一的类型化 bridge 通信。具体传输实现将在第一个应用落地时以 ADR
确认（见 [`decisions/README.md`](decisions/README.md)）。

## 1. 目标与非目标

**目标**

- 应用像 Denial 自己的应用一样融入桌面：跟随主题、玻璃、圆角、字体、缩放、动画
  减弱；使用 Denial 的软键盘、通知、portal、启动器。
- Rust 承担所有系统边界，Flutter 只做 UI；两侧可独立测试。
- 配置、主题、快捷键、布局都是声明式的，用户可调、可恢复默认。
- 单一二进制、单实例、启动快；手机与桌面同一套代码。

**非目标**

- 不实现合成器、shell、面板、启动器（这些属于 Denial 或 Denial 插件）。
- 不引入第二套桌面服务（通知守护进程、输入法框架、文件对话框、密钥环等）。
- 不支持非 Linux 平台（Denial 是 Linux Wayland 桌面）。

## 2. 进程与分层

```text
┌──────────────────────────────────────────────────────────────┐
│ Flutter UI（Dart，运行在应用自带的 Flutter 引擎里）            │
│   features/    widgets/    theme/（接入 Denial 主题与材料）     │
│   config/（生成绑定 + schema 驱动设置页）                       │
└───────────────▲──────────────────────────────┬───────────────┘
                │ 类型化 bridge（请求/响应 + 事件流）│
┌───────────────┴──────────────────────────────▼───────────────┐
│ Rust 宿主（denial-<app>，单进程，单实例）                       │
│   app/        窗口、生命周期、单实例、动作分发                  │
│   bridge/     消息路由、序列化、背压、错误映射                  │
│   config/     加载、校验、迁移、监听、原子写入                  │
│   platform/   Wayland/insets、D-Bus/portal、denialctl、设置监听 │
│   features/   每个功能的原生实现                                │
└───────────────▲──────────────────────────────┬───────────────┘
                │                              │
     Denial compositor / shell          D-Bus / portal / 文件系统
     control.sock / settings.json       notifications / polkit / XDG
```

### 职责划分

| 关注点 | Rust 宿主 | Flutter UI |
| --- | --- | --- |
| Wayland 窗口、尺寸、insets、键盘 inset | ✅ | ❌ |
| 文本输入协议（text-input-v3）接入 | ✅（或由 Flutter 引擎/GTK 宿主处理，二选一） | 只消费 bridge 文本状态 |
| D-Bus、portal、polkit、通知 | ✅ | ❌ |
| 文件读写、数据库、缓存 | ✅ | ❌（只通过 bridge 拿数据） |
| 配置加载、校验、迁移、写入、热重载 | ✅ | 只渲染设置页并发送修改 |
| Denial 设置监听（settings.json / portal） | ✅ | 通过 bridge 收到主题快照 |
| 业务逻辑（解析、索引、计算） | ✅ 或共享 Dart 纯函数 | 纯展示与交互状态 |
| 布局、动画、输入焦点、无障碍语义 | ❌ | ✅ |
| 窗口装饰、阴影、圆角外框 | ❌（Denial shell 绘制） | ❌ |

**硬性边界**：Dart 不直接做 FFI、D-Bus、`Process.run` 或系统路径读写；Rust 不持有
Widget 状态。任何一侧需要另一侧的信息，都走 bridge 的显式消息。

## 3. Bridge 契约

- **单一通道**：每个应用只有一个 bridge 命名空间（`app.<name>`），禁止散落的临时
  MethodChannel / EventChannel。
- **单一 schema**：消息、事件、错误、配置类型从 schema 生成 Rust 与 Dart 绑定；生成
  文件带 `// GENERATED — do not edit` 头并提交到仓库，`tools/check` 验证未漂移。
- **消息形态**：
  - Request / Response：`{id, method, params}` → `{id, ok, result | error}`；
    错误带稳定 `code` 与可展示的本地化 key，不把 Rust 内部错误字符串直接给用户。
  - Event：宿主 → UI 的单向事件（配置变更、主题变更、数据更新、键盘 inset 等）。
  - Stream：大列表或增量更新按批次推送，带修订号（revision），UI 丢弃过期批次。
- **版本**：bridge 协议带 `protocol_version`；宿主与 UI 版本不一致时启动即报错，
  不做静默兼容。
- **线程模型**：bridge 的宿主侧在专用线程 / 异步运行时处理，不阻塞 UI 主线程；
  UI 侧回调保持轻量，重计算移到 isolate 或宿主。
- **高频数据**：优先发送增量或节流快照；只有确实需要时才考虑共享内存 / FlatBuffers
  （复用 Denial 的 `denial_wire_protocol` 风格，不引入第二套 RPC 框架）。
- **可测试性**：宿主侧平台能力通过 trait 抽象，测试注入 fake；Dart 侧 bridge 客户端
  面向接口，widget 测试注入 fake bridge。

> 传输选型（platform channel vs FFI vs 其他）与代码生成工具在第一个应用落地时写成
> ADR；在此之前不要自行选定并散落实现。

## 4. 启动与生命周期

1. 解析 CLI 参数（见 `configuration.md` 的优先级）与环境。
2. 初始化日志（`tracing`；默认写 stderr，`RUST_LOG` 控制级别；不在日志中写敏感
   数据）。
3. 单实例检查：以应用 ID 在会话总线申请名字，或在
   `$XDG_RUNTIME_DIR/denial-<app>/` 加锁；第二个实例把参数（如要打开的文件 / URL）
   转交主实例后退出。
4. 加载并校验配置，执行迁移，启动文件监听。
5. 初始化平台层：创建 Wayland 窗口（无客户端装饰）、注册 D-Bus 对象、监听
   `$XDG_RUNTIME_DIR/denial/settings.json`（不存在时回退 portal / 用户配置）。
6. 启动 Flutter 引擎，挂载 UI，注入初始状态快照。
7. 事件循环：处理窗口事件、bridge 请求、配置 / 主题变更、系统事件。
8. 退出：先落盘状态（窗口尺寸等放 state，不污染 config），再销毁窗口与引擎。

启动阶段失败要有明确退出码与可读错误（例如配置迁移失败、单实例冲突、Wayland 连接
失败）；不要静默空白窗口。

## 5. 主题与材料

遵循 Denial 的 `docs/APPLICATION_MATERIALS.md`（Flutter 应用 API）与
`docs/MOBILE_APP_MATERIALS.md`（材料语义）。实现要点：

- **来源**：Rust 宿主读取 `$XDG_RUNTIME_DIR/denial/settings.json`（由 `deniald` 原子
  替换，含全部默认值）。没有运行中的 Denial 会话时，回退读取
  `$XDG_CONFIG_HOME/denial/settings.json`（或 portal），再回退 SDK 默认值。
- **标准外观**：普通 Wayland 应用也应支持 XDG Settings portal 的
  `org.freedesktop.appearance`（`color-scheme`、`accent-color`）；Denial 会通过
  `denial-portal` 提供。
- **不要写回** Denial 设置。应用只读；用户改主题去 Denial Settings。
- **Flutter 侧**：把 Denial 主题快照转换为 `ShellThemeData`，用
  `DenialApplicationTheme.fromShell(shell)` 得到应用主题；用
  `DenialApplicationFrame` / `DenialMaterial` / `DenialContentPane` /
  `DenialSurfaceGeometry` 组合界面。禁止调用已废弃的
  `forWindowSurfaces()` 做面板透明度重映射，禁止在应用里复制十六进制颜色常量。
- **角色语义**：
  - `window`：仅着色，透明度跟随 `glass.windowOpacity`（最低 3/255 覆盖）；桌面
    模糊由合成器提供，不要在应用内再加整窗 `BackdropFilter`。
  - `content` / `card` / `dialog` / `popover`：不透明表面。
  - `sidebar` / `toolbar`：跟随 `glass.appPanelOpacity`，客户端做背景模糊。
- **透明与玻璃**：
  - 原生宿主必须保留客户端 alpha，不声明 opaque region，不把窗口标记为不透明。
  - 独立 Rust / GTK runner 在图形初始化前禁用
    `GL_EXT_shader_framebuffer_fetch`（保留 `MESA_EXTENSION_OVERRIDE` 的其他项），
    避免透明与玻璃在部分驱动上丢失。
  - 不要在应用里画壁纸、截图或伪造桌面内容来“演示模糊”。
- **窗口装饰**：Denial shell 负责窗口外框、圆角、标题栏与阴影。Flutter 默认 Linux
  runner 的 GTK header bar / 客户端装饰必须去掉，窗口内容 edge-to-edge。
- **圆角嵌套**：`R_child = max(4, R_container - inset)`，用
  `DenialSurfaceGeometry` / `nestedRadius`，不要重复缩放或二次扣减。
- **动效**：时长、曲线、弹簧取自 Denial token；遵守“减少动态效果”（reduced
  motion），此时 tween 首帧完成、无 stagger。
- **字体与缩放**：跟随 Denial 字体设置与界面缩放；不要写死字号体系。

## 6. 输入与 insets

背景见 Denial 的 `docs/TEXT_INPUT_POLICY.md`、`docs/MOBILE_APP_INSETS.md`、
`docs/protocol/text-input-v3.md`。

- **软键盘**：应用不实现键盘，只通过标准 `text-input-v3` 声明文本输入；Denial OSK
  在客户端触摸授权后弹出。失焦、shell 触摸、显式隐藏会撤销授权。不要程序化强制
  弹出，不要用 `zwp_virtual_keyboard_v1`。
- **可选的 dismissed 反馈**：只有需要“用户拖下键盘后，再点同一编辑器还能弹出”的
  自定义编辑器才绑定 `denial-text-input-panel-v1`，并且必须校验 activation serial /
  commit serial；普通 `TextField` 不需要。
- **手机键盘避让**：
  - 默认让 shell 抬升窗口；或绑定 `denial_insets_manager_v1` v2 的
    `get_keyboard_inset(id, surface)`，由应用自己布局。
  - 键盘高度与动画时长来自 `inset(height, duration)` 事件（单位：逻辑像素 / 毫秒），
    不要写死 `368`、`30%` 或 `450ms`。
  - 旋转或切换显示模式时事件会以新高度 / 零时长重发。
- **状态栏安全区**：仅在应用需要自绘顶部区域时调用
  `denial_insets_manager_v1.set_self_managed(surface)`（必须在首次 commit 前）；否则
  留给 Denial 的状态条。不要画假状态栏。
- **手势与触摸**：不拦截系统边缘手势；触摸目标尺寸、间距使用 Denial 的移动端
  token；滚动区域按轴隔离。
- **物理键盘**：快捷键在窗口内通过 Flutter `Shortcuts` / `Actions` 处理，绑定来自
  action 注册表（见 `configuration.md`），不做全局按键抓取。

## 7. 数据与持久化

| 类别 | 位置 | 写入方式 |
| --- | --- | --- |
| 配置 | `$XDG_CONFIG_HOME/denial-<app>/config.toml` | 保留注释的 TOML 编辑，临时文件 + 原子重命名 |
| 状态（窗口几何、最近文件、会话） | `$XDG_STATE_HOME/denial-<app>/` | 原子写入；损坏时回退默认 |
| 缓存（缩略图、索引） | `$XDG_CACHE_HOME/denial-<app>/` | 可随时删除，不存唯一数据 |
| 运行期（锁、socket） | `$XDG_RUNTIME_DIR/denial-<app>/` | 权限 0700，退出清理 |
| Denial 设置 | `$XDG_RUNTIME_DIR/denial/settings.json` | **只读** |

- 路径解析必须尊重 `XDG_*` 环境变量并处理未设置的情况（`$HOME/.config` 等）。
- 不把状态写进配置，不把缓存当持久数据。
- 需要数据库时用 SQLite，放状态目录，开启 WAL；迁移有版本号。

## 8. 安全边界

- 所有外部输入（文件内容、URL、D-Bus 消息、控制协议响应、bridge 消息）按不可信数据
  校验；文件大小、路径、编码有上限。
- 不执行 shell 字符串拼接；进程调用用参数数组。
- 不以 root 运行；需要特权时通过 polkit / portal 让桌面处理。
- 不保存凭据；需要时使用系统 keyring / portal。
- 桌面文件与 metainfo 的 `Exec=` 只指向安装的二进制，不经过 shell。

## 9. 测试接缝

- Rust：`platform/` 用 trait 隔离（`SettingsSource`、`ControlClient`、`Notifier`、
  `InsetSource` 等），单元测试用 fake；bridge 编解码、配置校验与迁移必须有纯函数测试。
- Dart：feature 状态可注入 fake bridge；widget 测试验证语义、交互与无障碍标签，不做
  截图 / golden 视觉验收。
- 集成测试使用临时 `XDG_CONFIG_HOME` / `XDG_STATE_HOME` / `XDG_CACHE_HOME` /
  `XDG_RUNTIME_DIR`，不触碰真实用户目录。

## 10. 待定决策（落地时写 ADR）

- ADR-0001：bridge 传输与代码生成方案（platform channel / FFI / 其他）。
- ADR-0002：Flutter 嵌入方式（Rust 宿主直接嵌入引擎 vs 无装饰 GTK runner）。
- ADR-0003：配置 schema 格式与生成工具链。
- ADR-0004：第一个应用与共享包 / crate 的拆分边界。
