# 架构决策记录（ADR）

重要且不容易回退的技术选择写成短 ADR，放在本目录：
`NNNN-<kebab-topic>.md`，编号从 `0001` 递增，不复用。已接受的 ADR 不修改结论；
结论变化时新建一份并标注取代关系。

## 模板

```markdown
# NNNN. <标题>

- 状态：提议 / 已接受 / 已被 NNNN 取代
- 日期：YYYY-MM-DD
- 相关：[链接到文档 / issue]

## 背景

要解决什么问题，有哪些约束（Denial 能力、GPUI / 共享库、性能、安全、许可）。

## 选项

1. 方案 A：做法、优点、缺点
2. 方案 B：做法、优点、缺点
3. 方案 C：……

## 决定

选择哪个方案，为什么。

## 影响

- 对目录 / 依赖 / 配置 / 协议的影响
- 需要同步更新的文档与检查
- 已知风险与后续工作
```

## 已登记的待定决策

以下决策在对应组件落地前必须完成：

- `0001-greeter-compositor-and-osk.md`：greeter 的合成器宿主（cage / sway / 专用
  最小合成器 / 复用 Denial 登录形态）与登录前软键盘方案（如何复用已有 OSK 而不是
  新写键盘）；OOBE 的内置 OSK 例外见 0008。
- `0002-greeter-auth-session-security.md`：greeter 的认证与会话模型（greetd IPC
  边界、PAM 由 greetd 处理、会话白名单、用户发现、logind 电源、凭据生命周期与
  清零、崩溃转储 / 日志安全、最低 greetd 版本）。
- `0003-oobe-vs-welcome.md`：已决定，见 [0003-oobe-vs-welcome.md](0003-oobe-vs-welcome.md)
  ——OOBE 是 greetd greeter，与 Welcome 并存不重叠；特权操作走 `org.denialwm.Oobe1`
  系统服务；包更新后端已由 0009 取代。
- `0004-control-panels-scope.md`：控制面板的范围及与 Denial Settings 的边界（哪些
  面板做在本仓库、哪些应提交到 `denial-apps/apps/settings` 上游）。
- `0005-config-schema-toolchain.md`：配置 schema 格式、`build.rs` 生成 Rust 类型
  与 GPUI 设置页的方案。
- `0006-gpui-and-shared-libs-pinning.md`：`denialwm/gpui` 与 `denial-apps` 共享库的
  固定方式、本地覆盖方式与升级节奏。
- `0007-shared-crate-boundaries.md`：第一批共享 crate（config / config-gpui /
  platform / greetd 等）的拆分与命名边界。
- `0008-oobe-builtin-osk.md`：已决定，见 [0008-oobe-builtin-osk.md](0008-oobe-builtin-osk.md)
  ——OOBE 内置 GPUI 软键盘（照 Denial 软键盘实现，仅 ASCII / 数字 / 符号，无中文
  IME），作为“禁止内嵌 OSK”规则的例外；不再依赖宿主提供 text-input-v3 OSK。
- `0009-oobe-distro-package-managers.md`：已决定，见
  [0009-oobe-distro-package-managers.md](0009-oobe-distro-package-managers.md)
  ——OOBE 更新由系统服务直接调用各发行版的包管理器（pacman / apt-get / dnf /
  zypper / apk / xbps-install），彻底移除对 `org.denialwm.Packages1` 与
  `denial-packages` 的依赖。
