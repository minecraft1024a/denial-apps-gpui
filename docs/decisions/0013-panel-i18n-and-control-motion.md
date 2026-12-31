# 0013. 面板扩展本地化与控件动效对齐

- 状态：已接受（部分取代 [ADR-0012](0012-panel-package-manager-only.md) 中“扩展 manifest
  自身文字不做自动翻译”的说明）
- 日期：2026-12-31
- 相关：[ADR-0010](0010-extensible-panel.md)、[ADR-0011](0011-panel-quickjs-helper.md)、
  [ADR-0012](0012-panel-package-manager-only.md)、
  [`apps/panel/README.md`](../../apps/panel/README.md)、
  [`apps/panel/extension.schema.json`](../../apps/panel/extension.schema.json)

## 背景

面板界面文字接入 `denial_look::words` 后，扩展 manifest 与脚本动态页面仍只有英文，
无法跟随 Denial 的语言。同时实际试用发现：

- 滑块拖拽时手柄按 manifest 的 `step` 跳变（示例 `step: 5`），手感不顺滑；而
  Denial Settings 的滑块按 1% 连续更新。
- 面板的开关与分段选择虽然是按 Settings 的视觉复制的，但遗漏了 Settings 使用的
  `eased` / `sprung` 弹簧动效，开关与选中标记会瞬变，看起来不像同一套控件。
- 扩展作者需要一个不引入运行时翻译库、不改变“声明式 + 外部脚本”安全模型的方式
  来提供多语言文字。

## 选项

1. **只改示例的 `step`，不做扩展本地化**：改动最小，但扩展无法多语言，其它扩展
   的 `step` 仍会跳变；不选。
2. **顶层 `i18n` 目录 + 脚本完全自行翻译**：集中管理译文，但 manifest 字段引用
   需要额外键名与校验，脚本 describe 的页面仍要另写一套；不选。
3. **每个文本字段可直接写字符串或语言映射对象；脚本请求带 `language`；滑块拖拽
   连续、松手按 `step` 吸附；开关 / 分段选择使用共享 spring 动效**：字段内联译文
   对作者最直接，脚本可以返回同样的语言映射对象，也可以用 `language` 自行拼动态
   文本；不选之外的方案。

## 决定

- **扩展文本本地化**：`extension.json` 与脚本 `describe` 返回的页面中，所有用户可见
  文本字段（`name`、`description`、页面 / 分组 / 条目的 `title` / `description`、
  选项 `label`、`info.value`、滑块 `unit`）接受两种形式：
  - 普通字符串（对所有语言使用同一文字）；
  - 语言标签到字符串的对象，例如 `{"en": "Volume", "zh-Hans": "音量"}`，最多 16 种
    语言，标签形如 `^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$`（大小写不敏感，按小写
    归一化，拒绝重复）。
  解析顺序为当前语言（英文 `en`、简体中文 `zh-Hans`）→ 基础语言（如 `zh`）→
  同基础语言的第一项 → 英文 → 同英文基础语言的第一项 → 第一项。所有译文同样经过
  长度、空串、控制字符与 UTF-8 校验，限制与原字段一致。
- **语言来源**：面板仍只从 Denial 设置 / 系统 locale 得到一个语言
  （`denial_look::words::language()`），不新增面板配置项。`Look::load()` /
  `SettingsWatch` 更新时若语言变化，重建搜索索引并对所有动态脚本重新 `describe`；
  静态页面在下次渲染时直接使用新语言。
- **脚本语言**：脚本请求 JSON 增加 `language` 字段（`en` 或 `zh-Hans`），QuickJS
  helper 暴露只读 `panel.language`。`describe` 返回的页面可以使用上述语言映射对象；
  动态 `info.value`、动作 `message` 等由脚本根据 `language` 自行生成本地化字符串。
  面板不提供翻译目录、插值或复数 API。
- **控件对齐 Settings**：
  - 滑块拖拽期间由面板保存全分辨率 `sliding_level`，手柄连续跟随指针；显示值按
    `step` 取整，松手时提交取整后的值并持久化 / 刷新动态脚本。因此拖拽顺滑，同时
    `step` 仍决定保存值与脚本看到的值。
  - 开关使用 `denial_look_gpui::motion::eased`，分段选择的强调标记使用
    `denial_look_gpui::motion::sprung`，弹簧与 reduced motion 语义与 Settings 一致；
    滑块视觉常量（`BAR` / `HANDLE` / `HANDLE_PAD` / `HANDLE_GAP`）继续与 Settings
    的 `page.rs` 保持一致。
  - 底部状态提示改用 `denial_look_gpui::motion::Notice`（淡入上浮、`motion::NOTICE`
    后淡出下沉，reduced motion 下直接显示），不再静态出现 / 突然消失；chip 采用
    Denial Files 等应用 toast 的 `px(14)` / `py(7)` / `13px` 文字与 15px 图标，
    补足上下内边距，并复用 `motion::drive` 仅在动画运行时请求帧。
- **文档同步**：更新 `extension.schema.json`（新增 `$defs/localized*`）、
  `apps/panel/README.md`、`examples/README.md`、`docs/reuse.md` 与 ADR 索引；
  示例扩展改为提供英文 / 简体中文，并演示脚本读取 `language` / `panel.language`。

## 影响

- 协议：脚本请求从 v1 起增加 `language` 字段；旧脚本忽略未知字段即可继续工作，
  不提升 `protocol` 版本。
- 代码：`manifest.rs` 新增 `Localized` 与解析 / 回退逻辑；渲染层在读取文本时按当前
  语言解析；`values.json` 格式不变。
- 测试：新增本地化解析、回退、非法语言映射拒绝、脚本接收语言与本地化页面、
  QuickJS `panel.language` 只读及中文动态页面测试。
- 已知限制：不提供翻译目录 / 插值 / 复数规则；动态值与动作消息需要脚本自行按
  `language` 本地化；未做视觉验证，控件手感与语言切换仍需在真实 Denial 会话中确认。
