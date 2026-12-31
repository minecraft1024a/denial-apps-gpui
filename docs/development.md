# 开发指南

当前仓库处于“约定先行”的初始阶段：还没有组件代码，根 Cargo workspace、共享 crate
与 `tools/` 脚本会在第一个组件落地时一起建立。本页的命令在脚本尚未落地时标注为
“计划”。

## 1. 环境

| 工具 | 版本 | 说明 |
| --- | --- | --- |
| Linux | Wayland 会话 | 运行会话组件需要 Denial 会话（或兼容 Wayland 合成器） |
| Rust | `1.98.0` + clippy + rustfmt | 与 Denial 一致；由 `rust-toolchain.toml` 固定 |
| C/C++ 工具链与系统库 | 按 GPUI 要求 | 首次构建按 `denialwm/gpui` 与 `denial-apps` 的构建说明安装依赖 |
| Denial | 基线 commit | 仅用于阅读源码 / 文档与联调；不需要改 Denial |
| `denialctl` | 随 Denial | 调试控制协议（可选） |

版本基线详见 [`compatibility.md`](compatibility.md)。本仓库不需要 Flutter / Dart。

## 2. 参考 checkout 与依赖固定

不要在仓库内放上游 checkout。放在仓库外（如 `~/src/`），并固定到基线 commit：

```sh
git clone https://github.com/denialwm/denial.git ~/src/denial
git -C ~/src/denial checkout 3ad35d8718a6000a3343ff802e4b6fbf1976f07c

git clone https://github.com/denialwm/denial-apps.git ~/src/denial-apps
git -C ~/src/denial-apps checkout 1a91d9e3749c487d2a04b1e8fa43e889bb9f244f

git clone https://github.com/denialwm/gpui.git ~/src/gpui
git -C ~/src/gpui checkout 559328586ce062d375fa6e79be13d8a8468b5ac4

# denial-apps 的根 workspace 里 camera / clock-service 引用同级 phonewave；
# 用本机 path checkout 时需要它，否则 cargo 加载 workspace 会失败。
git clone https://github.com/denialwm/phonewave.git ~/src/phonewave
```

- 提交的根 `Cargo.toml` 用 `git = "...", rev = "<commit>"` 固定 `gpui`、
  `gpui_platform`、`denial-look`、`denial-look-gpui` 等依赖，保证 clone 后可复现
  构建。`denial-look-gpui` 对 `gpui` 使用仓库外的相对路径，所以根 `Cargo.toml`
  还必须加：

  ```toml
  [patch."https://github.com/denialwm/denial-apps.git"]
  gpui = { git = "https://github.com/denialwm/gpui.git", rev = "559328586ce062d375fa6e79be13d8a8468b5ac4" }
  ```

  否则 Cargo 会报 `no matching package named gpui`。本地开发需要改上游或离线构建时，
  用 `.cargo/config.toml` 的 `[patch]`（或命令行 `--config`）临时指向 `~/src/gpui`、
  `~/src/denial-apps`；不要把绝对路径提交进 `Cargo.toml`，提交前恢复为固定 rev。
- `denial-look-gpui` 的 `gpui` 依赖在其 `Cargo.toml` 中是相对路径
  `../../../gpui/crates/gpui`（相对 `denial-apps/libraries`）；无论 git 还是 path
  方式，都必须保证只解析出一份 GPUI。

## 3. 日常命令（第一个组件落地后生效）

在仓库根目录：

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 仓库级检查（计划：schema 校验、生成物 / 依赖登记检查）
tools/check
```

运行单个组件：

```sh
cargo run --release -p denial-<name>
# 或安装后从 Denial 启动器 / greetd 启动（更接近真实环境）
```

- 非专用机器编译时至少留 4 个逻辑 CPU 空闲：`.cargo/config.toml` 设 `jobs = -2`
  （必要时命令行 `-j` 或改 `-4`）。
- 运行 / 调试时使用独立的临时 XDG 目录，避免污染真实配置：

```sh
tmp=$(mktemp -d)
chmod 700 "$tmp"
XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/state" \
XDG_CACHE_HOME="$tmp/cache" XDG_RUNTIME_DIR="$tmp/run" \
  ./target/release/denial-<name>
```

（`XDG_RUNTIME_DIR` 权限需为 0700；临时目录里没有 Denial 的 `settings.json` 时，
`denial-look` 回退到用户文件或默认值。）

- 不要在运行中的 Denial 会话里做破坏性操作（重启会话、覆盖引擎等），见
  `AGENTS.md` 第 1.8 节。
- 不要启动应用做视觉检查或截屏；视觉验收由用户在真实会话中完成。
- 手机行为（`DENIAL_SHELL_PROFILE=mobile`、`under_status_bar`、键盘 inset）在
  真机 / 测试机上由用户验收；可用 `phonewave/tools/phone-scroll-bench HOST PROCESS`
  测量滚动性能（如果环境具备）。

## 4. 新增一个组件

先写清楚前 4 步再写代码：

1. **定类别**：会话组件（`apps/<name>/`）还是登录前组件（`greeters/<name>/`）？
2. **定名与边界**：短名、应用 ID（`org.denialwm.<Name>` 或自有域名）、一句话
   定位；确认不与 Denial Settings / Welcome / Polkit / 锁屏 / shell 重复
   （见 `reuse.md` 第 10 节）；重叠时先写 ADR 并问用户。
3. **列复用清单**：写出要用的 GPUI fork 能力、`denial-look` / `denial-look-gpui`
   元素、Denial 服务（OSK、控制协议、portal、通知、greetd、logind……），确认没有
   需要自己重造的部分；需要改 Denial 或 `denial-apps` 就先停下来问。
4. **写 README 骨架与 ADR（如需要）**：`<dir>/README.md`（用途、复用的能力、已知
   限制）；greeter / OOBE / 控制面板先完成对应 ADR。
5. **建目录**：按 `conventions.md` 第 3 / 4 节创建 `Cargo.toml`、`config.schema.json`、
   `src/`、`assets/`、`packaging/`；把组件加入根 workspace。
6. **最小闭环**：无装饰透明窗口、单实例、日志、配置加载、`Look::load()` +
   `SettingsWatch`、`zoom_app`、`under_status_bar` / `handle_keyboard_inset`（按
   需要）；先跑通 `cargo test`。
7. **界面**：只用 `denial-look-gpui` 的元素与 `denial-look` 的 token；按材料选择
   顺序组合 island / glass group / chip / modal；用 `denial_look_gpui::input` 做
   文本输入；列表用 `island_list`。
8. **配置**：写 `config.schema.json`，接入绑定、校验、迁移、热重载与设置页。
9. **测试与打包**：单元 / 集成测试、`.desktop`、图标、metainfo、许可与归属；
   greeter 还要有 greetd 配置示例与安全测试。
10. **收尾**：更新 `docs/` 索引与 `docs/reuse.md` 依赖表（如新增依赖）、跑
    `tools/check`、请用户做视觉验证。

## 5. 测试策略

- **配置**：默认值、优先级、非法值回退、未知键保留、迁移链、原子写入、监听防抖。
- **平台层**：trait + fake；控制协议编解码、revision 冲突、错误映射；设置读取在
  运行时文件 / 用户文件 / 缺失时的回退。
- **Greeter**：
  - greetd IPC 消息模型与客户端（用 fake socket / 内存流）。
  - 认证状态机：消息顺序、取消、超时、失败次数、密码不落日志 / 配置、内存清零。
  - 用户列表过滤（隐藏系统账号）、会话白名单（只允许 Denial 会话）。
  - 电源操作参数校验；不暴露任意命令执行。
- **GPUI**：纯状态 / reducer 单测；渲染与交互由用户在真实会话中验收；不做截图 /
  golden 视觉验收。
- **集成**：临时 `XDG_*` 目录 + 真实二进制，验证启动、单实例、配置热重载、退出
  清理；不依赖真实用户会话。
- **Greeter 集成**：只在测试机 / VM 上进行，先得到用户同意；不重启用户当前的
  greetd / 显示管理器会话。

## 6. 调试

- 日志：`RUST_LOG=debug`（默认 info，stderr）；不输出用户内容或凭据。greeter 的
  认证路径必须逐条审查日志语句。
- Denial 状态：`denialctl status`、`denialctl outputs`、`denialctl windows --json`；
  设置看 `$XDG_RUNTIME_DIR/denial/settings.json`；颜色 / 壁纸强调色看
  `$XDG_STATE_HOME/denial/accent-color-v1`。
- GPUI：开发构建可使用 GPUI 的 inspector（如 fork 支持）；调试配置不提交。
- Greeter：用 fake greetd 客户端做本地状态机调试；真实认证只在测试机 / VM 验证；
  greetd 的日志与 PAM 交互按 `greetd(5)` / `greetd-ipc(7)` 排查。
- 测试主题回退时，用临时 XDG 目录模拟“没有 Denial 会话”的环境。

## 7. 排错

| 现象 | 排查方向 |
| --- | --- |
| 手机点输入框软键盘不弹 | 是否用了 `denial_look_gpui::input`；是否走标准 text-input-v3；是否由触摸触发；失焦 / hide 后是否正确 disable；不要程序化强弹 |
| 键盘弹出后输入框被遮挡 | 是否 `window.handle_keyboard_inset()` + `observe_keyboard_inset` 按事件布局，或交给 shell 抬升；不要写死高度 / 时长 |
| 顶部内容被状态栏遮挡 | 是否用 `under_status_bar` / `handle_system_insets`；不要自己画假状态栏 |
| 窗口有系统标题栏 / 圆角不对 | 窗口是否无客户端装饰、edge-to-edge；外框由 Denial shell 画 |
| 透明 / 玻璃失效或发黑 | 是否声明 opaque region；窗口背景是否用 `backing(&look)`；需要模糊的组是否用 `Styled::backdrop_blur`；是否误画了壁纸 / 截图 |
| 颜色 / 圆角不跟随 Denial | 是否硬编码常量；是否用 `Look::load()` + `SettingsWatch`；是否直接读文件而不是 `denial_look::settings()` |
| 设置提交被拒绝 | 是否走控制协议并带正确 revision；不要直接改 `settings.json` |
| 配置改了不生效 | schema 是否标了 `x-hot-reload`；监听是否在目录上（原子替换）；新快照是否原子切换并 notify |
| 配置被写坏 | 是否用 `toml_edit` 保留格式、临时文件原子重命名；损坏时是否保留 `.bak` |
| 列表滚动掉帧 | 是否用 `island_list`；是否有 `overflow_y_scroll` 铺 `Vec`；render 里是否做计算 / I/O；慢活是否离开主线程；横向滚动是否按轴隔离 |
| 弹层滚动穿透 | 是否用了 `modal_island` + `modal_layer`，而不是普通 `island` |
| 单实例失效 | 会话总线名 / 运行目录锁是否按应用 ID 建立；第二实例是否转交参数后退出 |
| Greeter 无法认证 / 卡住 | greetd socket 路径与权限；消息顺序（create_session → 响应 → start_session）；PAM 消息是否显示；取消 / 超时处理；不要在日志里打印密码 |
| Greeter 无法启动会话 | 会话 `Exec=` 是否白名单内的 `denial-session`；运行用户与权限；`--start-locked` 只用于自动登录场景 |
| 构建很卡或占用过高 | `jobs = -2` 是否生效；是否在非专用机器上满核编译 |

## 8. 发布 / 打包检查清单

- [ ] 版本号与 git tag 一致；CHANGELOG / README 更新
- [ ] release 构建（LTO、strip），无调试符号与临时日志
- [ ] `.desktop`、图标（512px）、metainfo、D-Bus service 文件（如有）齐全
- [ ] Greeter：greetd 配置示例、会话文件、打包脚本与安全审查
- [ ] 许可与第三方归属完整
- [ ] 推送到 `main` 后 `.github/workflows/pacman-repo.yml` 自动构建
      `x86_64` / `aarch64` 包并更新 `pacman-x86_64` / `pacman-aarch64` Release
      （本地构建与客户端配置见 [`../tools/packaging/README.md`](../tools/packaging/README.md)）
- [ ] 在 Denial 会话中由用户完成视觉与交互验收；greeter 在测试机 / VM 验收
- [ ] 卸载 / 升级不会破坏用户配置（schema 迁移可回退）

## 9. 提交前检查清单

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `tools/check`（脚本落地后）
- [ ] schema 与绑定 / 设置页同步；文档已更新
- [ ] 性能相关改动有测量数据
- [ ] `git diff` 无密钥、无本机绝对路径、无无关改动
