# 兼容性基线

Denial 处于公开测试阶段，配置与开发接口在 1.0 前可能变化；GPUI fork 与
`denial-apps` 共享库也没有稳定的发布接口。本仓库用固定 commit 基线 + 显式升级流程
来避免“今天能编、明天全红”。

## 1. 当前基线（2026-12-26 记录）

| 组件 | 基线 | 来源 |
| --- | --- | --- |
| Denial | commit `3ad35d8718a6000a3343ff802e4b6fbf1976f07c`（main，2026-12-25） | <https://github.com/denialwm/denial> |
| Denial 文档 | 同上 commit 的 `docs/` 与 <https://manual.denialwm.org/> | |
| GPUI fork | commit `559328586ce062d375fa6e79be13d8a8468b5ac4`（main，2026-12-24） | <https://github.com/denialwm/gpui> |
| `denial-apps` 共享库 | commit `1a91d9e3749c487d2a04b1e8fa43e889bb9f244f`（main，2026-12-25） | <https://github.com/denialwm/denial-apps>（`libraries/denial-look`、`denial-look-gpui` 等） |
| Rust | `1.98.0`（components: clippy, rustfmt；profile: minimal） | Denial `rust-toolchain.toml` |
| Rust edition | 2024 | `denial-apps` / `gpui` 各 crate |
| 控制协议 | v1 | Denial `docs/protocol/control-v1.md` |
| 设置文档 | `version` 字段见 `$XDG_RUNTIME_DIR/denial/settings.json` | Denial `docs/architecture.md` |
| insets 协议 | `denial-insets-v1`（v2 键盘 inset） | Denial `compositor/protocol/denial-insets-v1.xml` |
| 文本输入 | Wayland `text-input-v3`；可选 `denial-text-input-panel-v1` | Denial `docs/TEXT_INPUT_POLICY.md` |
| 登录管理器 IPC | greetd（`greetd(5)` / `greetd-ipc(7)`，版本以目标发行版为准） | 上游 greetd；在 ADR-0002 记录最低版本 |
| Flutter | 不使用（仅 Denial shell / 插件使用） | Denial `packages/denial_flutter_sdk/pubspec.yaml` 为 `3.50.3` |

记录 / 升级基线时同时核对：

- Denial：`docs/MOBILE_APP_MATERIALS.md`、`docs/GLASS_UI_DESIGN_SKILL.md`、
  `docs/MOBILE_APP_INSETS.md`、`docs/TEXT_INPUT_POLICY.md`、
  `docs/WELCOME_APP.md`、`docs/SESSION_STARTUP.md`、`docs/architecture.md`、
  `docs/protocol/control-v1.md`、`compositor/protocol/`、`protocol/generated/`；
  设置文档的 `version` 与字段变化。
- `denial-apps`：`AGENTS.md`、`README.md`、`libraries/denial-look`、
  `libraries/denial-look-gpui` 的公开 API；`apps/settings`（含 Welcome）、
  `apps/polkit` 的窗口 / 主题 / 输入 / 材料用法；`Cargo.toml` 的 profile 与
  edition。
- `denialwm/gpui`：`apps/phone/Cargo.toml` 注释列出的 Denial 专属能力是否变化；
  `gpui` / `gpui_platform` 的 feature 与 API（`handle_keyboard_inset`、
  `handle_system_insets`、`Styled::backdrop_blur`、`activate_window_with_token`、
  `open_with_system` 等）。

## 2. 升级流程

1. 更新 `~/src/denial`、`~/src/denial-apps`、`~/src/gpui` 到候选 commit，阅读
   上述文档与 API 的 diff。
2. 确认 Rust 工具链版本是否变化；如变化，先更新 `rust-toolchain.toml` 与本地工具链。
3. 更新本页基线表与根 `Cargo.toml` 的固定 `rev`，运行 `cargo update` 更新
   `Cargo.lock`。
4. 全量检查（`docs/development.md` 第 3 节）；修复 API / 材料 / 输入 / 设置变化。
5. 在 Denial 会话中由用户完成视觉与交互验收（尤其是软键盘、insets、透明与玻璃、
   材料）；greeter 在测试机 / VM 验收。
6. 提交：`chore(compat): bump Denial baseline to <short-sha>`，body 写明上游变更
   要点与验证结果。

不要在业务提交里顺手升级基线；升级单独提交，便于回滚。

## 3. 兼容性承诺

- 本仓库只保证与当前记录的 Denial / `denial-apps` / GPUI fork 基线及同版本已安装
  Denial 的兼容。
- 上游处于公开测试阶段，不承诺跨多个版本兼容；升级时允许跟随上游调整，但必须在
  同一个提交里更新文档与锁文件。
- Rust 工具链不与 Denial 基线分叉升级；确需提前使用时，先写 ADR 并等基线跟进后
  再合并。

## 4. 依赖固定与本地覆盖

- 根 `Cargo.toml` 的 `[workspace.dependencies]` 用
  `git = "https://github.com/denialwm/gpui.git", rev = "<commit>"` 固定 `gpui` 与
  `gpui_platform`（feature `wayland`）；用
  `git = "https://github.com/denialwm/denial-apps.git", rev = "<commit>"` 固定
  `denial-look`、`denial-look-gpui` 等共享库。
- `denial-look-gpui` 内部对 `gpui` 使用仓库外的相对路径；根 `Cargo.toml` 必须加
  `[patch."https://github.com/denialwm/denial-apps.git"]` 把 `gpui` 指向同一个
  `denialwm/gpui` commit，否则解析失败。详见 [`reuse.md`](reuse.md) 1.4。
- 本地开发用 `.cargo/config.toml` 的 `[patch]`（或 `--config`）临时指向
  `~/src/gpui`、`~/src/denial-apps`；不提交绝对路径。`denial-apps` 的 path checkout
  需要同级 `~/src/phonewave`（见 [`development.md`](development.md) 第 2 节）。

## 5. 与 Denial 自身的开发约定

- Denial 仓库 `AGENTS.md` 里的会话、设备、视觉验证规则同样适用于联调：不干扰
  用户会话、不截屏做视觉检查、不在未授权时重启合成器 / greetd。
- 不 fork Denial；如上游缺能力，先在 Denial 或 `denial-apps` 按上游流程解决，再
  回到本仓库升级基线。
