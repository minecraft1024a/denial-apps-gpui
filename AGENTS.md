# AGENTS.md — 在本仓库中工作

本文件是所有 AI agent 与协作者的硬性约定。开始任务前先读本文件，再按需阅读
`README.md` 和 `docs/README.md` 指向的文档。

## 0. 项目定位

- 本仓库为 [Denial](https://github.com/denialwm/denial) 桌面制作**系统级与配套组件**：
  OOBE（首次启动向导）、登录管理器（greetd greeter）、控制面板，以及后续的会话内
  应用。
- 技术栈固定：**Rust + GPUI**，复用 Denial 自己的 GPUI fork
  （[`denialwm/gpui`](https://github.com/denialwm/gpui)）与
  [`denialwm/denial-apps`](https://github.com/denialwm/denial-apps) 的共享库
  （`denial-look`、`denial-look-gpui` 等）。
- 组件是 Denial 桌面的一部分，但不是桌面本身：**不 fork 或 patch Denial、不内置
  桌面已经提供的服务、不重复实现 Settings / Welcome / Polkit / 锁屏 / 启动器。**
- Denial 的 Flutter 仍用于 shell 与插件；本仓库不使用 Flutter / Dart。

## 1. 硬性规则（不可协商）

### 1.1 先复用，再写代码

完整清单与用法见 [`docs/reuse.md`](docs/reuse.md)：

- **GPUI fork**：使用固定的 `denialwm/gpui` commit，不换回上游 GPUI，不绕过 fork
  的 Wayland 能力（触摸 / fling、`Window::activate_window_with_token`、键盘 inset、
  `Styled::backdrop_blur`、IME surrounding text、滚动重放等）。
- **共享库**：主题、材料、动效、文本输入框、图标、虚拟列表全部来自
  `denial-look` / `denial-look-gpui`。禁止在应用里另写调色板、圆角、透明度、阴影、
  动画时长、模糊实现或文本输入框。
- **软键盘与文本输入**：使用 `denial_look_gpui::input` 共享文本输入框（走 GPUI
  fork 的 Wayland text-input-v3），由 Denial shell 自带的 OSK 弹出。禁止实现、内嵌
  或打包任何屏幕键盘 / 候选栏；禁止用 `zwp_virtual_keyboard_v1` 伪造键盘；禁止
  绕过触摸激活策略强制弹出。
- **手机 insets 与键盘避让**：使用 GPUI fork 的 `Window::handle_system_insets` /
  `Window::handle_keyboard_inset` 与 `denial_look_gpui::under_status_bar` /
  `zoom_app`；按 `docs/MOBILE_APP_INSETS.md` 的 `inset(height, duration)` 事件
  布局。禁止写死键盘高度（`368`）、抬升比例（`30%`）或动画时长（`450ms`）。
- **窗口装饰**：标题栏、外框、圆角、阴影、焦点态由 Denial shell 绘制。GPUI 窗口
  内容 edge-to-edge，不自绘 titlebar / 窗口按钮 / 阴影；玻璃与透明遵循 Islands
  规则（`denial-look-gpui::backing`、`Styled::backdrop_blur`），不声明 opaque
  region，不在应用里画壁纸或截图伪造桌面。
- **Denial 设置**：
  - 读取：`denial_look::settings()` / `Look::load()` / `SettingsWatch`（优先
    `$XDG_RUNTIME_DIR/denial/settings.json`，无会话时回退用户文件）。
  - 修改：**只能**通过控制协议 v1（`denialctl` 或
    `$XDG_RUNTIME_DIR/denial/control.sock`，带 revision 校验）。禁止直接编辑
    `~/.config/denial/settings.json` 或绕过 `deniald` 写设置。
  - 禁止把 Denial 设置（明暗、强调色、玻璃、圆角、字体、缩放、语言、reduced
    motion、输入法布局）复制成应用配置项。
- **系统级 UI 与服务**：
  - 通知：`org.freedesktop.Notifications`（Denial 通知中心）。
  - 文件选择 / 打开 URI / 屏幕共享 / 权限确认：xdg-desktop-portal。
  - 权限与认证：Denial polkit agent、portal Access；不在应用里弹密码 / PIN 框。
  - 启动器入口：`.desktop` + hicolor 图标 + AppStream metainfo。
  - 禁止自造文件对话框、通知守护进程、polkit agent、锁屏、应用网格 / 启动器。
- **已有组件先查再写**：
  - Denial Settings（`denial-settings`）已覆盖的设置页不要再做一遍；控制面板必须
    是补充或明确不同的场景，写 ADR 说明边界。
  - Denial Welcome（`settings --welcome --autostart`，标记
    `$XDG_CONFIG_HOME/denial/welcome`）已实现首次启动向导；OOBE 必须明确与它的
    关系（扩展、替代或并存条件），不得在未处理标记与自启动冲突时同时运行两个向导。
  - 需要改动 Denial 或 `denial-apps` 已有组件时，先向用户说明并走上游流程。
- **登录管理器（greeter）**：
  - 通过 greetd IPC 完成认证与会话启动，PAM 由 greetd 处理；不直接链接 libpam，
    除非 ADR 明确决定。
  - 以 `greeter` 用户运行，**永远不以 root 运行**；唯一例外是 OOBE 的配套 root
    系统服务（`greeters/oobe-service/`，见 ADR-0003：最小接口、只接受 `greeter`
    调用）；不读取用户家目录；不持久化密码；不把密码写入日志、崩溃报告或配置；
    内存中的凭据尽快清零。
  - 会话列表只暴露允许的 Denial 会话（`.desktop` 白名单）；电源操作用 logind；
    用户列表用 AccountsService / `/etc/passwd` 的只读来源。
  - 登录前的软键盘、合成器宿主是已知难点：先完成 ADR（见
    `docs/decisions/README.md`），优先复用 Denial 已有能力，不得草率重写键盘。
- **新增依赖**：先查 `docs/reuse.md` 与现有 workspace 依赖，能复用就不新增。新增
  第三方依赖必须在 commit 中说明理由，并登记到 `docs/reuse.md`；涉及架构取舍时写
  `docs/decisions/NNNN-*.md`。许可必须与 GPL-3.0-or-later 兼容。

### 1.2 单进程 Rust + GPUI

- 每个组件是一个 Rust 二进制 + 一棵 GPUI 视图树，没有 bridge、没有第二运行时。
- 业务逻辑与平台能力放在可测试模块；GPUI view 只持有展示状态与实体，不在
  `render()` 里做 I/O、解析、排序或全量格式化。
- 平台能力（greetd、控制协议、D-Bus、logind、通知、设置源）通过 trait 隔离，测试
  注入 fake。

### 1.3 配置单一事实来源，高度可配置

- 每个组件必须有版本化的 `config.schema.json`，作为唯一事实来源，生成 Rust 绑定
  和 GPUI 设置页。禁止手写两套配置结构或重复表单。
- 可调行为（布局、密度、快捷键、默认值、功能开关）都要进入 schema，具备默认值、
  校验、迁移和文档。
- 会话组件配置放 `$XDG_CONFIG_HOME/denial-<name>/config.toml`，状态放
  `$XDG_STATE_HOME/denial-<name>/`，缓存放 `$XDG_CACHE_HOME/denial-<name>/`，
  运行期文件放 `$XDG_RUNTIME_DIR/denial-<name>/`。
- greeter 不读用户配置：只读系统级配置（`$XDG_CONFIG_DIRS/denial-<name>/config.toml`，
  由管理员维护）与 greetd 传入的 CLI / 环境。

### 1.4 目录结构统一

- 严格遵循第 3 节目录树与 [`docs/conventions.md`](docs/conventions.md)。新文件必须
  能明确归位；不能确定就先问，或先在文档中定规则。
- 组件之间禁止互相依赖；共享代码只能进 `crates/`。没有 `packages/`（Dart）。
- 禁止在仓库根目录堆临时脚本、笔记、构建产物、截图。

### 1.5 版本与桌面对齐

- 当前基线：Rust `1.98.0`、edition 2024；GPUI fork commit
  `559328586ce062d375fa6e79be13d8a8468b5ac4`；`denial-apps` 共享库 commit
  `1a91d9e3749c487d2a04b1e8fa43e889bb9f244f`；Denial commit
  `3ad35d8718a6000a3343ff802e4b6fbf1976f07c`。详见
  [`docs/compatibility.md`](docs/compatibility.md)。
- 不得单方面升级 Rust / GPUI / 共享库基线，不追浮动 `main`；升级必须同步更新
  `docs/compatibility.md`、锁文件并完成验证。

### 1.6 性能是功能

Denial 应用运行在 120Hz 手机和桌面上，CPU 先于 GPU 耗尽（每帧约 8.3ms）。沿用
`denial-apps/AGENTS.md` 的规则：

1. **列表虚拟化**：会超过一屏的列表用 `denial_look_gpui::island_list`
   （`list` / `uniform_list`）；禁止对 `Vec` 用 `overflow_y_scroll`。内容有界的
   页面（表单、固定数量的 island）可以用滚动 `div`，但要 `.cull_offscreen()` 与
   `.replay_scroll(...)`；横向滚动行与它的外层都要 `.restrict_scroll_to_axis()`，
   滚动行同样 `.replay_scroll(...)`。
2. **render 只构建，不计算**：`render()` 及其调用链不排序、不过滤、不解析、不读
   文件、不调 D-Bus、不格式化整张列表。数据变化时算好并存在 view 里。
3. **只在变化时 notify**：赋值前比较，`cx.notify()` 只在显示内容变化时调用；
   只有东西在动时才请求动画帧（`denial_look_gpui::motion::drive`）。
4. **高频状态独立成 entity**：进度、时钟、解码后的图片等不要放在主 view 里导致
   整窗重建；把不常变的部分（tab bar、底下的页面）做成独立 entity 并用
   `.cached(...)` 缓存，动画层叠在其上时尤其如此。
5. **慢活离开主线程**：图片解码、目录 / 文件读取、D-Bus 调用放
   `cx.background_spawn` 或异步任务，结果回来再 notify；帧不等待慢操作。
6. **图片只解码一次**：按约两倍显示尺寸解码，不按原图解码做缩略图；结果留在内存
   或 `~/.cache/<app>`。
7. **文本保持稳定**：整形后的文本按字符串缓存；不要在每帧重新格式化未变化文本。
8. **弹层用 modal**：对话框、sheet、picker 用 `denial_look_gpui::modal_island`
   放在 `modal_layer` 上，不用普通 `island` 盖在页面上。
9. **模糊和阴影不是问题**：按 Islands 规则使用；性能问题先看布局与绘制范围。
10. **先测再改**：性能改动给出前后数据（`phonewave/tools/phone-scroll-bench HOST
    PROCESS` 或等价测量），而不是“感觉更快”。

### 1.7 视觉验证由用户完成

- Agent 不截屏、不启动应用做视觉检查、不合成输入事件、不触发通知或其他可见事件，
  除非用户明确要求该次操作。
- 构建成功、测试通过不等于视觉验收。汇报时明确说明“未做视觉验证”。

### 1.8 不干扰用户会话

- 不登出、不重启或停止用户会话 / 合成器 / greetd / 显示管理器、不重启机器，
  除非用户明确要求。
- 不覆盖运行中进程映射的二进制。
- 测试不得写入用户真实配置 / 状态目录，使用临时 `XDG_*` 目录；greeter 的集成
  测试在测试机 / VM 上进行，并先得到用户同意。

### 1.9 安全与隐私

- 不在配置、日志或仓库中保存密钥、token、密码；凭据走系统 keyring / portal
  （greeter 的认证输入除外，见 1.1 的 greeter 规则）。
- 外部输入（文件、URL、D-Bus、控制协议响应、greetd 消息）必须校验边界。
- 最小权限，不以 root 运行；需要特权时通过 polkit / portal / logind 处理。

### 1.10 文档同步

- 行为、配置 schema、目录结构、协议变化必须同步更新 `docs/`。
- 每个组件必须有自己的 `README.md`。
- 重要架构取舍写成短 ADR：`docs/decisions/NNNN-<topic>.md`（模板见
  `docs/decisions/README.md`）。

## 2. 开工前检查清单

- [ ] 读 `AGENTS.md`、`README.md`、`docs/reuse.md`、`docs/architecture.md`
- [ ] 确认所需能力 Denial / GPUI fork / `denial-apps` 共享库是否已提供
- [ ] 确认要做的组件是否与 Denial Settings / Welcome / Polkit / 锁屏重叠；重叠时
      先写 ADR 并问用户
- [ ] 确认是会话组件（`apps/`）还是登录前组件（`greeters/`）
- [ ] 确认配置属于 Denial 设置、应用配置还是系统级 greeter 配置
- [ ] 确认版本基线（`docs/compatibility.md`）
- [ ] 确认任务不需要改动 Denial 或 `denial-apps`；若确实需要，先向用户说明

## 3. 统一目录结构

```text
denial-apps-gpui/
├── AGENTS.md
├── README.md
├── LICENSE.md
├── LICENSES/
├── .editorconfig
├── .gitignore
├── .cargo/config.toml          # jobs = -2，编译时给用户留出 CPU
├── rust-toolchain.toml         # Rust 1.98.0 + clippy + rustfmt
├── Cargo.toml                  # 根 workspace：apps/*、greeters/*、crates/*
├── Cargo.lock
├── apps/
│   └── <app>/                  # 会话内组件：控制面板、其他应用
│       ├── README.md
│       ├── Cargo.toml          # crate / binary：denial-<app>
│       ├── config.schema.json  # 配置唯一事实来源
│       ├── src/
│       │   ├── main.rs         # 仅做启动与参数解析
│       │   ├── lib.rs          # 可测试入口
│       │   ├── app/            # GPUI Application / Window、生命周期、单实例、动作
│       │   ├── config/         # schema 绑定、加载、校验、迁移、监听、设置页
│       │   ├── platform/       # 设置监听、控制协议、D-Bus / portal、通知
│       │   ├── features/       # 按功能划分：view / entity / state / service
│       │   └── ui/             # 应用内共享元素（基于 denial-look-gpui 组合）
│       ├── assets/             # 应用图标、图片、字体、ATTRIBUTION.md
│       ├── packaging/          # .desktop、metainfo、图标、打包脚本
│       └── docs/               # 可选：应用专属文档
├── greeters/
│   └── <greeter>/              # 登录前组件：OOBE、登录管理器（greetd greeter）与配套系统服务
│       ├── README.md
│       ├── Cargo.toml          # crate / binary：denial-<greeter>
│       ├── config.schema.json  # 系统级配置唯一事实来源
│       ├── src/
│       │   ├── main.rs
│       │   ├── lib.rs
│       │   ├── app/            # 启动、单实例、窗口 / 会话生命周期
│       │   ├── auth/           # 认证状态机（不落盘、不日志）
│       │   ├── greetd/         # greetd IPC 客户端与消息模型
│       │   ├── config/
│       │   ├── platform/       # logind、AccountsService、会话发现
│       │   └── ui/             # 登录界面（基于 denial-look-gpui）
│       ├── assets/
│       └── packaging/
├── crates/                     # 共享 Rust crate：denial-app-*、denial-greeter-*
├── docs/
│   ├── README.md
│   ├── architecture.md
│   ├── reuse.md
│   ├── configuration.md
│   ├── conventions.md
│   ├── development.md
│   ├── compatibility.md
│   └── decisions/
└── tools/                      # 仓库级脚本：new-app、check、package 等
```

## 4. 复用速查表

详细说明、源码位置与禁止事项见 [`docs/reuse.md`](docs/reuse.md)。

| 需求 | 使用 Denial 已有能力 | 不要做 |
| --- | --- | --- |
| GPUI 运行时与 Wayland | 固定 commit 的 `denialwm/gpui` fork：`gpui` + `gpui_platform`（`wayland` feature） | 换回上游 GPUI；自写 Wayland 客户端协议层（除 ADR 明确需要） |
| 主题 / 调色板 / 实时设置 | `denial-look`：`Look::load()`、`SettingsWatch`、`palette`、`motion`、`springs`、`mobile`、`words` | 自造颜色、圆角、透明度、动效；轮询 `settings.json` |
| 材料与控件 | `denial-look-gpui`：`island`、`glass_group`、`chip`、`modal_island`、`modal_layer`、`input`、`icon`、`island_list`、`motion`、`under_status_bar`、`zoom_app` | 自造玻璃 / 模糊 / 输入框 / 图标 / 列表 |
| 读取 Denial 设置 | `denial_look::settings()` / `Look::load()`（运行时 `settings.json` 优先） | 直接读合成器私有文件；复制设置项 |
| 修改 Denial 设置 | 控制协议 v1（`denialctl` / `control.sock`，带 revision） | 直接编辑 `~/.config/denial/settings.json` |
| 软键盘与文本输入 | `denial_look_gpui::input`（text-input-v3 / IME）+ Denial OSK | 自带键盘、候选栏；强制 show panel |
| 手机键盘避让 | `Window::handle_keyboard_inset` + `inset(height, duration)` 事件 | 自己上推整窗、写死键盘高度 / 时长 |
| 状态栏安全区 | `Window::handle_system_insets` + `denial_look_gpui::under_status_bar` | 画假状态栏 |
| 通知 | `org.freedesktop.Notifications`（Denial 通知中心） | 应用内 toast 冒充系统通知 |
| 文件选择 / 屏幕共享 / 权限 | xdg-desktop-portal（FileChooser / OpenURI / Access / ScreenCast / RemoteDesktop） | 自写系统文件对话框或抓屏 |
| 权限确认 / 提权 | Denial polkit agent、portal Access | 自己弹密码 / PIN 框 |
| 启动器与图标 | `.desktop` + hicolor 图标 + metainfo | 自建应用网格 / 启动器 |
| 系统状态与控制 | 控制协议 v1（`denialctl` / `control.sock`） | 读合成器私有状态或 socket |
| 壁纸 / 联系人等 | `denial-wallpaper`、`denial-contacts` 等共享库（需要时固定 commit 复用） | 重写 D-Bus 代理或数据模型 |
| 包更新（OOBE） | 各发行版包管理器（pacman / apt-get / dnf / zypper / apk / xbps-install），见 ADR-0009 | 依赖 `org.denialwm.Packages1` 或用 shell 拼接命令 |
| 首次启动向导 | 先查 Denial Welcome 的流程与标记，按 ADR 决定扩展 / 替代 / 并存 | 与 Welcome 同时运行两个向导 |
| 登录认证 | greetd IPC（PAM 由 greetd 处理）+ logind 电源 + AccountsService / `/etc/passwd` | 自己链接 PAM、以 root 运行、存密码 |

## 5. 配置与自定义规则

完整规范见 [`docs/configuration.md`](docs/configuration.md)。要点：

- `config.schema.json` 是唯一事实来源；`build.rs` 生成 Rust 类型，设置页由
  `denial-app-config-gpui`（计划中）按 schema 渲染。禁止手写重复表单。
- 优先级：内置默认值 < 系统配置（`XDG_CONFIG_DIRS`）< 用户配置 < 环境变量
  （`DENIAL_<APP>_<PATH>`）< CLI 参数。greeter 只有系统配置 + CLI / 环境。
- 配置为 TOML，保留用户注释与格式；写入用临时文件 + 原子重命名；损坏时保留
  `.bak` 并回退默认值。
- `schema_version` 必须显式；迁移链只增不改；迁移前备份，不静默丢数据。
- 非法值字段级回退默认值并告警；未知键保留并告警。
- 支持热重载的项在 schema 标注；需要重启的项在 UI 明示。
- 快捷键属于 action 注册表（GPUI `KeyBinding` / `Action`），默认绑定 + 用户覆盖，
  禁止在 view 里写死按键。
- 响应式布局：手机与桌面共用一套 view，使用 `denial-look` 的 `mobile` token、
  `app_zoom` / `zoom_app` 与窗口宽度断点；密度属于应用配置，缩放 / 字体 / 圆角 /
  动画减弱属于 Denial 设置。

## 6. 输入与软键盘规则

完整背景见 Denial 的 `docs/TEXT_INPUT_POLICY.md`、`docs/MOBILE_APP_INSETS.md`、
`docs/MOBILE_APP_MATERIALS.md`。

- 文本编辑用 `denial_look_gpui::input` 的共享文本输入框（走 GPUI fork 的
  text-input-v3 / IME）。Denial OSK 只在客户端触摸授权后弹出；应用不得伪造激活，
  也不得假设键盘立即显示。
- 失焦、关闭编辑器或请求隐藏面板时按协议正确 disable / hide；普通文本输入不需要
  额外协议。只有需要“关闭后再次点击同一编辑器仍能弹出”的自定义编辑器才使用
  `denial-text-input-panel-v1` dismissed 反馈，并校验 serial。
- 手机端键盘避让：`window.handle_keyboard_inset()` + `observe_keyboard_inset`，
  动画时长取自 `window.keyboard_inset()` 事件；或交给 shell 抬升。禁止写死
  `368`、`30%`、`450ms`。
- 顶部状态条：需要自绘顶部时用 `under_status_bar`（内部处理
  `set_self_managed` 与 `handle_system_insets`）；否则留给 Denial 状态条。
- 不拦截系统边缘手势；触摸目标、间距使用 `denial-look` 的移动端 token。
- greeter 在无 Denial 会话时没有 shell 的 OSK：其软键盘方案必须在 ADR 中决定，
  优先复用 Denial 已有实现，不得新写一套键盘。

## 7. 构建、检查与测试

工具链与完整流程见 [`docs/development.md`](docs/development.md)。

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `tools/check`（脚本落地后必须通过）
- 非专用机器编译至少留 4 个逻辑 CPU 空闲（`.cargo/config.toml` 设 `jobs = -2`，
  必要时 `-4`）。
- 不以截图 / golden 测试作为视觉验收；视觉验收由用户完成。

完成定义（Definition of Done）：

- [ ] 行为符合 `docs/reuse.md`，没有重复造轮子，没有重复 Denial 已有组件
- [ ] 配置 schema 已更新，Rust 绑定与设置页同步，文档同步
- [ ] 格式化、clippy、相关测试通过
- [ ] 性能相关改动有测量数据
- [ ] 未提交构建产物、临时文件或密钥
- [ ] 汇报中写明已运行和未运行的验证（含“未做视觉验证”）

## 8. Git 约定

- 提交信息：`<type>(<scope>): <summary>`，type 用 `feat` / `fix` / `docs` /
  `refactor` / `test` / `chore` / `build`；body 说明“为什么”。
- 一个提交只做一件逻辑上的事；不重写或强推共享历史。
- 提交 `Cargo.lock`；不提交 `target/`、本地构建输出与临时文件。
- 提交前检查 `git status` 与 `git diff`，确认无密钥、无无关改动。

## 9. 不确定时

- 以固定 commit 的 Denial、`denial-apps`、`denialwm/gpui` 源码与文档为准（见
  `docs/compatibility.md`）；先搜索、引用文件与行号，不要猜 API。
- 不添加“为将来预留”的占位服务、空抽象或未使用配置。
- 不确定是否该改 Denial 或 `denial-apps` 本身时，停下来问用户。
