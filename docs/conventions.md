# 目录与命名约定

本仓库要求“文件结构必须统一”。新组件、共享 crate、脚本、文档一律按本页归位；
不能归位说明结构需要演进，先改文档并写 ADR。

## 1. 仓库布局

```text
.
├── AGENTS.md                  # agent 硬性规则
├── README.md
├── LICENSE.md
├── LICENSES/                  # 项目 / 第三方许可全文
├── .editorconfig
├── .gitignore
├── .cargo/config.toml         # jobs = -2，编译时给用户留出 CPU
├── .github/workflows/         # CI：自动构建 Arch 包并发布 pacman 软件源
├── rust-toolchain.toml        # Rust 1.98.0 + clippy + rustfmt
├── Cargo.toml                 # 根 workspace（第一个组件落地时建立）
├── Cargo.lock
├── apps/                      # 会话内组件：控制面板、其他应用
├── greeters/                  # 登录前组件：OOBE、登录管理器（greetd greeter）与配套系统服务
├── crates/                    # 共享 Rust crate：denial-app-*、denial-greeter-*
├── docs/                      # 仓库级文档与 ADR
└── tools/                     # 仓库级脚本与打包配方（packaging/arch/PKGBUILD）
```

- 根目录只允许放仓库级元文件（`AGENTS.md`、`README.md`、`LICENSE.md`、
  `.editorconfig`、`.gitignore`、`.cargo/`、`.github/`、`rust-toolchain.toml`、
  `Cargo.toml`、`Cargo.lock`），其他文件一律归位。
- 不建立没有内容的“预留目录”；空目录用说明性 README 说明用途。
- 没有 `packages/`：本仓库不使用 Flutter / Dart。

### 根 `Cargo.toml`（第一个组件落地时）

```toml
[workspace]
resolver = "3"
members = ["apps/*", "greeters/*", "crates/*"]

[workspace.package]
license = "GPL-3.0-or-later"
publish = false
edition = "2024"

[profile.release]
lto = "thin"
strip = true
codegen-units = 1
```

- 共享依赖（`gpui`、`gpui_platform`、`denial-look`、`denial-look-gpui`、`serde`、
  `serde_json`、`zbus`、`toml_edit` 等）统一放 `[workspace.dependencies]`，固定
  `rev` 或精确版本，子 crate 用 `workspace = true` 引用。
- `denial-look-gpui` 对 `gpui` 使用仓库外相对路径，根 `Cargo.toml` 必须加
  `[patch."https://github.com/denialwm/denial-apps.git"]` 将 `gpui` 指向同一个
  `denialwm/gpui` commit（见 [`reuse.md`](reuse.md) 1.4）。
- 发布 profile 与 `denial-apps` 保持一致（`lto = "thin"`、`strip = true`、
  `codegen-units = 1`）。

## 2. 命名规则

| 对象 | 规则 | 示例 |
| --- | --- | --- |
| 会话组件目录 | 小写短名，`snake_case` | `apps/notes/`、`apps/oobe/` |
| 登录前组件目录 | 小写短名，`snake_case` | `greeters/login/` |
| 组件 crate / 二进制 | `denial-<name>` | `denial-notes`、`denial-login` |
| 共享 crate（会话） | `denial-app-<topic>` | `denial-app-config`、`denial-app-config-gpui` |
| 共享 crate（greeter） | `denial-greeter-<topic>` | `denial-greeter-greetd` |
| 应用 ID / 窗口 app_id | 反向域名 + PascalCase | `org.denialwm.Notes`（非官方组件用自有域名） |
| `.desktop` 文件 | `<app-id>.desktop` | `org.denialwm.Notes.desktop` |
| 图标 | `<app-id>.png`，512×512 | `org.denialwm.Notes.png` |
| metainfo | `<app-id>.metainfo.xml` | `org.denialwm.Notes.metainfo.xml` |
| 配置 / 状态目录 | `denial-<name>` | `~/.config/denial-notes/config.toml` |
| Rust 文件 / 模块 | `snake_case.rs` | `keyboard_inset.rs` |
| 类型 / 枚举 | PascalCase | `EditorConfig` |
| 常量 / 函数 / 字段 | snake_case；常量 SCREAMING_SNAKE | `default_inset`、`INSET` |
| feature 目录 | `snake_case` 领域名词 | `features/editor/`、`features/users/` |

- 应用 ID 一旦发布不得更改（影响 desktop 文件、portal 权限记录、配置目录与通知
  归属）。
- 非官方组件不要冒用 `org.denialwm.*`；使用自己控制的反向域名。
- 窗口 `app_id` 与桌面文件 ID 一致；Greeter 的窗口 / layer-shell 标识在 ADR-0001
  中确定。

## 3. 会话组件解剖（`apps/<name>/`）

```text
apps/<name>/
├── README.md                  # 必需：用途、构建、配置、复用说明、已知限制、归属
├── Cargo.toml                 # package.name = "denial-<name>"，[[bin]] 同名
├── config.schema.json         # 配置唯一事实来源
├── src/
│   ├── main.rs                # 仅做参数解析、日志、调用 lib 入口
│   ├── lib.rs                 # 可测试入口、模块导出
│   ├── app/                   # GPUI Application / Window、生命周期、单实例、Action
│   ├── config/                # schema 绑定、加载、校验、迁移、监听、设置页
│   ├── platform/              # SettingsWatch / Look、控制协议、D-Bus / portal、通知
│   ├── features/<name>/       # 一个功能的 view / entity / state / service
│   └── ui/                    # 应用内共享元素（组合 denial-look-gpui）
├── assets/
│   ├── org.denialwm.<Name>.png
│   ├── org.denialwm.<Name>.svg
│   └── ATTRIBUTION.md         # 有第三方资源时必需
├── packaging/
│   ├── org.denialwm.<Name>.desktop
│   ├── org.denialwm.<Name>.metainfo.xml
│   └── （发行版打包脚本，如有）
└── docs/                      # 可选：应用专属设计说明
```

## 4. 登录前组件解剖（`greeters/<name>/`）

```text
greeters/<name>/
├── README.md
├── Cargo.toml                 # package.name = "denial-<name>"
├── config.schema.json         # 系统级配置唯一事实来源
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── app/                   # 启动、单实例、窗口 / 会话生命周期
│   ├── auth/                  # 认证状态机（凭据不落盘、不日志）
│   ├── greetd/                # greetd IPC 消息模型与客户端
│   ├── config/
│   ├── platform/              # logind、AccountsService、会话发现
│   └── ui/                    # 登录界面（denial-look-gpui）
├── assets/
└── packaging/                 # greetd 配置示例、desktop / service、打包脚本
```

规则：

- `main.rs` 保持薄；业务逻辑进 `lib.rs` 或模块，便于测试。
- `features/<name>/`（会话组件）与 `ui/` 的划分：一个功能自己的 view / state 放
  `features/<name>/`；被两个以上 feature 使用的元素才提升到 `ui/`；被两个以上组件
  使用的才提升到 `crates/`。
- `platform/` 不依赖 GPUI 的 `Window` / `Context`，通过 trait 暴露能力；GPUI 层
  通过 entity / channel 接收事件。
- 生成代码由 `build.rs` 输出到 `OUT_DIR`，不提交；schema 文件本身提交。
- 不在 `src/` 里堆 `mod.rs` 之外的杂物；`tests/` 放跨模块集成测试。

## 5. 共享 crate

- `crates/` 放与具体组件无关的 Rust 能力：
  - `denial-app-config`：schema 加载、校验、迁移、监听、原子写入。
  - `denial-app-config-gpui`：按 schema 渲染 GPUI 设置页（基于 `denial-look-gpui`）。
  - `denial-app-platform`：Denial 设置监听封装、控制协议 v1 客户端、单实例、
    通知 / portal / logind 辅助（按需拆分）。
  - `denial-greeter-greetd`：greetd IPC 客户端与消息类型。
  - `denial-greeter-platform`：用户 / 会话发现、logind 电源、系统配置（按需拆分）。
- 依赖方向严格单向：`apps/*`、`greeters/*` → `crates/*`；共享 crate 不得依赖任何
  具体组件，也不得反向依赖 `apps/` 或 `greeters/`。
- 共享 crate 不得包含组件专属逻辑、文案或硬编码路径；出现第二个使用方时再提升。
- 每个共享 crate 提供 README、公开 API 说明与最小测试；内部版本号用 `0.0.0`
  （`publish = false`）。
- 组件之间禁止互相依赖（`apps/a` 不得引用 `apps/b` 的代码或资源）。

## 6. 资源、图标与许可

- 每个组件自带图标：SVG 源文件 + 512px PNG；来源若不是原创，必须在
  `assets/ATTRIBUTION.md` 写明来源、commit 与许可（例如 Yaru 图标为
  CC BY-SA 4.0）。
- 第三方字体、图片、音频同样记录归属与许可全文位置（`LICENSES/`）。
- 复用 `denial-look-gpui` 的 `Assets` / `Icon` 时保留其归属（含改编自 Zed 的
  Apache-2.0 输入框代码）。
- 不在仓库中提交截图、录屏、构建产物、模型文件或大体积二进制；文档需要的图片放
  `docs/assets/`（可选）并说明来源。
- 新增依赖的许可必须与 GPL-3.0-or-later 兼容，并登记到 `docs/reuse.md`。

## 7. Desktop 文件、metainfo 与 greetd 配置

`packaging/org.denialwm.<Name>.desktop` 示例（会话组件）：

```ini
[Desktop Entry]
Type=Application
Name=Notes
Comment=Write and organize notes
Exec=denial-notes %U
Icon=org.denialwm.Notes
Terminal=false
Categories=Utility;
Keywords=notes;write;
StartupNotify=true
SingleMainWindow=true
```

- `Exec=` 只调用已安装的二进制，不经过 shell；需要打开文件 / URL 时用 `%U` / `%F`
  并在程序中校验参数。
- `Icon=` 与安装到 hicolor 的图标名一致。
- 支持 D-Bus 激活时再加 `DBusActivatable=true` 与对应的 service 文件。
- metainfo 使用 AppStream ID `<app-id>`，包含摘要、描述、启动器截图（由用户提供）、
  许可与发布信息；不要编造截图或链接。
- Greeter 的 `packaging/` 放 greetd 配置示例（`[default_session]` / `[terminal]`
  指向 `denial-login`，以 ADR-0001 的合成器宿主为准）、会话文件与打包脚本；不把
  系统配置直接写进仓库外的路径。

## 8. 测试与文档位置

| 类型 | 位置 |
| --- | --- |
| Rust 单元测试 | 就近 `#[cfg(test)]` 或 `src/.../tests.rs` |
| Rust 集成测试 | `apps/<name>/tests/`、`greeters/<name>/tests/`、`crates/<crate>/tests/` |
| 组件文档 | `apps/<name>/README.md`、`greeters/<name>/README.md`、可选 `docs/` |
| 仓库文档 | `docs/` |
| 架构决策 | `docs/decisions/NNNN-<topic>.md` |

组件 README 至少包含：用途、截图（由用户提供）、构建与运行、配置项（可链接生成
文档）、复用了哪些 Denial / GPUI / 共享库能力、已知限制、许可与第三方归属。

不做截图 / golden 测试作为视觉验收；测试关注逻辑、状态机、语义与交互行为。

## 9. 提交与检查

- 提交信息：`<type>(<scope>): <summary>`，例如 `feat(login): add greetd client`、
  `fix(config): keep unknown keys`、`docs: clarify greeter OSK rule`。
- 一个提交只做一件逻辑上的事；格式化与重构尽量独立提交。
- 提交前运行 `docs/development.md` 的检查清单；`git diff` 中不应出现无关改动、
  密钥或本机路径。
- `Cargo.lock` 提交；`config.schema.json` 与其绑定 / 设置页同一次提交更新。
