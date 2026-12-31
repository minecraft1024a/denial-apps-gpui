# denial-panel

一个类似 Denial Settings 的会话内面板，但**默认不提供任何页面**：所有内容来自
第三方软件包（Arch 的 pacman `.pkg.tar.zst`、Debian / Ubuntu 的 apt `.deb`）安装的
扩展。扩展用 `extension.json` 声明页面 → 分组 → 控件；需要动态页面或自定义逻辑时，
可以声明一个**脚本提供者**：外部解释器（Python、shell、外部 Node 等）或独立的
**QuickJS helper 进程**（`denial-panel-js`，用于 JavaScript），通过 JSON 协议与面板
通信。面板进程不内嵌 JS / Python 运行时，也不会把原生代码加载进面板进程；QuickJS
只在单独的 helper 子进程中运行。

- 二进制：`denial-panel`（`/usr/bin/denial-panel`）与独立的
  `denial-panel-js` QuickJS helper（发行版包通常安装到
  `/usr/libexec/denial-panel/denial-panel-js`，或与 `denial-panel` 放在同一目录）
- 应用 ID：`org.denialwm.Panel`
- 配置目录：`denial-panel`（`$XDG_CONFIG_HOME/denial-panel/`）
- 扩展目录：`$XDG_DATA_HOME/denial-panel/extensions/`（用户）与
  `$XDG_DATA_DIRS/denial-panel/extensions/`（系统）
- 扩展（插件）作者指南见 [`docs/plugins.md`](docs/plugins.md)（manifest、本地化、
  命令动作、脚本协议、QuickJS 宿主 API、打包与调试）。
- 与 Denial Settings 的边界及扩展安全模型见
  [`docs/decisions/0010-extensible-panel.md`](../../docs/decisions/0010-extensible-panel.md)、
  [`docs/decisions/0011-panel-quickjs-helper.md`](../../docs/decisions/0011-panel-quickjs-helper.md)
  与 [`docs/decisions/0012-panel-package-manager-only.md`](../../docs/decisions/0012-panel-package-manager-only.md)、
  [`docs/decisions/0013-panel-i18n-and-control-motion.md`](../../docs/decisions/0013-panel-i18n-and-control-motion.md)

## 构建与运行

```sh
cargo build --release -p denial-panel --bins
./target/release/denial-panel
```

发行版打包时同时安装两个二进制，例如：

```sh
install -Dm755 target/release/denial-panel /usr/bin/denial-panel
install -Dm755 target/release/denial-panel-js \
  /usr/libexec/denial-panel/denial-panel-js
```

面板按以下顺序查找 helper：环境变量 `DENIAL_PANEL_JS_HELPER`（必须是绝对路径，
用于测试与打包覆盖）、`denial-panel` 可执行文件同目录、其上级目录（用于
`target/debug/deps` 下的测试二进制）、`/usr/libexec/denial-panel/denial-panel-js`、
`/usr/lib/denial-panel/denial-panel-js`、`/usr/bin/denial-panel-js`。只使用
Python / 外部解释器的扩展不需要 helper；QuickJS 扩展缺少 helper 时会显示脚本
警告，不会影响其他扩展。

首次启动没有安装任何扩展时，面板会在内容区居中显示空状态，提示用包管理器安装
扩展包。面板**只支持通过发行版包管理器（pacman / apt）安装扩展**，不提供内置
安装器或 `--install` / `--remove` 命令；`--page <extension-id>/<page-id>` 可直接
打开某一页。

开发 / 测试时也可以把扩展目录放到
`$XDG_DATA_HOME/denial-panel/extensions/<任意目录>/extension.json`（目录名不必等于
id，同 id 的用户副本会遮蔽系统扩展）；正式安装仍走包管理器。示例见
[`examples/hello/extension.json`](examples/hello/extension.json) 与
[`examples/README.md`](examples/README.md)。

## 扩展格式（`extension.json`）

面向扩展作者的完整指南（含可复制示例、脚本协议与 QuickJS API）见
[`docs/plugins.md`](docs/plugins.md)。Schema：
[`extension.schema.json`](extension.schema.json)。要点：

- `schema_version = 1`、`id`（反向域名、字母数字与 `._-`、不能含 `..`）、
  `name`，可选 `description`、`version`、`icon`（Denial 内置图标名）。
- **本地化文本**：所有用户可见文本字段（扩展 `name` / `description`、页面 / 分组 /
  条目的 `title` / `description`、选项 `label`、`info.value`、滑块 `unit`）既可以写
  普通字符串，也可以写语言映射对象，例如
  `"title": { "en": "Volume", "zh-Hans": "音量" }`。语言标签大小写不敏感、最多 16 种，
  形如 `^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$`。解析顺序：当前语言（`en` / `zh-Hans`）
  → 基础语言（如 `zh`）→ 同基础语言的第一项 → 英文 → 同英文基础语言的第一项 →
  第一项。面板不新增语言配置，仍跟随 Denial `localization.locale` / 系统 locale；
  切换语言后静态页面立即重绘，动态脚本会重新 `describe`。
- `pages[]`：`id`、`title`、可选 `description`、`sections[]`。
- `sections[]`：可选 `title`、`items[]`（整份扩展的 item id 必须唯一）。
- 控件类型：
  - `toggle`：布尔值，`default` 默认 `false`；
  - `choice`：2–6 个 `options`（`value` / `label`）与 `default`；
  - `slider`：`min` / `max` / `default`，可选 `step`（默认 1）、`unit`；拖拽时手柄
    连续跟随指针，松手时把值吸附到 `step` 并保存（脚本看到的仍是 `step` 对齐的值）；
  - `action`：两种执行方式，二选一：
    - `command { program, args }`：`program` 必须是绝对路径且不含 `.` / `..`；
      直接执行、不经过 shell，超时由配置控制，退出码非 0 视为失败；参数支持
      占位符 `{id}`、`{extension}`、`{extension_dir}`、`{value:<item-id>}`；
    - `handler`：交给扩展的脚本提供者处理（需要 manifest 有 `script`）；
  - `info`：只读 `value`（可由脚本动态提供）。
- 每个扩展最多 64 页、每页 32 个分组、每组 64 项、总计 512 项；
  `extension.json` 最大 1 MiB。所有字符串、数字与路径都有边界校验。

控件值只保存用户改过的项，写入
`$XDG_CONFIG_HOME/denial-panel/values.json`（原子写入、0600），按扩展 id 与
item id 索引；升级或重装扩展不会丢失值。未改动的项始终取 manifest 默认值。

## 脚本提供者（外部解释器或 QuickJS helper）

扩展可以在 manifest 顶层声明脚本，让第三方包用外部解释器或 JavaScript 写逻辑。
面板不内嵌解释器、不加载动态库、不经过 shell；脚本始终在独立进程中运行，通过
stdin/stdout 交换 JSON，超时后杀掉整个进程组。`script` 有两种互斥形式：

### 外部解释器（Python / shell / 外部 Node 等）

```json
{
  "schema_version": 1,
  "id": "org.example.scripted",
  "name": "Scripted Example",
  "script": {
    "program": "/usr/bin/python3",
    "args": ["{extension_dir}/main.py"]
  }
}
```

- `program` 必须是绝对路径且不含 `.` / `..`；直接启动、不经过 shell。`args` 只
  展开 `{extension}` 与 `{extension_dir}`；`{id}` / `{value:...}` 等动作占位符在
  脚本里不使用（值通过 JSON 请求传递），写了会直接报错。
- 解释器与依赖由扩展包通过 `depends` 声明；面板不管理解释器安装。

### QuickJS helper（JavaScript）

```json
{
  "schema_version": 1,
  "id": "org.example.scripted-js",
  "name": "Scripted JS Example",
  "script": {
    "engine": "quickjs",
    "entry": "main.js"
  }
}
```

- `engine` 必须是 `"quickjs"`；`entry` 是相对扩展目录的 JavaScript 文件路径，不能
  是绝对路径、不能含 `.` / `..` 或空路径段，必须是扩展目录内的普通 UTF-8 文件，
  最大 512 KiB（解析时与运行时都会检查，符号链接逃逸扩展目录会被拒绝）。
- 面板读取 `entry` 源码，把 `source` 与 `timeout_ms` 加入请求 JSON，然后启动独立的
  `denial-panel-js` helper 子进程。面板本身不链接 QuickJS，也不在面板进程里执行
  JavaScript。
- helper 为每个请求创建全新的 QuickJS runtime / context：内存上限 64 MiB、栈上限
  512 KiB、由剩余时间驱动的 interrupt handler；没有 Node.js API（`require`、
  `process`、`fs`、`fetch` 等）、不配置文件模块加载器，也没有网络或计时器宿主 API。
  helper 自身也受面板的进程组超时与 stdout / stderr 上限约束（见下）。

#### QuickJS 显式宿主 API

JavaScript 只能通过全局 `panel` 对象访问宿主能力，没有隐式文件系统、进程或网络
访问：

| API | 行为 |
| --- | --- |
| `panel.extension` / `panel.extensionDir` | 当前扩展 id 与规范化后的扩展目录绝对路径（只读字符串） |
| `panel.language` | 面板当前语言标签（`en` 或 `zh-Hans`，只读字符串），用于脚本自行生成动态文字 |
| `panel.describe(values, context)` | 脚本定义的函数，返回 `{ pages: [...] }`；由面板的 `describe` 请求调用 |
| `panel.actions` | 普通对象；`panel.actions.<handler> = (values, context) => result` 定义动作处理函数 |
| `panel.log(...args)` | 把参数格式化为一行写入 helper 的 stderr；单次最多 4 KiB，面板只保留前 16 KiB 错误文本 |
| `panel.readText(relativePath)` | 读取扩展目录内的 UTF-8 文本文件（相对路径、拒绝绝对路径 / `.` / `..` / 逃逸符号链接，最大 256 KiB），返回字符串；失败抛出 `Error` |
| `panel.run(program, args?)` | 直接执行绝对路径程序（不经 shell、绝对路径不含 `.` / `..` / 控制字符），`args` 最多 64 项、每项最多 4 KiB；stdin 关闭，stdout / stderr 各最多 256 KiB，受剩余脚本超时约束；返回 `{ success, code, stdout, stderr }`，启动失败 / 超时 / 输出过大抛出 `Error` |

- `panel.describe` 与 `panel.actions` 处理函数必须同步返回可 JSON 序列化的对象
  （不支持 Promise / 异步）。`context.item` 是当前动作 item id（describe 时为
  `null`）；`values` 是当前控件值。
- 动作处理函数返回 `{ ok: true, message?, values? }`，或直接 `throw new Error(...)`；
  helper 把异常转成 `{"error": "..."}`，面板按普通脚本错误处理。
- `panel.run` 以当前用户权限运行，不提权；宿主调用有明确边界，但不是把脚本降权到
  另一个用户。`panel.readText` 只允许扩展目录内的文件；需要读取其他内容必须显式
  使用 `panel.run`，并由扩展包自己承担相应权限风险。

### 通用行为

- 省略 `pages`（或显式写 `"dynamic": true`）时，面板在加载扩展、控件值变化以及
  动作完成后调用脚本的 `describe`，用返回的 `pages` 替换当前页面；如果同时提供
  `pages`，它作为首次 describe 完成前的静态回退。
- 不写 `dynamic` 且提供 `pages` 时，脚本只处理 `action.handler`，不会自动调用
  `describe`。
- 每个请求/响应是一个 JSON 对象；stdout 只放协议 JSON，日志写 stderr。超时由
  `scripts.timeout_seconds`（默认 5 秒，1–120）控制；QuickJS helper 自己执行该
  超时并留出 500 ms 让 helper 结束子进程、写出错误响应，面板随后仍以进程组超时
  作为兜底；stdout 上限 1 MiB，stderr 只保留前 16 KiB 用于错误提示。

### 请求（面板 → 脚本 stdin）

```json
{
  "protocol": 1,
  "op": "describe",
  "extension": "org.example.scripted",
  "extension_dir": "/usr/share/denial-panel/extensions/org.example.scripted",
  "language": "zh-Hans",
  "values": { "count": 0, "mode": "normal" }
}
```

`op` 为 `describe` 或 `action`。`action` 额外带 `handler` 与 `item` 字段；`values`
是当前值（已加载页面后包含默认值，首次 describe 时是用户已保存的值）；`language`
是面板当前语言标签（`en` 或 `zh-Hans`），供脚本本地化动态值与动作消息。QuickJS
请求还带 `source`（`entry` 文件内容）与 `timeout_ms`；外部解释器请求不带这两个
字段，面板不会把源码或超时信息发给外部解释器。

### 响应（脚本 stdout → 面板）

- `describe`：`{"pages": [ ... ]}`，`pages` 与 `extension.json` 的 `pages` 结构
  相同，文本字段同样可以写普通字符串或语言映射对象，并受 64 页 / 32 分组 / 每扩展
  512 项、所有字符串与数值边界校验。
- `action`：`{"ok": true, "message": "可选状态文字", "values": {"count": 1}}`；
  `message` 显示在底部状态 chip（最长 500 字节、不允许控制字符；脚本按请求里的
  `language` 自行本地化），`values` 会按当前 manifest 的控件类型与范围校验后写回
  `values.json`。返回 `{"error": "..."}` 或非零退出码会在界面显示错误；
  `ok: false` 同样视为失败。
- 失败、非法 JSON、超时或输出过大不会让面板崩溃：动态扩展保留上一次成功的页面，
  并在首页警告区显示原因。

完整可运行示例：

- [`examples/scripted/`](examples/scripted/)：Python 外部解释器，提供动态 `info`、
  滑块 / 选择和 `bump` / `reset` handler；
- [`examples/scripted-js/`](examples/scripted-js/)：QuickJS helper，演示
  `panel.log`、`panel.readText("note.txt")`、`panel.run("/bin/echo", ...)` 与
  `bump` / `reset` / `echo` handler。

两个示例都附带 `PKGBUILD` 与 `debian/` 打包配方。

## 扩展包（pacman `.pkg.tar.zst` / apt `.deb`）

第三方软件包直接做成普通的发行版包即可：把 `extension.json` 安装到系统目录

```text
/usr/share/denial-panel/extensions/<extension-id>/extension.json
```

面板通过 `$XDG_DATA_DIRS`（默认 `/usr/local/share:/usr/share`）发现它；安装、
升级和卸载都由发行版包管理器（`pacman -U` / `makepkg -si`，`apt install` /
`dpkg -i`）完成，不需要经过面板。包名、版本与依赖由 PKGBUILD / `debian/control`
决定（通常依赖 `denial-panel`）。安装或升级后重启面板即可看到新页面。

示例见 [`examples/hello/PKGBUILD`](examples/hello/PKGBUILD) 与
[`examples/hello/debian/`](examples/hello/debian/)（完整步骤见
[`examples/README.md`](examples/README.md)）：

```sh
# Arch / pacman（在 examples/hello 内）
makepkg -si
# 或 makepkg && sudo pacman -U denial-panel-hello-1.0.0-1-any.pkg.tar.zst

# Debian / apt（在 examples/hello 内）
dpkg-buildpackage -us -uc -b
sudo apt install ../denial-panel-hello_1.0.0_all.deb
```

面板**不提供**内置安装器、文件选择对话框或 `--install` / `--remove` 命令，
也不解析 `.deb` / `.pkg.tar.zst` 归档；扩展包的安装、升级、卸载、文件内容与签名
完全由发行版包管理器负责。面板只读发现 `$XDG_DATA_DIRS/denial-panel/extensions`
下的目录，并校验每个 `extension.json`；损坏的 manifest 会显示警告并跳过，不影响
其他扩展。

## 配置

Schema 唯一事实来源：[`config.schema.json`](config.schema.json)。优先级从低到高：
内置默认值 → 系统 `$XDG_CONFIG_DIRS/denial-panel/config.toml`（只取第一个可读的）
→ 用户 `$XDG_CONFIG_HOME/denial-panel/config.toml` → 环境变量 → CLI `--set`。
非法值按字段回退下一层并告警；未知键保留并告警；面板不写回 `config.toml`。

| 字段 | 默认值 | 说明 |
| --- | --- | --- |
| `schema_version` | 必填，`1` | 其它版本整份忽略 |
| `extensions.show_system` | `true` | 是否显示 `$XDG_DATA_DIRS` 下的系统扩展 |
| `extensions.hidden` | `[]` | 隐藏的扩展 id（不卸载，重装后仍隐藏） |
| `actions.timeout_seconds` | `30` | 扩展动作最长运行秒数（1–600） |
| `scripts.timeout_seconds` | `5` | 单次脚本提供者请求（describe / action）最长运行秒数（1–120） |
| `ui.sidebar_width` | `320` | 宽屏侧栏宽度（240–480 lp）；窗口窄于侧栏 + 480 时切换为单栏 |
| `ui.show_versions` | `true` | 在侧栏与页面卡片显示扩展版本 |

环境变量：`DENIAL_PANEL_EXTENSIONS_SHOW_SYSTEM`、
`DENIAL_PANEL_EXTENSIONS_HIDDEN`（逗号分隔 id）、
`DENIAL_PANEL_ACTIONS_TIMEOUT_SECONDS`、`DENIAL_PANEL_SCRIPTS_TIMEOUT_SECONDS`、
`DENIAL_PANEL_UI_SIDEBAR_WIDTH`、`DENIAL_PANEL_UI_SHOW_VERSIONS`。CLI 覆盖示例：
`denial-panel --set ui.show_versions=false --set extensions.hidden=org.example.a`。

## 界面

- 复用 Denial Settings 的布局与元素：宽屏为侧栏 + 详情双栏，窄屏为单栏；使用
  `denial-look-gpui` 的 `island`、`glass_group`、`chip`、`control_fill`、
  `control_radius`、`backing`、`icon`、`say` 与共享文本输入框
  `denial_look_gpui::input`（搜索框）。
- 主题、强调色、玻璃、圆角、字体、缩放、动画减弱全部实时来自
  `denial_look::Look::load()` + `SettingsWatch`，面板不复制这些设置。
- 顶部使用 `under_status_bar`；软键盘避让使用
  `window.handle_keyboard_inset()` / `observe_keyboard_inset` 与事件里的高度和
  时长（`Look::tween` + `ease_out_cubic`），不写死键盘高度或动画时长。
- 首页按扩展分组列出页面；空状态在内容区垂直 / 水平居中，说明用包管理器安装
  扩展包，不提供面板内安装或移除按钮。
- 界面文字通过 `denial_look::words` 跟随 Denial 的 `localization.locale`；未配置
  时按系统语言（`LC_ALL` / `LC_MESSAGES` / `LANG`，中文显示简体中文，其余英文）。
  当前包含英文与简体中文词表；扩展文本用语言映射对象跟随同一语言，切换语言时
  重建搜索并重新运行动态脚本。
- 搜索匹配扩展名、页面标题 / 描述、分组标题与条目标题 / 描述；`Back` / `Escape`
  先结束搜索，再返回首页。
- 页面控件：开关、分段选择、滑块（触摸 / 鼠标拖拽时由控件 claim，不带动页面
  滚动；拖拽期间手柄全分辨率连续跟随，松手按 `step` 吸附保存）、动作按钮（后台
  执行，底部 chip 显示进行中 / 完成 / 失败）与信息行。开关与分段选择使用
  `denial_look_gpui::motion` 的 `eased` / `sprung` 弹簧，和 Denial Settings 的
  控件动效、滑块视觉常量保持一致。
- 底部状态提示使用 `denial_look_gpui::motion::Notice`（淡入上浮、`motion::NOTICE`
  后淡出下沉），chip 采用 Denial 其它应用 toast 的 `px(14)` / `py(7)` / `13px`
  文字与 15px 图标，保证上下留白和错误色一致。
- 列表区域使用 `cull_offscreen` + 滚动句柄；扩展数量按包安装规模增长，当前
  侧栏 / 页面以滚动 `div` 渲染（内容有界），未使用 `island_list`。

## 复用与依赖

复用了固定 commit 的 `denialwm/gpui` fork、`denial-look`（主题、材料、语言词表）
与 `denial-look-gpui`（图标、共享输入框、insets、motion）。依赖 `serde` /
`serde_json` / `toml` / `log` / `libc`；测试使用 `tempfile`；QuickJS helper 使用
`rquickjs 0.15.0`（MIT，编译 QuickJS C 源码，仅由 `denial-panel-js` 二进制链接；
`denial-panel` 二进制本身不链接）。理由与许可见 [`docs/reuse.md`](../../docs/reuse.md)
第 13 节、[ADR-0011](../../docs/decisions/0011-panel-quickjs-helper.md) 与
[ADR-0012](../../docs/decisions/0012-panel-package-manager-only.md)、
[ADR-0013](../../docs/decisions/0013-panel-i18n-and-control-motion.md)。没有修改 Denial
或 `denial-apps` 上游。

## 已知限制

- 扩展页面仍由面板按 manifest schema 渲染，不能提供任意自定义控件或原生页面；
  需要新控件类型时必须扩展本面板的 manifest schema 与渲染（并更新 schema 与测试）。
  脚本提供者可以决定页面内容、动态 `info`、选项 / 滑块范围、动作与状态文字，并
  可写回控件值，但 UI 视觉与布局仍统一由面板绘制。扩展本地化只提供字段级语言映射，
  不提供翻译目录、插值或复数规则；动态值与动作消息需要脚本按 `language` 自行
  本地化。
- 脚本必须是独立的外部进程（QuickJS 也是独立的 `denial-panel-js` helper）；面板
  进程不内嵌 Python / JS 运行时，也不管理外部解释器或依赖安装（由扩展包通过
  `depends` 声明）。脚本在每次 describe / action 时重新启动，没有常驻进程或跨调用
  内存状态；需要持久化时由脚本自行写入扩展自己的数据文件。QuickJS 扩展要求系统
  已安装 `denial-panel-js`（由面板发行版包提供，或通过 `DENIAL_PANEL_JS_HELPER`
  指向绝对路径）。
- QuickJS helper 不是完整的操作系统沙箱：它在独立进程中以当前用户权限运行，依靠
  QuickJS 内存 / 栈 / 超时限制、无 Node API、显式宿主 API 与进程组超时降低风险，
  但没有 seccomp / Landlock / 用户命名空间隔离；`panel.run` 可显式启动程序。不要
  安装不可信的扩展包。
- 脚本 stdout 只返回一次 JSON，不支持流式进度或日志展示（日志走 stderr，仅失败时
  截断显示在错误里）；QuickJS 处理函数必须同步，不支持 Promise。
- 不提供内置页面（包括面板自身配置页）；面板配置通过 schema、TOML、环境变量与
  `--set` 调整。
- 没有做视觉验收；界面与交互（宽 / 窄布局、触摸滑块、软键盘避让、空状态居中、
  系统语言切换）需要在真实 Denial 会话中由用户验证。发现 / 配置 / 命令执行 /
  脚本提供者 / QuickJS helper 有单元与集成测试，但未在真实 `makepkg` /
  `dpkg-buildpackage` 构建链与 Denial 桌面上端到端验证。
- 单实例、`--page` 打开已有窗口等会话集成尚未实现；当前再次启动会打开新窗口。

## 许可与归属

原创代码采用 GPL-3.0-or-later。图标 `assets/org.denialwm.Panel.svg` / `.png`
为本仓库原创。复用的 GPUI fork 与 `denial-look*` 保留各自许可与归属（含
`denial-look-gpui` 输入框改编自 Zed GPUI 示例的 Apache-2.0 声明）。
