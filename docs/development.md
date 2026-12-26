# 开发指南

当前仓库处于“约定先行”的初始阶段：还没有应用代码，根 Cargo workspace、Dart
依赖与 `tools/` 脚本会在第一个应用落地时一起建立。本页的命令在脚本尚未落地时
标注为“计划”。

## 1. 环境

| 工具 | 版本 | 说明 |
| --- | --- | --- |
| Linux | Wayland 会话 | 运行应用需要 Denial 会话（或兼容 Wayland 合成器） |
| Rust | `1.98.0` + clippy + rustfmt | 与 Denial 的 `rust-toolchain.toml` 一致；用 `rustup override` 或 `rust-toolchain.toml` 固定 |
| Flutter | `3.50.3`（Dart `^3.13.0`） | 与 Denial 的 SDK `environment` 一致 |
| Denial | 基线 commit | 仅用于阅读源码 / 文档与联调；不需要改 Denial |
| `denialctl` | 随 Denial | 调试控制协议（可选） |

版本基线详见 [`compatibility.md`](compatibility.md)。

关于 Flutter / Dart 来源：

- 优先使用与 Denial 同版本的 Flutter 3.50.3。安装了 `denial-plugin-manager` 时，
  `denial-plugins prepare` 会给出匹配的可写 Flutter / Dart 路径；可以借用其工具链，
  但独立应用不套用插件编译流程。
- 不要直接从包管理的 `/usr/lib` 运行 Flutter 工具（会写缓存锁）。
- 应用自带自己的 Flutter 引擎（随应用打包），与合成器内嵌的引擎互不影响；但版本
  仍与基线对齐，避免两套 Dart 工具链。

## 2. 获取 Denial 源码作为参考

不要在仓库内放 Denial 的 checkout。放在仓库外（如 `~/src/denial`），并固定到
基线 commit：

```sh
git clone https://github.com/denialwm/denial.git ~/src/denial
git -C ~/src/denial checkout <baseline-commit>
```

需要查阅的文档与源码见 [`README.md`](README.md) 的“上游资料”。

本地依赖 Denial 的 Dart SDK / Rust crate 时：

- Dart：提交的 `pubspec.yaml` 用固定 commit 的 git 依赖；本地开发在
  `pubspec_overrides.yaml`（已 gitignore）里指向 `~/src/denial/packages/...`。
- Rust：workspace 用 `git = ..., rev = ...`；本地调试用 `[patch]`（不提交绝对
  路径）。

## 3. 日常命令（第一个应用落地后生效）

在仓库根目录：

```sh
# Rust workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Dart / Flutter（在每个 app 或 package 目录，或按 workspace 批量）
dart format --output=none --set-exit-if-changed .
flutter analyze
flutter test

# 仓库级检查（计划：格式、生成物未漂移、schema 校验、依赖登记）
tools/check
```

运行单个应用：

```sh
cd apps/<app>/rust
cargo run --release
# 或安装后从 Denial 启动器启动（更接近真实环境）
```

- 非专用机器编译时至少留 4 个逻辑 CPU 空闲：根 `.cargo/config.toml` 设
  `jobs = -2`；Flutter / Dart 不要无限制并行。
- 运行 / 调试时使用独立的临时 XDG 目录，避免污染真实配置：

```sh
tmp=$(mktemp -d)
XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/state" \
XDG_CACHE_HOME="$tmp/cache" XDG_RUNTIME_DIR="$tmp/run" \
  ./target/release/denial-<app>
```

（`XDG_RUNTIME_DIR` 权限需为 0700；临时目录里没有 Denial 的 `settings.json` 时，
应用应回退到默认主题。）

- 不要在运行中的 Denial 会话里做破坏性操作（重启会话、覆盖引擎等），见
  `AGENTS.md` 第 1.8 节。
- 不要启动应用做视觉检查或截屏；视觉验收由用户在真实会话中完成。

## 4. 新增一个应用

按顺序执行，前 3 步先写清楚再写代码：

1. **定名**：选短名 `<app>`、应用 ID `<app-id>`（`org.denialwm.<Name>` 或自有
   域名）、一句话定位；确认不与 Denial 自带能力重复（见 `reuse.md`）。
2. **列复用清单**：写出要用到的 Denial 能力（软键盘、主题、portal、通知、
   control 协议……），确认没有需要自己重造的部分；需要改 Denial 就先停下来问。
3. **写 README 骨架**：`apps/<app>/README.md`（用途、复用的 Denial 能力、已知
   限制）。
4. **建目录**：按 `conventions.md` 第 3 节创建 `rust/`、`flutter/`、`assets/`、
   `packaging/`；把应用加入根 Cargo workspace 与 Dart workspace。
5. **Rust 宿主最小闭环**：无装饰 Wayland 窗口、单实例、日志、配置加载、bridge
   启动、读取 Denial 设置；先跑通 `cargo test`。
6. **Flutter 最小闭环**：`DenialApplicationTheme.fromShell` +
   `DenialApplicationFrame`，通过 bridge 拿到主题快照与一条真实数据；确保
   透明窗口与 `GL_EXT_shader_framebuffer_fetch` 处理正确。
7. **配置 schema**：写 `config.schema.json`，生成绑定与设置页，接入热重载。
8. **输入**：用标准 `TextField` / text-input-v3 验证软键盘行为（手机）；需要时
   接入 keyboard inset。
9. **测试与打包**：Rust 单元 / 集成测试、Dart 单元 / Widget 测试、`.desktop`、
   图标、metainfo、许可与归属。
10. **收尾**：更新 `docs/` 索引与 `docs/reuse.md` 的依赖表（如新增依赖）、跑
    `tools/check`、请用户做视觉验证。

第一个应用还需要先完成 ADR-0001 ~ ADR-0004（见 `architecture.md` 第 10 节）。

## 5. 测试策略

- **Rust**
  - 配置：默认值、优先级、非法值回退、未知键保留、迁移链、原子写入、监听防抖。
  - bridge：编解码往返、版本不匹配、错误映射、背压 / 过期 revision 丢弃。
  - 平台：trait + fake；Wayland / insets 用纯数据逻辑测试（高度、时长、状态机）。
  - 设置读取：`settings.json` 有效文档、缺失回退、原子替换。
- **Dart / Flutter**
  - 配置模型与设置页：schema 渲染、校验、恢复默认、搜索、重启提示。
  - feature 状态与控制器：fake bridge 注入。
  - Widget：交互、键盘可达性、语义标签、reduced motion 下动画关闭。
  - 不做 golden / 截图对比作为视觉验收。
- **集成**：临时 XDG 目录 + 真实二进制，验证启动、单实例、配置热重载、退出清理；
  不依赖真实用户会话。

## 6. 调试

- Rust 日志：`RUST_LOG=debug`（默认 info，写 stderr）；日志不输出用户内容或密钥。
- bridge：开发构建可打印消息类型与耗时，不打印完整 payload。
- Denial 状态：`denialctl status`、`denialctl outputs`、`denialctl windows --json`；
  设置看 `$XDG_RUNTIME_DIR/denial/settings.json`。
- Flutter：`flutter run` 仅用于开发调试；注意默认 Linux runner 的 GTK 窗口装饰
  必须关闭，调试配置不要提交。
- 测试配置 / 主题回退时，用临时 XDG 目录模拟“没有 Denial 会话”的环境。

## 7. 排错

| 现象 | 排查方向 |
| --- | --- |
| 手机点输入框软键盘不弹 | 是否走标准 text-input-v3；是否由触摸触发；是否在失焦 / 隐藏后正确 disable；不要程序化强弹 |
| 键盘弹出后输入框被遮挡 | 用 keyboard inset v2 按 `inset(height, duration)` 布局，或交给 shell 抬升；不要写死高度 |
| 窗口有系统标题栏 / 圆角不对 | 是否误用了 Flutter 默认 GTK runner 的客户端装饰；窗口应 edge-to-edge，外框由 Denial shell 画 |
| 透明 / 玻璃失效或发黑 | 宿主是否声明 opaque region；是否在图形初始化前禁用 `GL_EXT_shader_framebuffer_fetch`；是否在应用内叠加了整窗模糊 |
| 颜色 / 圆角不跟随 Denial | 是否硬编码了常量；是否读取 `$XDG_RUNTIME_DIR/denial/settings.json` 并监听；是否误用 `forWindowSurfaces()` |
| 配置改了不生效 | schema 是否标了 `x-hot-reload`；文件监听是否在监听目录（原子替换）；新快照 revision 是否被 UI 丢弃 |
| 配置被写坏 | 是否用 `toml_edit` 保留格式、临时文件原子重命名；损坏时是否保留 `.bak` |
| 单实例失效 | 会话总线名 / 运行目录锁是否按应用 ID 建立；第二实例是否转交参数后退出 |
| 构建很卡或占用过高 | `jobs = -2` 是否生效；是否在非专用机器上满核编译 |

## 8. 发布 / 打包检查清单

- [ ] 版本号与 git tag 一致；CHANGELOG / README 更新
- [ ] release 构建（LTO、strip），无调试符号与临时日志
- [ ] `.desktop`、图标（512px）、metainfo、D-Bus service 文件（如有）齐全
- [ ] 许可与第三方归属完整
- [ ] 在 Denial 会话中由用户完成视觉与交互验收
- [ ] 卸载 / 升级不会破坏用户配置（schema 迁移可回退）

## 9. 提交前检查清单

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `dart format --output=none --set-exit-if-changed .`
- [ ] `flutter analyze`
- [ ] `flutter test`
- [ ] `tools/check`（脚本落地后）
- [ ] 生成物与 schema 同步；文档已更新
- [ ] `git diff` 无密钥、无本机绝对路径、无无关改动
