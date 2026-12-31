# 0015. 面板新增曲线、滑条列表与文本控件

- 状态：已接受
- 日期：2026-12-31
- 相关：[ADR-0010](0010-extensible-panel.md)、
  [ADR-0013](0013-panel-i18n-and-control-motion.md)、
  [ADR-0014](0014-panel-quickjs-only-scripts.md)、
  [`apps/panel/README.md`](../../apps/panel/README.md)、
  [`apps/panel/docs/plugins.md`](../../apps/panel/docs/plugins.md)、
  [`apps/panel/extension.schema.json`](../../apps/panel/extension.schema.json)

## 背景

均衡器、音效预设一类扩展需要一次调整多个频段、在曲线上查看整体形状，并给预设
命名。原有 `toggle` / `choice` / `slider` 只能表达单个数值，无法在 manifest 中
声明多频点曲线、同一卡片内的多行滑条或单行文本；扩展作者也不应为了这些常见控件
自行拼装脚本 UI 或绕过面板的校验与持久化。

约束：

- 保持 `schema_version = 1`，旧扩展与旧 `values.json` 不受影响。
- 所有值仍由面板校验、按 item id 持久化，并继续出现在脚本 `describe` / `action`
  的 `values` 中；动作返回的 `values` 仍要经过同一套校验。
- 文本输入必须复用 `denial_look_gpui::input`（走 GPUI fork 的 text-input-v3 / IME），
  由 Denial shell 的 OSK 弹出；面板不自造输入框、键盘或候选栏。
- 渲染继续使用 `denial-look-gpui` 的卡片、控件填充、圆角与 `Look` 调色板，不写死
  颜色或动画时长。
- 动作成功后动态页面要刷新；`describe` 看到的 `values` 要补齐新控件的默认值。

## 选项

1. **只加脚本能力，让扩展用现有控件拼装**：改动小，但无法画曲线，10 行滑条会变成
   10 个独立 item，文本也无法输入；不选。
2. **增加通用自定义控件（HTML / 任意 JSON 布局）**：灵活但把布局、输入法、键盘
   避让与校验都推给扩展，破坏面板统一视觉与安全边界；不选。
3. **在 manifest 中增加三个声明式控件 `curve`、`slider-list`、`text`，保持
   schema_version 1，值进入现有 `values` 存储与脚本协议**：每个控件有明确的字段、
   上限与值类型，面板负责渲染、校验、持久化与动态刷新；选此方案。

## 决定

- **`curve`**：字段 `min` / `max` / `step` / `unit` / `points`（1–32 个
  `{ id, label?, x }`，`x` 为正数频率 Hz，按 x 排序）/ 可选 `showRows` /
  `default`（数字数组，长度与点数一致）。值为数字数组；横轴在对数刻度上绘制，
  纵轴按 `min..=max` 画网格，拖动时按 `step` 吸附并显示选中点标签与数值。
  `showRows: true` 时在曲线下方为每个点显示滑条，与曲线共享同一个数组值。
  越界、长度不符、非数字或非数组的写入会被拒绝，合法数字按 `step` 吸附。
- **`slider-list`**：字段 `rows`（1–32 行，行 `id` 在列表内唯一；每行有 `title`、
  `min` / `max` / `step` / `default`、可选 `description` 与 `unit`）。所有行渲染在
  同一张列表卡片内，每行是标签 + 水平滑条 + 当前数值；鼠标与触摸拖动实时更新，
  松手按 `step` 吸附并保存。值为 `{ <row-id>: number }` 对象；缺失行用该行默认值，
  多余键、越界或非数字拒绝。
- **`text`**：字段 `default`（字符串，默认空串）、可选 `placeholder`（本地化文本，
  最多 200 字节）与 `maxLength`（1–256，默认 256）。值为字符串，允许清空；manifest
  的 `default` 与输入都拒绝 / 过滤控制字符，写入按字符数截断。输入框使用
  `denial_look_gpui::input::TextInput` 与 `press_anywhere`；输入过程只更新内存值，
  回车（`Submitted`）或失焦时提交、持久化并刷新动态 `describe`。共享输入实体按
  `(extension id, item id)` 缓存，并在动作写回或 `describe` 刷新时同步外部值。
- **值、校验与脚本协议**：三个控件沿用 `values.json` 的 `schema_version = 1` 与
  现有 `Values::get` / `set` / `snapshot` 规则，默认值由 `default_value` 生成，
  动作写回由 `coerce_value` 校验。`{value:<item-id>}` 占位符中 curve / slider-list
  展开为 JSON 文本，text 展开为字符串。动态扩展动作成功后的 `describe` 刷新沿用
  现有流程；动态无静态 `pages` 时首次 `describe` 仍只收到已保存值，成功
  `describe` 后的请求会由 `snapshot` 补齐所有控件默认值。
- **不新增 `number` 控件**：精确数值输入本轮不做；需要时可在共享 `TextInput` 上
  增加数字模式，不另造输入框。
- **示例与文档**：新增 `examples/eq-presets/`（10 点曲线 + 10 行滑条列表 + 文本
  预设名 + 动态预设 choice，含 `PKGBUILD` 与 `debian/`），同步
  `extension.schema.json`、`docs/plugins.md`、`apps/panel/README.md`、
  `examples/README.md` 与 `docs/reuse.md`。

## 影响

- 代码：`platform/manifest.rs` 新增控件解析、默认值、校验与格式化；
  `features/panel/{mod,parts}.rs` 新增渲染、拖动、文本输入实体与 setter；
  `platform/command.rs` 纳入占位符展开；`platform/values.rs` 测试覆盖新控件默认值
  与持久化。
- 兼容性：`schema_version` 保持 `1`；不识别新类型的旧版本面板会拒绝该 manifest，
  但不影响其它扩展；旧扩展与旧值文件继续有效。
- 测试：manifest 解析 / 拒绝边界、值校验与快照、QuickJS 集成测试（10 点曲线、
  10 行 slider-list、文本写回、动作保存后动态 choice 出现新预设、重启持久化、
  非法曲线值拒绝不崩溃）。
- 已知限制：未做视觉验证（曲线绘制、拖动命中、文本输入与软键盘弹出需在真实
  Denial 会话中由用户确认）；`number` 控件未实现。
