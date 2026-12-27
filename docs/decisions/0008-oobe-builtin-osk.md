# 0008. OOBE 内置 GPUI 软键盘（OSK）

- 状态：已接受
- 日期：2026-12-26
- 相关：[`greeters/oobe/README.md`](../../greeters/oobe/README.md)、
  [`docs/reuse.md`](../reuse.md) 第 3 节、ADR-0001（登录前合成器宿主与软键盘）

## 背景

OOBE 是 greetd greeter，运行在 Denial shell 之前：登录前没有 `deniald`、没有
Denial OSK、没有 fcitx5 或候选栏。OOBE 的文本输入（Wi-Fi 密码、用户名、显示名、
用户密码、root 密码）使用 `denial_look_gpui::input` 共享输入框，它只实现 Wayland
`text-input-v3` 协议，不绘制键盘。

`AGENTS.md` 与 `docs/reuse.md` 原本禁止应用实现 / 内嵌 / 打包屏幕键盘，并要求登录前
软键盘方案走 ADR-0001、优先复用 Denial 已有实现。但 ADR-0001 的上游宿主尚未落地，
纯触屏设备在 OOBE 中无法输入任何文本。

用户明确授权：为 OOBE 提供自带 GPUI 软键盘，照 Denial 的软键盘再实现一遍；仍保持
Rust + GPUI，不引入 Flutter / Dart，也不依赖外部宿主 OSK。这是对上述规则的**例外**，
仅适用于 `greeters/oobe/`；其他组件仍遵守原规则。

## 选项

1. **等待 ADR-0001 的上游宿主提供 text-input-v3 OSK**：不新增代码，但纯触屏设备在
   宿主落地前完全无法完成 OOBE；不符合当前需求。
2. **复用 Denial 的 Flutter OSK（内嵌 Flutter 引擎或调用外部 Flutter 进程）**：视觉
   最接近 Denial，但引入第二个运行时 / 跨语言 bridge，违反“单进程 Rust + GPUI”的
   架构约束，且登录前没有 shell 可调用。
3. **在 OOBE 内用 GPUI 实现内置 OSK**：纯 Rust + GPUI，复用 `denial-look` /
   `denial-look-gpui` 的 `modal_sheet`、`control_fill`、`Icon`、`say`、`Tween` 与
   reduced motion；照 Denial `ShellOskPanel` 的布局与外观实现 US QWERTY 字母、数字、
   符号层与编辑键。缺点是需要自己维护键盘布局，且没有中文输入法。

## 决定

采用方案 3：

- 位置：`greeters/oobe/src/app/osk.rs`（纯逻辑：`Field` / `Layer` / `Shift` /
  `Control` / `Key` / `Row` / `Osk` / `OskMetrics`，可单测）与
  `greeters/oobe/src/ui/view.rs` 的 `osk_panel` / `osk_key`（渲染）。
- 触发：7 个文本字段（`Username` / `RealName` / `Password` / `Again` /
  `RootPassword` / `RootAgain` / `WifiPassword`）的 `cx.on_focus` / `on_blur` 驱动
  `Osk::show` / `hide`；字段聚焦时调用 `window.dismiss_virtual_keyboard()` 压住宿主
  OSK 请求；切换字段时保持显示；Back / Next / 关闭 sheet 先聚焦根节点收起键盘。
  即使检测到物理键盘（`auto` 模式默认不自动弹出）也能手动唤起：输入框旁不再放
  键盘按钮，改为窗口底部一条类似 Android 桌面的手势条（悬浮在页面与弹窗之上
  始终显示），从手势条处上滑并在任意步骤打开内置 OSK；键盘拉起时同一条手势条随
  面板升到键盘顶部成为顶部手势栏，下拉即可收起，不另画第二个底部条；没有输入框的
  步骤打开为空键盘（不输入任何字段）；`never` 模式隐藏手势条与手势。
- 密码明文：5 个密码字段（`Password` / `Again` / `RootPassword` / `RootAgain` /
  `WifiPassword`）的输入框内有一个眼睛按钮，点一下把圆点换成明文、再点回圆点；
  它不抢焦点（输入框的 `press_anywhere` 只包住文本区），切换步骤、创建账号后或为
  另一个网络输入时自动恢复掩码。用户名与姓名不是密码，没有这个按钮。
- 输入：字符键通过 `EntityInputHandler::replace_text_in_range(None, text, window, cx)`
  插入当前字段；Backspace / Enter 通过 `window.dispatch_action` 派发
  `denial_look_gpui::input::Backspace` / `Enter` 给当前聚焦字段（Enter 触发
  `Submitted`）；键用 `on_mouse_down` + `prevent_default()` + `stop_propagation()`
  防止根 `.track_focus` 抢焦点，面板本身 `prevent_default()` 防止点空隙失焦。
  GPUI 把 Wayland 触摸 tap 合成为鼠标按下 / 抬起，因此触屏与鼠标走同一条路径。
- 布局与避让：OSK 作为 root 最后一个子元素渲染在 `modal_layer` 之上，绝对定位从
  窗口底部滑入（`modal_sheet` 自带 `.occlude()`）；高度由 `OskMetrics` 按窗口尺寸
  计算（横屏 / 竖屏不同占比、compact 与 touch 断点、行高上限），不写死像素高度或
  动画时长；`Osk::fit` 在 `render()` 按 `window.viewport_size()` 更新。有效键盘
  高度取宿主 `keyboard_inset` 与 `osk.visible_height` 的较大值，接入 `Layout`、
  底部命令区与 sheet 避让。账号步骤字段用 `ScrollHandle` / `ScrollAnchor` 在聚焦时
  滚到滚动区顶部。
- 手势与反馈：照 Denial 的边缘面板，从窗口底部的手势区上滑打开（触屏在
  `TouchPhase::Started` 时就从把手处 claim，鼠标则在底部边缘按下后、指针上移 6 lp
  才真正开始，所以原地点击不会误开；鼠标的 24 lp 边缘可能压住按钮的最下沿，但只有
  拖动才会触发，点击不受影响），`Osk` 记录拖拽状态，面板跟随手指；拖过
  `OPEN_DISTANCE = 86 lp` 或快速上滑 `FLICK_VELOCITY = 400 lp/s` 即打开，取消则回位），
  从键盘顶部 handle（`OskMetrics::handle` 高、handle 下方留白可抓）下拉关闭，拖拽时
  面板跟随手指、handle 加宽并取 accent；底部手势区只占命令区留空的 gutter，不会吞掉
  底部按钮的点击。按键记录按下 / 释放时刻：按下 60ms 内按下高亮，最短点亮 90ms，
  释放后 280ms 以 `ease_out_back` 回弹（带轻微过冲），表现为 accent 半透明叠层、
  accent 描边、accent 阴影与内容轻微位移；窗口级 `MouseUpEvent` 结束按压。下滑关闭
  后释放字段焦点，上滑打开后下一帧重新聚焦目标字段（`Context::defer_in`），避免
  关闭后立刻又被 `on_focus` 弹回；没有目标字段的步骤只显示面板。
- 外观：普通键 `control_fill(look)`，控制键更淡前景，空格更亮；Shift 选中用
  accent 背景，锁定用 `accent` 背景；图标用 `denial_look_gpui::Icon`
  （`ArrowUp` / `Backspace`）；文案 `Enter` 经 `say()` 本地化。
- 能力范围：ASCII 字母、数字、常用符号、Shift / 锁定 Shift / Backspace / Enter、
  `?123` 符号层与 `=<` / `ABC` 切回；**没有中文 / 日文等 IME 与候选栏**。登录前
  没有输入法框架，显示名目前只能用 ASCII 输入；这需要在 README 与上机验证清单里
  明示。

## 影响

- 文档：`AGENTS.md` 的“禁止内嵌 OSK”规则在 OOBE 有本 ADR 记录的例外；
  `greeters/oobe/README.md`、`greeters/README.md`、根 `README.md`、
  `docs/architecture.md`、`docs/reuse.md`、`docs/decisions/README.md`、
  `greeters/oobe/packaging/greetd.toml` 已同步说明内置 OSK、能力范围与不再依赖宿主
  OSK。
- 协议 / 配置：配置 `keyboard.show_osk` 取 `auto` / `always` / `never`（默认
  `auto`：检测到物理键盘时不自动弹出，可从底部手势条上滑唤起）；不新增第三方
  依赖；继续使用 `denial_look_gpui::input` 与 Wayland `text-input-v3`。
- 风险与后续：内置 OSK 只有单元测试与离线演示，尚未在真实触屏设备上验证；没有
  中文输入法；若未来 ADR-0001 的上游登录前宿主提供更好的 OSK / IME，可再评估是否
  改为复用（需要新的 ADR 标注取代本 ADR 的相关结论）。
