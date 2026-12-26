# 目录与命名约定

本仓库要求“文件结构必须统一”。新应用、共享库、脚本、文档一律按本页归位；不能
归位说明结构需要演进，先改文档并写 ADR。

## 1. 仓库布局

```text
.
├── AGENTS.md                  # agent 硬性规则
├── README.md
├── LICENSE.md
├── LICENSES/                  # 第三方 / 项目许可全文
├── .editorconfig
├── .gitignore
├── .cargo/config.toml         # jobs = -2，编译时给用户留出 CPU
├── rust-toolchain.toml        # Rust 1.98.0 + clippy + rustfmt
├── Cargo.toml                 # 根 Rust workspace（建立后）
├── apps/                      # 每个应用一个目录
├── crates/                    # 共享 Rust crate：denial-app-*
├── packages/                  # 共享 Dart/Flutter package：denial_app_*
├── docs/                      # 仓库级文档与 ADR
├── tools/                     # 仓库级脚本
└── assets/                    # 共享品牌与占位资源（可选）
```

- 根目录只允许放仓库级元文件（`AGENTS.md`、`README.md`、`LICENSE.md`、
  `.editorconfig`、`.gitignore`、`Cargo.toml`、`.cargo/`），其他文件一律归位。
- `apps/` 下不直接放源码文件；`crates/`、`packages/` 下每个目录是一个独立单元，
  必须有自己的 README 与许可声明。
- 不建立没有内容的“预留目录”；空目录用说明性 README 说明用途，而不是
  `.gitkeep` 堆叠。

## 2. 命名规则

| 对象 | 规则 | 示例 |
| --- | --- | --- |
| 应用目录 | 小写短名，`snake_case` | `apps/notes/` |
| 应用 ID | 反向域名 + PascalCase | `org.denialwm.Notes`（非官方应用使用自己的域名） |
| `.desktop` 文件 | `<app-id>.desktop` | `org.denialwm.Notes.desktop` |
| 图标 | `<app-id>.png`，512×512 | `org.denialwm.Notes.png` |
| metainfo | `<app-id>.metainfo.xml` | `org.denialwm.Notes.metainfo.xml` |
| Rust 宿主 crate | `denial-<app>-host`，二进制 `denial-<app>` | `denial-notes-host` / `denial-notes` |
| 共享 Rust crate | `denial-app-<topic>` | `denial-app-config`、`denial-app-host` |
| Flutter 应用 package | `denial_<app>` | `denial_notes` |
| 共享 Dart package | `denial_app_<topic>` | `denial_app_config_ui` |
| 配置 / 状态目录 | `denial-<app>` | `~/.config/denial-notes/config.toml` |
| Dart 文件 | `snake_case.dart` | `editor_page.dart` |
| Rust 文件 / 模块 | `snake_case.rs` | `keyboard_inset.rs` |
| 类型 / 类 | PascalCase | `EditorConfig` |
| 常量 / 枚举值 | Dart 小驼峰，Rust snake_case | `defaultInset` / `default_inset` |
| feature 目录 | 两侧同名，`snake_case` 单数或领域名词 | `features/editor/`、`features/library/` |

- 应用 ID 一旦发布不得更改（影响 desktop 文件、portal 权限记录、配置目录与
  通知归属）。
- 非官方应用不要冒用 `org.denialwm.*`；使用自己控制的反向域名。

## 3. 应用解剖

```text
apps/<app>/
├── README.md                  # 必需：用途、构建、配置、复用说明、已知限制、归属
├── config.schema.json         # 配置唯一事实来源
├── rust/
│   ├── Cargo.toml
│   ├── src/
│   │   ├── main.rs            # 仅做启动与参数解析
│   │   ├── lib.rs             # 可测试入口
│   │   ├── app/               # 窗口、生命周期、单实例、动作分发
│   │   ├── bridge/            # bridge 路由与生成代码
│   │   ├── config/            # 加载、校验、迁移、监听、写入
│   │   ├── platform/          # Wayland/insets、D-Bus/portal、denialctl、设置监听
│   │   └── features/<name>/   # 与 Flutter features/<name>/ 对应
│   └── tests/                 # 集成测试（纯 Rust）
├── flutter/
│   ├── pubspec.yaml
│   ├── analysis_options.yaml
│   ├── lib/
│   │   ├── main.dart
│   │   ├── app/               # 根 Widget、路由、生命周期
│   │   ├── bridge/            # 生成的 bridge 客户端
│   │   ├── config/            # 生成的配置绑定 + 设置页
│   │   ├── features/<name>/   # 页面、状态、控制器
│   │   ├── widgets/           # 应用内共享 Widget
│   │   └── theme/             # 仅做 Denial 主题接入，不定义颜色常量
│   ├── test/                  # 单元 / Widget 测试，目录镜像 lib/
│   └── linux/                 # Flutter Linux 嵌入配置（无客户端装饰）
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

规则：

- `main.rs` / `main.dart` 保持薄；业务逻辑进 `lib.rs` 或 feature 模块，便于测试。
- `features/<name>/` 在 Rust 与 Dart 两侧同名，便于对照；一个 feature 的 UI、状态、
  宿主实现放在各自侧的同名目录中。
- 应用内共享 Widget 放 `widgets/`，只有被两个以上 feature 使用时才提升；提升到
  `packages/` 前必须被两个以上应用使用。
- 生成代码放 `bridge/generated/`、`config/generated*`，文件头标注
  `GENERATED — do not edit`，提交进仓库并由 `tools/check` 校验未漂移。
- `linux/` 中只保留嵌入配置与必要 runner 改动；不要在里面堆业务代码。

## 4. 共享 crate 与 package

- `crates/` 放与具体应用无关的 Rust 能力：bridge 运行时、配置引擎、Denial 平台
  封装（settings 监听、control 协议客户端、Wayland/insets 辅助）、通用 Widget
  宿主集成。
- `packages/` 放与具体应用无关的 Dart / Flutter 能力：Denial 主题接入、材料封装、
  schema 驱动设置页、通用控件。
- 依赖方向严格单向：`apps/*` → `crates/*` / `packages/*`；共享库之间不得依赖任何
  应用，也不得反向依赖 `apps/`。
- 共享库不得包含应用专属逻辑、文案或硬编码路径；出现第二个使用方时再提升。
- 每个共享单元提供 README、公开 API 说明与最小测试；内部版本号用 `0.0.0`
  （path 依赖），不伪装成已发布包。
- 应用之间禁止互相依赖（`apps/a` 不得引用 `apps/b` 的代码或资源）。

## 5. 资源、图标与许可

- 每个应用自带图标：SVG 源文件 + 512px PNG；来源若不是原创，必须在
  `apps/<app>/assets/ATTRIBUTION.md` 写明来源、commit 与许可（例如 Yaru 图标为
  CC BY-SA 4.0）。
- 第三方字体、图片、音频同样记录归属与许可全文位置（`LICENSES/`）。
- 不在仓库中提交截图、录屏、构建产物、模型文件或大体积二进制；文档需要的图片
  放 `docs/assets/`（可选）并说明来源。
- 新增依赖的许可必须与 GPL-3.0-or-later 兼容，并登记到 `docs/reuse.md`。

## 6. Desktop 文件与 metainfo

`packaging/org.denialwm.<Name>.desktop` 示例：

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

- `Exec=` 只调用已安装的二进制，不经过 shell；需要打开文件 / URL 时用 `%U` 或
  `%F` 并在宿主中校验参数。
- `Icon=` 与安装到 hicolor 的图标名一致。
- 支持 D-Bus 激活时再加 `DBusActivatable=true` 与对应的 service 文件。
- metainfo 使用 AppStream ID `<app-id>`，包含摘要、描述、启动器截图（由用户提供）、
  许可与发布信息；不要编造截图或链接。
- 桌面文件与 metainfo 属于 `packaging/`，不要散落在应用根目录。

## 7. 测试与文档位置

| 类型 | 位置 |
| --- | --- |
| Rust 单元测试 | 就近 `#[cfg(test)]` 或 `rust/tests/` |
| Dart 单元 / Widget 测试 | `flutter/test/`，目录镜像 `lib/` |
| 跨层集成测试（如有） | `apps/<app>/tests/` |
| 应用文档 | `apps/<app>/README.md` 与可选的 `apps/<app>/docs/` |
| 仓库文档 | `docs/` |
| 架构决策 | `docs/decisions/NNNN-<topic>.md` |

`apps/<app>/README.md` 至少包含：用途、截图（由用户提供）、构建与运行、配置项
（可链接生成文档）、复用了哪些 Denial 能力、已知限制、许可与第三方归属。

不做 golden / 截图测试作为视觉验收；测试关注逻辑、语义、无障碍标签与交互行为。

## 8. 提交与检查

- 提交信息：`<type>(<scope>): <summary>`，例如 `feat(notes): add editor`、
  `fix(config): keep unknown keys`、`docs: clarify keyboard inset rule`。
- 一个提交只做一件逻辑上的事；格式化与重构尽量独立提交。
- 提交前运行 `docs/development.md` 的检查清单；`git diff` 中不应出现无关改动、
  密钥或本机路径。
- 生成文件与 schema / 生成器同一次提交更新，保证任一提交都可构建。
