# AGENTS.md — 在本仓库中工作

本文件是所有 AI agent 与协作者的硬性约定。开始任务前先读本文件，再按需阅读
`README.md` 和 `docs/README.md` 指向的文档。

## 0. 项目定位

- 本仓库为 [Denial](https://github.com/denialwm/denial) 桌面制作配套应用。Denial 是
  Rust（Smithay）写的 Wayland 合成器，外壳 UI 用 Flutter，桌面服务（软键盘、通知、
  启动器、锁屏、polkit、portal、设置等）由桌面自带。
- 技术栈固定：**Rust 原生宿主 + Flutter UI**。GPUI 原生应用属于上游
  `denialwm/denial-apps`，Shell 插件（顶栏、启动器等）属于 Denial 插件体系，都不要
  混进本仓库。
- 应用是 Denial 上的“一等公民”，但不是桌面本身：**不 fork Denial、不 patch 合成器、
  不内置桌面已经提供的服务。**

## 1. 硬性规则（不可协商）

### 1.1 先复用，再写代码

桌面已有的能力一律复用，完整清单与用法见 [`docs/reuse.md`](docs/reuse.md)：

- **软键盘**：使用 Wayland `text-input-v3`，由 Denial 自带 OSK 弹出。禁止在应用内
  实现、打包或内嵌任何屏幕键盘、候选栏、按键面板；禁止用
  `zwp_virtual_keyboard_v1` 伪造键盘；禁止绕过触摸激活策略强制弹出。
- **主题与外观**：跟随 Denial 设置与 `denial_flutter_sdk` 的
  `DenialApplicationTheme` / `materials.dart`。禁止硬编码颜色、圆角、透明度、
  阴影、动画时长。
- **窗口装饰**：标题栏、圆角、边框、阴影、焦点态由 Denial shell 绘制。应用内容
  edge-to-edge，不自绘 titlebar / 阴影，需要透明或玻璃时不得声明 opaque region。
- **系统级 UI 与服务**：通知、文件选择、权限确认、锁屏/认证、剪贴板、拖放、屏幕
  共享走 freedesktop 标准协议和 Denial 的 portal / polkit / 通知服务；禁止自造
  系统级 UI。
- **启动器入口**：`.desktop` 文件 + hicolor 图标 + AppStream metainfo；禁止自造
  应用网格 / 启动器。
- **Denial 状态**：控制协议 v1（`denialctl` 或
  `$XDG_RUNTIME_DIR/denial/control.sock`）与
  `$XDG_RUNTIME_DIR/denial/settings.json`。禁止访问合成器私有内部接口、私有 socket
  或未文档化的文件。
- **新增依赖**：先查 `docs/reuse.md` 与现有 workspace 依赖，能复用就不新增。新增
  第三方依赖必须在 commit 中说明理由，并登记到 `docs/reuse.md`；涉及架构取舍时写
  `docs/decisions/NNNN-*.md`。

### 1.2 Rust 与 Flutter 职责分离

- **Rust 宿主**负责全部系统集成：Wayland 窗口与 insets、D-Bus / portal、文件与
  进程、配置持久化、单实例、通知、控制协议、日志。
- **Flutter / Dart** 只负责 UI 与交互状态。Dart 中禁止直接 FFI、D-Bus、
  `Process.run`、读写系统路径。
- 两侧只通过本仓库统一的类型化 bridge 通信（见
  [`docs/architecture.md`](docs/architecture.md)）。禁止临时 MethodChannel、
  全局变量或文件轮询传状态。

### 1.3 配置单一事实来源，高度可配置

- 每个应用必须有版本化的配置 schema，作为唯一事实来源，生成 Rust / Dart 绑定和
  设置界面。禁止手写两套配置结构或重复表单。
- 可调行为（布局、密度、快捷键、默认值、功能开关）都要进入 schema，具备默认值、
  校验、迁移和文档。设置界面由 schema 驱动。
- 配置放 `$XDG_CONFIG_HOME/denial-<app>/config.toml`，状态放
  `$XDG_STATE_HOME/denial-<app>/`，缓存放 `$XDG_CACHE_HOME/denial-<app>/`，
  运行期文件放 `$XDG_RUNTIME_DIR/denial-<app>/`。禁止写 `$HOME` 根目录、当前目录
  或仓库内。
- Denial 已有的设置（主题、玻璃、圆角、字体、缩放、语言、动画减弱、输入法）不要
  复制成应用配置项，实时读取 Denial 设置。

### 1.4 目录结构统一

- 严格遵循第 3 节的目录树和 [`docs/conventions.md`](docs/conventions.md)。新文件
  必须能明确归位；不能确定就先问，或先在文档中定规则。
- 应用之间禁止互相依赖；共享代码只能进 `crates/` 或 `packages/`。
- 禁止在仓库根目录堆临时脚本、笔记、构建产物、截图。

### 1.5 版本与桌面对齐

- 当前基线：Flutter `3.50.3`、Dart SDK `^3.13.0`、Rust `1.98.0`、edition 2024，
  与 Denial 一致。详见 [`docs/compatibility.md`](docs/compatibility.md)。
- 不得单方面升级 Flutter / Dart / Rust 基线；升级必须同步更新
  `docs/compatibility.md`、锁文件并完成验证。
- 依赖 Denial 的 SDK、协议或 crate 时，锁定到已验证的 Denial commit 或已安装版本，
  不追浮动 `main`。

### 1.6 性能是功能

- 目标 120Hz（手机与高刷桌面），CPU 预算优先于 GPU。
- 列表必须虚拟化（`ListView.builder` / `SliverList`；禁止用 `Column` 铺长列表）。
- build / render 不做 I/O、解析、排序或全量格式化；重活放 Rust 异步任务或 Dart
  isolate；只在数据变化时通知 UI；图片按显示尺寸解码并缓存。
- 性能改动必须给出前后测量（帧时间 / CPU），而不是“感觉更快”。

### 1.7 视觉验证由用户完成

- Agent 不截屏、不启动应用做视觉检查、不合成输入事件、不触发通知或其他可见事件，
  除非用户明确要求该次操作。
- 构建成功、测试通过不等于视觉验收。汇报时明确说明“未做视觉验证”。

### 1.8 不干扰用户会话

- 不登出、不重启或停止用户会话 / 合成器、不重启机器，除非用户明确要求。
- 不覆盖运行中进程映射的二进制或引擎。
- 测试不得写入用户真实配置 / 状态目录，使用临时 `XDG_*` 目录。

### 1.9 安全与隐私

- 不在配置、日志或仓库中保存密钥、token、密码；凭据走系统 keyring 或 portal。
- 外部输入（文件、URL、D-Bus、控制协议响应）必须校验边界。
- 最小权限，不申请不需要的能力；应用默认不以 root 运行。

### 1.10 文档同步

- 行为、配置 schema、bridge 协议、目录结构变化必须同步更新 `docs/`。
- 每个应用必须有自己的 `apps/<app>/README.md`。
- 重要架构取舍写成短 ADR：`docs/decisions/NNNN-<topic>.md`（模板见
  `docs/decisions/README.md`）。

## 2. 开工前检查清单

- [ ] 读 `AGENTS.md`、`README.md`、`docs/reuse.md`、`docs/architecture.md`
- [ ] 确认所需能力 Denial 是否已提供，列出要复用的 SDK / 协议 / 服务
- [ ] 确认目录归属与命名（`docs/conventions.md`）
- [ ] 确认配置项属于 Denial 设置还是应用配置（`docs/configuration.md`）
- [ ] 确认版本基线（`docs/compatibility.md`）
- [ ] 确认任务不需要改动 Denial 本身；若确实需要，先向用户说明并得到同意

## 3. 统一目录结构

```text
denial-apps-flutter/
├── AGENTS.md
├── README.md
├── LICENSE.md
├── LICENSES/
├── .editorconfig
├── .gitignore
├── .cargo/config.toml          # jobs = -2，编译时给用户留出 CPU
├── Cargo.toml                  # Rust workspace：crates/* 与 apps/*/rust
├── apps/
│   └── <app>/
│       ├── README.md
│       ├── config.schema.json  # 配置唯一事实来源
│       ├── rust/               # 原生宿主 crate：denial-<app>-host
│       │   ├── Cargo.toml
│       │   ├── src/
│       │   └── tests/
│       ├── flutter/            # Flutter 应用：denial_<app>
│       │   ├── pubspec.yaml
│       │   ├── lib/
│       │   └── test/
│       ├── assets/             # 应用自己的图标、图片、字体
│       ├── packaging/          # .desktop、metainfo、图标、打包脚本
│       └── docs/               # 可选：应用专属文档
├── crates/                     # 共享 Rust crate：denial-app-*
├── packages/                   # 共享 Dart/Flutter package：denial_app_*
├── docs/
│   ├── README.md
│   ├── architecture.md
│   ├── reuse.md
│   ├── configuration.md
│   ├── conventions.md
│   ├── development.md
│   ├── compatibility.md
│   └── decisions/
├── tools/                      # 仓库级脚本：new-app、check、package 等
└── assets/                     # 共享品牌与占位资源（可选）
```

应用内部模块：

```text
apps/<app>/rust/src/
├── main.rs
├── lib.rs
├── app/            # 窗口、生命周期、单实例
├── bridge/         # 类型化 bridge（生成 + 手写适配）
├── config/         # 配置加载、校验、迁移、热重载
├── platform/       # Wayland、D-Bus、portal、denialctl、settings 监听
└── features/       # 按功能划分，与 Dart features/ 同名

apps/<app>/flutter/lib/
├── main.dart
├── app/            # 根 Widget、路由、生命周期
├── bridge/         # bridge 客户端（生成）
├── config/         # 配置绑定（生成）与设置页
├── features/       # 按功能划分，与 Rust features/ 同名
├── widgets/        # 应用内共享 Widget
└── theme/          # 仅做 Denial 主题接入，不定义颜色常量
```

## 4. 复用速查表

详细说明、源码位置与禁止事项见 [`docs/reuse.md`](docs/reuse.md)。

| 需求 | 使用 Denial 已有能力 | 不要做 |
| --- | --- | --- |
| 文本输入 / 软键盘 | Wayland `text-input-v3` + Denial OSK | 自带键盘、候选栏；强制 show panel |
| 手机键盘避让 | `denial-insets-manager-v1` v2 `get_keyboard_inset`，按 `inset(height, duration)` 动画 | 自己上推整窗、写死键盘高度 |
| 状态栏安全区 | `denial_insets_manager_v1.set_self_managed`（仅在需要自绘时） | 画假状态栏 |
| 主题 / 材料 | `denial_flutter_sdk/materials.dart`：`DenialApplicationTheme.fromShell`、`DenialApplicationFrame`、`DenialMaterial`、`DenialContentPane`、`DenialSurfaceGeometry` | 自造颜色、模糊、圆角、阴影 |
| Denial 设置 | `$XDG_RUNTIME_DIR/denial/settings.json`（含全部默认值的有效文档） | 读用户私有文档；复制设置项 |
| 标准明暗 / 强调色 | XDG Settings portal（`org.freedesktop.appearance`） | 自建主题同步协议 |
| 通知 | `org.freedesktop.Notifications`（Denial 通知中心） | 应用内 toast 冒充系统通知 |
| 系统文件选择 / 授权 | xdg-desktop-portal FileChooser / Access / RemoteDesktop / ScreenCast | 自写系统文件对话框或抓屏 |
| 权限确认 / 提权 | Denial polkit agent、portal Access | 自己弹密码 / PIN 框 |
| 启动器与图标 | `.desktop` + hicolor 图标 + metainfo | 自建应用网格 / 启动器 |
| 系统状态与控制 | 控制协议 v1（`denialctl` / `control.sock`） | 读合成器私有状态或 socket |
| 共享模型与协议 | `denial_sdk`、`denial_flutter_sdk`、`denial_wire_protocol` | 复制模型或重造协议 |
| 动画 / 圆角 / 弹簧 | Flutter SDK 的 tokens / motion / springs；Rust 侧参考 `denial-look` | 硬编码时长与曲线 |

## 5. 配置与自定义规则

完整规范见 [`docs/configuration.md`](docs/configuration.md)。要点：

- `apps/<app>/config.schema.json` 是唯一事实来源，生成 Rust / Dart 绑定与设置页。
- 优先级：内置默认值 < 系统配置（`XDG_CONFIG_DIRS`）< 用户配置 < 环境变量
  （`DENIAL_<APP>_<PATH>`）< CLI 参数。
- 配置为 TOML，保留用户注释与格式；写入用临时文件 + 原子重命名。
- `schema_version` 必须显式；迁移链只增不改；迁移前备份，不静默丢数据。
- 非法值字段级回退默认值并告警，不崩溃；未知键保留并告警。
- 支持热重载的项在 schema 标注；需要重启的项在 UI 明示。
- 快捷键属于 action 注册表，默认绑定 + 用户覆盖，禁止写死按键。
- 响应式布局：compact / regular / expanded，覆盖手机与桌面；密度属于应用配置，
  缩放 / 字体 / 圆角 / 动画减弱属于 Denial 设置。

## 6. 输入与软键盘规则

完整背景见 Denial 的 `docs/TEXT_INPUT_POLICY.md` 与 `docs/MOBILE_APP_INSETS.md`。

- 文本编辑使用标准 Wayland `text-input-v3`；Denial 的 OSK 只在客户端触摸授权后
  弹出，应用不得伪造激活，也不得假设键盘立即显示。
- 默认使用 Flutter `TextField` / `EditableText` 的标准输入路径；若 Rust 宿主直接
  接管 text-input，必须通过 bridge 暴露单一文本状态，不能两套状态并存。
- 失焦、关闭编辑器或请求隐藏面板时按协议正确 disable / hide；需要“关闭后可再次
  点击同一编辑器弹出”的客户端，使用可选的 `denial-text-input-panel-v1` dismissed
  反馈，不要自己模拟键盘状态。
- 手机端优先使用 compositor 的 keyboard inset 自行布局（v2），动画时长取自
  `inset(height, duration)` 事件；否则让 shell 负责抬升。禁止写死 `368` 或 `30%`。
- 不拦截系统边缘手势；触摸目标遵循 Denial 的触摸尺寸 token。

## 7. 构建、检查与测试

工具链与完整流程见 [`docs/development.md`](docs/development.md)。

- Rust：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、
  `cargo test --workspace`
- Dart / Flutter：`dart format --output=none --set-exit-if-changed .`、
  `flutter analyze`、`flutter test`
- 仓库级检查：`tools/check`（脚本落地后必须通过）
- 编译任务在非专用机器上至少留 4 个逻辑 CPU 空闲（Rust 用 `jobs = -2`；Flutter /
  Dart 不要无限制并行）。
- 不要直接从包管理的 `/usr/lib` 运行 Flutter 工具；需要匹配 Denial 的 Flutter /
  Dart 时使用 `denial-plugins prepare` 给出的可写路径或等价安装。
- 不以 golden / 截图测试作为视觉验收；视觉验收由用户完成。

完成定义（Definition of Done）：

- [ ] 行为符合 `docs/reuse.md`，没有重复造轮子
- [ ] 配置 schema 已更新并生成绑定，文档同步
- [ ] 格式化、静态检查、相关测试通过
- [ ] 未提交构建产物、临时文件或密钥
- [ ] 在汇报中写明已运行和未运行的验证（含“未做视觉验证”）

## 8. Git 约定

- 提交信息：`<type>(<scope>): <summary>`，type 用 `feat` / `fix` / `docs` /
  `refactor` / `test` / `chore` / `build`；body 说明“为什么”。
- 一个提交只做一件逻辑上的事；不重写或强推共享历史。
- 提交 `Cargo.lock` 与 `pubspec.lock`；不提交 `target/`、`build/`、`.dart_tool/`、
  `.flutter-plugins*`、本地覆盖文件。
- 提交前检查 `git status` 与 `git diff`，确认无密钥、无无关改动。

## 9. 不确定时

- 以 Denial 固定 commit 的源码与文档为准（见 `docs/compatibility.md`）；先搜索、
  引用文件与行号，不要猜 API。
- 不添加“为将来预留”的占位服务、空抽象或未使用配置。
- 不确定是否该改 Denial 本身时，停下来问用户。
