# 兼容性基线

Denial 处于公开测试阶段，配置与开发接口在 1.0 前可能变化。本仓库用固定基线 +
显式升级流程来避免“今天能编、明天全红”。

## 1. 当前基线（2026-12-26 记录）

| 组件 | 基线 | 来源 |
| --- | --- | --- |
| Denial | commit `3ad35d8718a6000a3343ff802e4b6fbf1976f07c`（main，2026-12-25） | <https://github.com/denialwm/denial> |
| Denial 文档 | 同上 commit 的 `docs/` 与 <https://manual.denialwm.org/> | |
| Flutter | `3.50.3` | `packages/denial_flutter_sdk/pubspec.yaml` 的 `environment.flutter` |
| Dart SDK | `^3.13.0` | 同上 `environment.sdk` |
| Rust | `1.98.0`（components: clippy, rustfmt；profile: minimal） | `rust-toolchain.toml` |
| Rust edition | 2024 | `compositor/Cargo.toml` 等 |
| `denial_sdk` / `denial_flutter_sdk` | 源码版本 `0.0.0`（仓库内 API，不是 semver 承诺） | 按 Denial commit 锁定 |
| `denial_wire_protocol` | 由 Denial `protocol/` 生成 | 按 Denial commit 锁定 |
| `denial-apps`（仅 Rust 参考库） | commit `1a91d9e3749c487d2a04b1e8fa43e889bb9f244f`（2026-12-25） | `libraries/denial-look` 等 |
| 控制协议 | v1 | `docs/protocol/control-v1.md` |
| 设置文档 | `version` 字段见 `$XDG_RUNTIME_DIR/denial/settings.json` | `docs/architecture.md` |
| insets 协议 | `denial-insets-v1`（v2 键盘 inset） | `compositor/protocol/denial-insets-v1.xml` |

记录基线时同时核对：

- Denial 的 `rust-toolchain.toml`、SDK `pubspec.yaml` 的 `environment`；
- `docs/TEXT_INPUT_POLICY.md`、`docs/APPLICATION_MATERIALS.md`、
  `docs/MOBILE_APP_INSETS.md`、`docs/MOBILE_APP_MATERIALS.md`、
  `docs/PLUGIN_DEVELOPMENT.md`、`docs/architecture.md` 是否有影响应用的变更；
- `compositor/protocol/` 与 `protocol/generated/` 的变化；
- Denial 设置文档的 `version` 与字段变化。

## 2. 升级流程

1. 更新 Denial 参考 checkout 到候选 commit，阅读上述文档与协议的 diff。
2. 检查 Flutter / Dart / Rust 工具链版本是否变化；如变化，先升级本地工具链。
3. 更新本页基线表与所有依赖锁定：
   - Dart：`pubspec.yaml` 的 git `ref` / 版本；运行 `flutter pub get` 更新 lockfile。
   - Rust：`Cargo.toml` 的 `rev`；`cargo update` 更新 `Cargo.lock`。
4. 全量检查（`docs/development.md` 第 3 节）；修复 API / 协议 / 主题变化。
5. 在 Denial 会话中由用户完成视觉与交互验收（尤其是软键盘、insets、透明与玻璃）。
6. 提交：`chore(compat): bump Denial baseline to <short-sha>`，body 写明上游变更
   要点与验证结果。

不要在业务提交里顺手升级基线；升级单独提交，便于回滚。

## 3. 兼容性承诺

- 本仓库只保证与当前记录的 Denial 基线及同版本已安装 Denial 的兼容。
- Denial 处于公开测试阶段，不承诺跨多个 Denial 版本兼容；升级时允许跟随上游
  调整，但必须在同一个提交里更新文档与锁文件。
- Flutter / Dart / Rust 不与 Denial 基线分叉升级；确需提前使用时，先写 ADR 并
  等 Denial 基线跟进后再合并。

## 4. 依赖 Denial 的方式

- **Flutter 应用**：`denial_flutter_sdk`、`denial_sdk` 通过固定 commit 的 git
  依赖（或与已安装 Denial 匹配的本地路径）引入；本地开发用
  `pubspec_overrides.yaml` 指向 `~/src/denial`，该文件不提交。
- **Rust 宿主**：需要 `denial-look` 等纯 Rust 库时在 workspace 中用
  `git = ..., rev = <commit>` 固定；本地调试用 `[patch]`，不提交绝对路径。
- **协议**：控制协议与 insets 协议按文档实现，不复制合成器内部代码；需要生成的
  线协议时复用 `denial_wire_protocol` 而不是重写。

## 5. 与 Denial 自身的开发约定

- Denial 仓库的 `AGENTS.md` 里的会话、设备、视觉验证规则同样适用于联调：不干扰
  用户会话、不截屏做视觉检查、不在未授权时重启合成器。
- 不 fork Denial；如上游缺能力，先在 Denial 仓库按上游流程解决，再回到本仓库
  升级基线。
