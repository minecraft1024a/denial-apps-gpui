# denial-panel 扩展（插件）开发指南

`denial-panel` 本身不提供任何内置页面。所有页面都来自发行版软件包安装的**扩展**
（也可以叫插件）：一个扩展是一个目录，里面有 `extension.json`，可选附带脚本、
数据文件或其它资源。面板只负责发现、校验和渲染扩展，不把扩展的原生代码加载进
面板进程；需要逻辑时，扩展通过独立的 `denial-panel-js` QuickJS helper 进程运行。

本文面向扩展作者。Manifest 的完整机器可读定义见
[`extension.schema.json`](../extension.schema.json)，可直接运行的例子见
[`examples/`](../examples/README.md)，面板自身说明见 [`../README.md`](../README.md)。

## 1. 最小扩展示例

在扩展目录里放一个 `extension.json`：

```json
{
  "schema_version": 1,
  "id": "org.example.demo",
  "name": {
    "en": "Demo",
    "zh-Hans": "演示"
  },
  "description": {
    "en": "A minimal Denial Panel extension.",
    "zh-Hans": "一个最小的 Denial Panel 扩展。"
  },
  "version": "1.0.0",
  "icon": "extension",
  "pages": [
    {
      "id": "main",
      "title": {
        "en": "Main",
        "zh-Hans": "主页"
      },
      "sections": [
        {
          "title": {
            "en": "General",
            "zh-Hans": "常规"
          },
          "items": [
            {
              "id": "enabled",
              "type": "toggle",
              "title": {
                "en": "Enable demo",
                "zh-Hans": "启用演示"
              },
              "description": {
                "en": "A boolean value saved per extension and item id.",
                "zh-Hans": "按扩展和条目 id 保存的布尔值。"
              },
              "default": true
            },
            {
              "id": "mode",
              "type": "choice",
              "title": {
                "en": "Mode",
                "zh-Hans": "模式"
              },
              "default": "normal",
              "options": [
                {
                  "value": "normal",
                  "label": {
                    "en": "Normal",
                    "zh-Hans": "普通"
                  }
                },
                {
                  "value": "quiet",
                  "label": {
                    "en": "Quiet",
                    "zh-Hans": "安静"
                  }
                }
              ]
            },
            {
              "id": "level",
              "type": "slider",
              "title": {
                "en": "Level",
                "zh-Hans": "级别"
              },
              "min": 0,
              "max": 10,
              "step": 1,
              "default": 5
            },
            {
              "id": "apply",
              "type": "action",
              "title": {
                "en": "Apply",
                "zh-Hans": "应用"
              },
              "command": {
                "program": "/bin/echo",
                "args": [
                  "{extension}",
                  "{id}",
                  "{value:enabled}",
                  "{value:mode}",
                  "{value:level}"
                ]
              }
            },
            {
              "id": "about",
              "type": "info",
              "title": {
                "en": "About",
                "zh-Hans": "关于"
              },
              "value": {
                "en": "Demo extension 1.0.0",
                "zh-Hans": "演示扩展 1.0.0"
              }
            }
          ]
        }
      ]
    }
  ]
}
```

### 本地试用

正式安装只能通过发行版包管理器（见第 7 节）。开发时可以把扩展目录放到用户数据
目录，用临时 XDG 目录启动面板，避免改动真实配置：

```sh
tmp=$(mktemp -d)
mkdir -p "$tmp/data/denial-panel/extensions/org.example.demo"
cp extension.json "$tmp/data/denial-panel/extensions/org.example.demo/"
XDG_DATA_HOME="$tmp/data" \
XDG_CONFIG_HOME="$tmp/config" \
XDG_STATE_HOME="$tmp/state" \
XDG_CACHE_HOME="$tmp/cache" \
  cargo run -p denial-panel -- --page org.example.demo/main
```

目录名不必等于扩展 `id`，但推荐一致；同一 `id` 的用户目录副本会遮蔽系统扩展。
如果同时放脚本，把脚本文件和它需要的资源一起复制进该扩展目录。

## 2. 发现与加载

面板按以下顺序扫描扩展：

1. `$XDG_DATA_HOME/denial-panel/extensions/*`（用户目录，只用于本地测试 / 覆盖）；
2. `$XDG_DATA_DIRS/denial-panel/extensions/*` 的每一项（默认
   `/usr/local/share:/usr/share`，正式扩展包安装在这里）。

规则：

- 每个直接子目录（忽略以 `.` 开头的目录）里必须有 `extension.json`；没有
  manifest 的目录会产生警告并跳过。
- 同一扩展 `id` 第一次出现者生效：用户副本遮蔽系统副本；系统目录之间也按
  `XDG_DATA_DIRS` 顺序先到先得。
- manifest 解析失败只影响该扩展：面板在首页警告区列出原因，其它扩展照常加载。
- 动态脚本失败时保留上一次成功 `describe` 得到的页面，并在首页警告区显示错误。
- 扩展在侧栏中按当前语言的显示名称排序，名称相同再按 `id` 排序。
- 用户可以用面板配置 `extensions.hidden` 隐藏扩展，或用
  `extensions.show_system = false` 只显示用户目录副本；这是用户配置，不属于扩展
  manifest。

## 3. Manifest 参考

### 顶层字段

| 字段 | 必填 | 说明 |
| --- | --- | --- |
| `schema_version` | 是 | 必须为整数 `1`；其它版本整份 manifest 被拒绝 |
| `id` | 是 | 稳定扩展 id，建议反向域名。1–128 字节，首字符为 ASCII 字母或数字，后续只能是字母、数字、`.`、`_`、`-`，不能包含 `..` |
| `name` | 是 | 本地化标题，每个语言文本最多 200 字节 |
| `description` | 否 | 本地化说明，每个语言文本最多 1000 字节 |
| `version` | 否 | 最多 64 字节的版本字符串，可显示在扩展卡片与侧栏 |
| `icon` | 否 | Denial 内置图标名（字母、数字、`-`、`_`，最多 64 字节），例如 `extension`、`wifi`、`volume`、`palette`；未知名称回退到扩展图标 |
| `script` | 否 | QuickJS 脚本提供者，见第 5 节；只接受 `{ "engine": "quickjs", "entry": "main.js" }` |
| `dynamic` | 否 | 布尔值；为 `true` 时用脚本 `describe` 动态提供页面。省略时：有 `script` 且没有 `pages` 自动为 `true`，否则为 `false` |
| `pages` | 条件必填 | 页面数组。没有 `script` 或 `dynamic = false` 时必填；动态扩展可以省略，或作为首次 `describe` 完成前的静态回退 |

约束与上限：

- `extension.json` 最大 1 MiB。
- 最多 64 页；每页最多 32 个分组；每个分组最多 64 项；整份扩展最多 512 项。
- 页面 `id` 在扩展内唯一；条目 `id` 在整个扩展内唯一（跨页面也不能重复）。
- 所有 `id`（页面、条目、选项 `value`、`handler`、curve 点、slider-list 行）使用
  与扩展 `id` 相同的字符集，首字符为字母或数字，最长 128 字节（选项 `value` 最长
  128 字节）。curve 点与 slider-list 行的 `id` 分别在自己的控件内唯一。
- 必填文本不能为空；可选的 `description` 可以省略（空字符串视作未提供）。所有
  文本不能包含控制字符；长度按 UTF-8 字节计算。不同字段上限：标题 / 分组标题 /
  选项标签 200 字节，说明 / `info.value` 1000 字节，滑块 / 曲线 / 行 `unit` 24 字节，
  `text.placeholder` 200 字节。
- 数字必须是有限值且绝对值不超过 `1e12`；滑块 / 曲线 / 滑条行的 `min < max`，
  `step > 0` 且 `(max - min) / step <= 100000`，默认值必须在范围内。curve 的 `x`
  必须是正数频率（Hz）；`default` 数字数组长度必须等于点数。`slider-list` 最多 32
  行，`curve` 最多 32 个点，`text.maxLength` 为 1–256（默认 256）。
- 未知的 JSON 字段会被拒绝，manifest 不是“宽松扩展”格式。

### 页面、分组与控件

```text
pages[]                    页面：id, title, 可选 description, sections[]
  sections[]               分组：可选 title, items[]
    items[]                控件：id, type, title, 可选 description, 类型字段
```

八种控件类型：

#### `toggle`

```json
{ "id": "enabled", "type": "toggle", "title": "Enabled", "default": true }
```

布尔值；`default` 省略时为 `false`。用户修改后保存到 `values.json`。

#### `choice`

```json
{
  "id": "mode",
  "type": "choice",
  "title": "Mode",
  "default": "normal",
  "options": [
    { "value": "normal", "label": "Normal" },
    { "value": "quiet", "label": "Quiet" }
  ]
}
```

2–6 个选项；`value` 必须非空且互不重复；`default` 必须是其中一个 `value`。

#### `slider`

```json
{
  "id": "level",
  "type": "slider",
  "title": "Level",
  "min": 0,
  "max": 10,
  "step": 1,
  "default": 5,
  "unit": "%"
}
```

`step` 省略时为 `1`。拖拽期间手柄连续跟随指针，松手时把值吸附到 `step` 并保存；
脚本看到的也是吸附后的值。显示时整数不带小数点，非整数最多显示 6 位小数；
`unit` 为 `%` 时直接贴在数字后（`50%`），其它单位加一个空格（`5 dB`）。

#### `curve`

```json
{
  "id": "eqCurve",
  "type": "curve",
  "title": "EQ curve",
  "min": -12,
  "max": 12,
  "step": 1,
  "unit": "dB",
  "showRows": true,
  "points": [
    { "id": "low", "label": "100 Hz", "x": 100 },
    { "id": "mid", "label": "1 kHz", "x": 1000 },
    { "id": "high", "label": "8 kHz", "x": 8000 }
  ],
  "default": [0, 2, -2]
}
```

多段 EQ 曲线：1–32 个点，`x` 为频率 Hz，按 x 升序排列后显示在对数横轴上；
纵轴按 `min..=max` 绘制网格。`step` 省略时为 `1`；`unit` 用于显示数值。值为数字
数组（按 x 排序后的每点一个数字），写入时校验长度、范围与数字类型，合法数字按
`step` 吸附。鼠标或触摸上下拖动会选中最近频点并实时预览，松手提交并保存；选中
点显示标签与当前数值。`showRows: true` 时曲线下方为每个点显示一行滑条，与曲线
共享同一个数组值。越界、长度不对或非数字的动作返回值会被拒绝，面板不会崩溃。

#### `slider-list`

```json
{
  "id": "eqBands",
  "type": "slider-list",
  "title": "EQ bands",
  "rows": [
    {
      "id": "low",
      "title": "100 Hz",
      "min": -12,
      "max": 12,
      "step": 1,
      "unit": "dB",
      "default": 0
    },
    {
      "id": "high",
      "title": "8 kHz",
      "min": -12,
      "max": 12,
      "step": 1,
      "unit": "dB",
      "default": 0
    }
  ]
}
```

1–32 行滑条显示在同一张列表卡片内；每行有唯一的 `id`、`title`、`min` / `max` /
`step` / `default`，可选 `description` 与 `unit`。拖动（鼠标或触摸）时实时更新，
松手按该行 `step` 吸附并保存。值是 `{ "<row-id>": number }` 对象；缺失的行使用
该行 `default`，动作返回值里出现未知行 id、越界值或非数字会被拒绝。

#### `text`

```json
{
  "id": "profileName",
  "type": "text",
  "title": "Preset name",
  "placeholder": { "en": "New preset name", "zh-Hans": "新预设名称" },
  "maxLength": 48,
  "default": ""
}
```

单行文本输入框：`default` 省略时为空字符串；`maxLength` 为 1–256（默认 256）；
`placeholder` 是本地化文本，最多 200 字节。值为字符串，允许清空；控制字符会被
过滤，超长输入按字符数截断。输入框复用 `denial_look_gpui::input`（走 GPUI fork
的 text-input-v3 / IME，由 Denial shell 的软键盘弹出）。输入过程中实时更新内存
值，按回车或在失焦时提交、持久化并刷新动态页面。

#### `action`

```json
{
  "id": "apply",
  "type": "action",
  "title": "Apply",
  "command": { "program": "/usr/bin/foo", "args": ["{value:mode}"] }
}
```

或者交给脚本提供者：

```json
{
  "id": "bump",
  "type": "action",
  "title": "Bump",
  "handler": "bump"
}
```

`command` 与 `handler` 必须二选一且不能同时出现。`handler` 要求 manifest 有
`script`；否则解析时直接报错。动作按钮在后台执行，期间不能同时启动第二个动作；
结果通过底部状态提示显示。

#### `info`

```json
{ "id": "about", "type": "info", "title": "About", "value": "Version 1.0" }
```

只读文本。静态 manifest 中的 `value` 可以是普通字符串或语言映射；动态扩展可以
在脚本 `describe` 中计算新的 `value`。

### 本地化文本

所有用户可见文本字段都接受两种形式：

```json
"title": "Volume"
```

或语言映射对象：

```json
"title": {
  "en": "Volume",
  "zh-Hans": "音量",
  "zh-CN": "音量"
}
```

规则：

- 语言标签大小写不敏感，解析时统一小写；每个字段最多 16 种语言；标签形如
  `^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$`，最长 35 字节。
- 解析顺序：当前语言（面板目前为 `en` 或 `zh-Hans`）→ 基础语言（例如 `zh`）→
  同基础语言的第一项 → 英文 → 同英文基础语言的第一项 → 第一项。
- 普通字符串对所有语言使用同一文字。
- 面板不提供翻译目录、占位符插值或复数规则；动态 `info.value` 和动作 `message`
  由脚本根据请求里的 `language` 自行本地化。
- 切换 Denial / 系统语言时，静态页面直接使用新语言；动态扩展会重新调用
  `describe`，动作消息由下一次动作按新 `language` 生成。

## 4. 直接命令动作（`command`）

`command` 直接启动程序，**不经过 shell**，因此不需要也不允许把整条命令拼成一个
字符串：

```json
"command": {
  "program": "/usr/bin/logger",
  "args": ["-t", "denial-panel", "{extension}: {id}={value:level}"]
}
```

- `program` 必须是绝对路径，不能包含 `.` 或 `..` 路径段，也不能含 NUL；程序路径
  本身不展开占位符。
- `args` 最多 64 项，每项最多 4096 字节，不能含 NUL。
- `args` 支持以下占位符；未知或格式错误的占位符会在点击时报错，而不是把花括号
  原样传给程序：

| 占位符 | 展开为 |
| --- | --- |
| `{id}` | 当前动作条目的 `id` |
| `{extension}` | 扩展 `id` |
| `{extension_dir}` | 扩展目录的绝对路径 |
| `{value:<item-id>}` | 另一个条目的当前值：toggle 为 `true` / `false`，choice 为选项 `value`，slider 为数字，curve / slider-list 为 JSON 文本，text 为字符串，info 为当前语言的文本 |

- 子进程的 stdin / stdout / stderr 都关闭，以当前用户权限运行，不提权。
- 超时由面板配置 `actions.timeout_seconds` 控制（默认 30 秒，范围 1–600 秒）；
  退出码非 0 或超时视为失败，错误显示在底部状态提示。
- `command` 调用的工具及其依赖由扩展包通过发行版包的 `depends` 声明；面板不负责安装。

## 5. 脚本提供者（QuickJS helper）

脚本提供者让扩展拥有动态页面和动作逻辑，只支持 QuickJS 形式。面板不会在自身进程里
执行脚本：每次请求启动一个新的 `denial-panel-js` helper 子进程，写入一个 JSON 请求到
stdin，关闭 stdin，从 stdout 读取一个 JSON 响应，然后等待进程退出。超时会杀掉整个
进程组。面板二进制不链接 QuickJS，也不加载原生扩展代码。

### 5.1 Manifest 与 helper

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

- `engine` 必须是 `"quickjs"`；`entry` 是相对扩展目录的 JavaScript 文件路径，
  不能是绝对路径、不能含 `.` / `..` 或空路径段，且必须是扩展目录内的普通 UTF-8
  文件，最大 512 KiB。解析 manifest 与运行时都会检查，符号链接逃逸扩展目录会被
  拒绝。`script` 不再接受 `program` / `args` 等外部解释器字段，未知字段会报错。
- 面板读取 `entry` 源码，把 `source`、`timeout_ms`、`paths` 与 `state_file` 加入
  请求 JSON，然后启动独立的 `denial-panel-js` helper 子进程。
- helper 查找顺序：环境变量 `DENIAL_PANEL_JS_HELPER`（必须是存在的绝对路径）→
  `denial-panel` 可执行文件同目录 → 其上级目录 → `/usr/libexec/denial-panel/` →
  `/usr/lib/denial-panel/` → `/usr/bin/`。发行版包通常安装到
  `/usr/libexec/denial-panel/denial-panel-js`。
- helper 为每个请求创建全新的 QuickJS runtime / context：内存上限 64 MiB、栈上限
  512 KiB、GC 阈值 4 MiB、由剩余时间驱动的 interrupt handler。没有 Node.js API
  （`require`、`process`、`fs`、`fetch` 等）、模块加载器、网络或计时器宿主 API；
  处理函数必须同步返回，不支持 Promise。

### 5.2 动态页面与调用时机

- 省略 `pages` 或显式写 `"dynamic": true` 时，面板在以下时机调用脚本的
  `describe`：加载扩展、语言变化、控件值变化、动作成功完成之后。返回的 `pages`
  替换当前页面。
- 同时提供 `pages` 和 `dynamic: true` 时，manifest 的 `pages` 是首次 `describe`
  完成前的静态回退。
- 提供 `pages` 且没有 `dynamic: true`（也没有省略 `pages` 触发自动动态）时，
  脚本只处理 `action.handler`，不会自动调用 `describe`。
- 每次 `describe` / `action` 都是全新进程，没有跨调用内存状态。需要持久化时，
  使用面板保存的控件值、`panel.storage`（扩展私有 JSON 存储），或用
  `panel.writeFile` 显式写入文件；不要写入扩展安装目录（系统包目录通常只读）。
- 面板对同一个扩展的 `describe` 使用递增序号；过期的旧响应会被丢弃，不会覆盖
  新页面。

### 5.3 请求 JSON（面板 → helper stdin）

`describe` 请求示例：

```json
{
  "protocol": 1,
  "op": "describe",
  "extension": "org.example.scripted-js",
  "extension_dir": "/usr/share/denial-panel/extensions/org.example.scripted-js",
  "language": "zh-Hans",
  "values": { "count": 0, "mode": "normal" },
  "source": "const api = globalThis.panel; ...",
  "timeout_ms": 5000,
  "paths": {
    "home": "/home/user",
    "data": "/home/user/.local/share",
    "config": "/home/user/.config",
    "state": "/home/user/.local/state",
    "cache": "/home/user/.cache"
  },
  "state_file": "/home/user/.local/state/denial-panel/extensions/org.example.scripted-js/state.json"
}
```

`action` 请求额外带 `handler` 与 `item` 字段。字段说明：

| 字段 | 说明 |
| --- | --- |
| `protocol` | 固定为 `1` |
| `op` | `"describe"` 或 `"action"` |
| `extension` | 扩展 `id` |
| `extension_dir` | 规范化后的扩展目录绝对路径 |
| `language` | 面板当前语言标签（目前为 `en` 或 `zh-Hans`），用于脚本自行生成本地化文本 |
| `handler` | 仅 `action`：动作条目声明的 `handler` 名 |
| `item` | 仅 `action`：触发动作的条目 `id` |
| `values` | 当前控件值映射（包含 toggle / choice / slider / curve / slider-list / text 等有值控件） |
| `source` | `entry` 文件内容（UTF-8，最大 512 KiB） |
| `timeout_ms` | 本次请求的超时毫秒数 |
| `paths` | 当前 XDG 路径 `{ home, data, config, state, cache }`；`home` 可能为 `null` |
| `state_file` | 扩展私有 `panel.storage` 状态文件路径 |

`values` 的细节：

- 如果 manifest 已有 `pages`（包括静态回退页面），请求会先补齐这些页面中所有
  有值控件（toggle / choice / slider / curve / slider-list / text）的默认值。
- 如果 manifest 没有 `pages` 且还没有成功 `describe` 过，`values` 只包含用户保存
  过的值；脚本应对缺失的键使用自己的默认值，并在 `describe` 返回的控件中声明
  `default`。
- 成功 `describe` 后，后续请求会包含新页面中控件的默认值。
- 值类型：toggle 为布尔值，choice 为字符串，slider 为数字，curve 为数字数组，
  slider-list 为 `{ rowId: number }` 对象，text 为字符串。

### 5.4 响应 JSON（helper stdout → 面板）

stdout 只能写一个 JSON 对象；调试输出和日志写到 stderr，否则会破坏协议。

`describe` 响应：

```json
{
  "pages": [
    {
      "id": "main",
      "title": { "en": "Scripted", "zh-Hans": "脚本扩展" },
      "sections": [
        {
          "title": { "en": "Live", "zh-Hans": "实时" },
          "items": [
            {
              "id": "summary",
              "type": "info",
              "title": { "en": "Summary", "zh-Hans": "摘要" },
              "value": "3 items"
            }
          ]
        }
      ]
    }
  ]
}
```

- `pages` 的结构、校验、数量上限和本地化文本规则与 manifest 的 `pages` 完全相同。
- 动态 `describe` 返回的页面中，用户可见文本同样可以使用语言映射对象；也可以
  使用请求里的 `language` 生成普通字符串。

`action` 响应：

```json
{
  "ok": true,
  "message": "Count is now 4",
  "values": { "count": 4 }
}
```

- `message` 可选：非空字符串，最长 500 字节，去掉首尾空白后不能包含控制字符；
  显示在底部状态提示 chip 中。脚本应按请求里的 `language` 自行本地化。
- `values` 可选：最多 512 项；每个键必须是当前扩展页面中存在的控件 `id`，值必须
  符合该控件的类型与范围（choice 必须在选项内，slider 必须在 `min..=max` 内，
  toggle 必须是布尔值，curve 必须是正确长度的数字数组且每项在范围内，slider-list
  必须是只含已知行 id 的数字对象，text 必须是字符串并按 `maxLength` 截断）。
  校验通过后写入 `values.json`；动态扩展会在动作成功后再次调用 `describe`，
  用新的 `values` 刷新页面（例如新保存的预设出现在 choice 选项里）。
- 失败可以返回 `{"error": "原因"}`、`{"ok": false, "message": "原因"}`，或直接
  抛出 JS 异常（QuickJS 会转成 `error` 响应）；非零退出码也视为失败。失败不会
  修改控件值，也不会让面板崩溃；动态扩展保留上一次成功的页面，并在首页显示
  警告；动作错误显示在底部状态提示。

### 5.5 QuickJS 显式宿主 API

JavaScript 只能通过全局 `panel` 对象访问宿主能力；没有隐式文件系统、进程或网络
访问：

| API | 行为 |
| --- | --- |
| `panel.extension` | 当前扩展 `id`（只读字符串） |
| `panel.extensionDir` | 规范化后的扩展目录绝对路径（只读字符串） |
| `panel.language` | 面板当前语言标签（`en` 或 `zh-Hans`，只读字符串） |
| `panel.paths` | 只读 `{ home, data, config, state, cache }`，来自当前 XDG 路径（`home` 可能为 `null`） |
| `panel.describe(values, context)` | 脚本定义的函数，`describe` 请求调用；必须返回 `{ pages: [...] }`。`context.item` 在 `describe` 时为 `null` |
| `panel.actions` | 普通对象；`panel.actions.<handler> = (values, context) => result` 定义动作处理函数。`context.item` 是触发动作的条目 `id` |
| `panel.log(...args)` | 把参数格式化为一行写入 helper stderr（字符串原样，其它值尝试 JSON）；单次最多 4 KiB |
| `console.log` / `console.warn` / `console.error`（以及 `info` / `debug`） | 等价于 `panel.log` |
| `panel.readText(relativePath)` | 读取扩展目录内的 UTF-8 文本文件（相对路径、拒绝绝对路径 / `.` / `..` / 逃逸符号链接，最大 256 KiB），返回字符串；失败抛出 `Error` |
| `panel.readFile(path)` | 读取绝对路径的 UTF-8 普通文件并返回字符串；路径不能含 `.` / `..` / 控制字符，最大 256 KiB；失败抛出 `Error` |
| `panel.writeFile(path, text)` | 原子写入绝对路径的 UTF-8 文件（同目录临时文件 + 重命名）；新文件权限 0600，已有普通文件保留原权限；父目录必须存在，目标不能是符号链接 / 目录；文本最大 256 KiB |
| `panel.getenv(name)` | 读取环境变量，返回字符串或 `null`；名称最多 256 字节，不能含 `=` / NUL |
| `panel.storage.get/set/delete/keys` | 扩展私有 JSON 存储，见 5.6 |
| `panel.run(program, args?, options?)` | 直接执行绝对路径程序（不经过 shell），见 5.5.1 |

补充：

- `panel.describe` 与 `panel.actions` 处理函数必须**同步**返回可 JSON 序列化的对象，
  不支持 Promise / 异步；返回 `undefined` 会报错。
- 所有宿主调用失败都转成 JS 异常；面板最终按普通脚本错误处理。

#### 5.5.1 `panel.run` 选项

```js
const result = api.run("/usr/bin/tool", ["arg1"], {
  input: "stdin text",
  cwd: "/absolute/directory",
  env: { EXTRA: "value" },
  timeoutMs: 2000,
});
```

- `program` 必须是绝对路径，不含 `.` / `..` / 控制字符；直接启动，不经过 shell。
- `args` 为数组（元素转成字符串），最多 64 项、每项最多 4 KiB、不能含 NUL。
- `options` 只能包含以下字段，未知字段报错：
  - `input`：写入子进程 stdin 的字符串，最多 1 MiB；省略时 stdin 关闭；
  - `cwd`：绝对路径工作目录（不含 `.` / `..` / 控制字符）；
  - `env`：覆盖 / 追加到继承环境上的键值对，最多 64 项，键最多 256 字节且不能含
    `=` / NUL，值最多 4096 字节且不能含 NUL；
  - `timeoutMs`：1–120000 的整数毫秒，且不会超过剩余脚本超时；超时杀掉整个子进程组。
- stdout / stderr 各最多 256 KiB，超过即抛错；返回
  `{ success, code, stdout, stderr }`。非零退出码不抛异常，由 `success` / `code` 表示；
  启动失败、超时、输出超限等抛出 `Error`。helper 用独立进程组运行子进程并设置
  `PR_SET_PDEATHSIG`，避免兜底超时后残留直接子进程。

### 5.6 日志、存储与文件访问

**日志**

- `panel.log` 与 `console.*` 写入 helper 的 stderr（单条最多 4 KiB，单次请求最多保留
  前 16 KiB）。
- 面板**始终**把 stderr 转发到自身 stderr（前缀 `panel: script <extension-id> [op]:`），
  并追加到 `$XDG_STATE_HOME/denial-panel/extensions/<extension-id>/script.log`
  （权限 0600；文件达到 256 KiB 后在下一次写入前轮转为 `script.log.1`）。
- 脚本失败时，stderr 还会附在错误信息中显示在首页警告区 / 底部状态提示。
- 面板自身日志写到 stderr，级别由 `RUST_LOG`（`error` / `warn` / `info` /
  `debug`）控制；脚本日志不受 `RUST_LOG` 过滤。面板不提供内置日志查看页面。

**`panel.storage`**

- 数据保存在 `$XDG_STATE_HOME/denial-panel/extensions/<extension-id>/state.json`
  （JSON `{ "schema_version": 1, "values": { ... } }`，原子写入、0600）。
- 总大小最多 256 KiB、最多 256 个 key、key 最多 128 字节且不能含控制字符；值必须
  可 JSON 序列化。`get` 对不存在的 key 返回 `undefined`，`keys()` 返回按字母排序的
  数组，`delete` 删除不存在的 key 是空操作。
- 与面板控件值 `values.json` 分开；升级 / 重装扩展保留数据，卸载扩展后仍保留。

**文件访问**

- `panel.readText` 只允许扩展目录内的文件；扩展随包资源用 `readText`。
- `panel.readFile` / `panel.writeFile` 接受当前用户可访问的绝对路径，最大 256 KiB，
  只处理 UTF-8 文本；`writeFile` 不创建父目录，拒绝符号链接 / 目录目标。
- 所有宿主能力都以当前用户权限运行，不提权；`panel.readFile` / `panel.writeFile`
  与 `panel.run` 能访问当前用户本来就能访问的资源，不是降权沙箱。需要特权时走
  D-Bus / systemd 服务 + polkit，不要在脚本里调用 `sudo`。

### 5.7 超时、输出与错误边界

- 单次脚本请求超时由面板配置 `scripts.timeout_seconds` 控制（默认 5 秒，范围
  1–120 秒）。超时后杀掉整个进程组；QuickJS helper 自己按 `timeout_ms` 中断脚本
  并留出 500 ms 清理子进程、写出错误响应，面板再以进程组超时兜底。
- stdout 上限 1 MiB；超过即视为错误。stderr 保留前 16 KiB 用于转发、日志文件与
  失败时的错误提示。
- QuickJS 源码上限 512 KiB；请求 JSON 上限 4 MiB；helper 内存上限 64 MiB、栈上限
  512 KiB；`panel.run` 输出上限 256 KiB / 流；`panel.readText` / `panel.readFile` /
  `panel.writeFile` 上限 256 KiB。

### 5.8 最小 JavaScript 示例

```js
const api = globalThis.panel;

console.log("loaded", api.extension, "for", api.language);

api.describe = (values, context) => ({
  pages: [
    {
      id: "main",
      title: { en: "JS Demo", "zh-Hans": "JS 演示" },
      sections: [
        {
          items: [
            {
              id: "count",
              type: "slider",
              title: { en: "Count", "zh-Hans": "计数" },
              min: 0,
              max: 10,
              step: 1,
              default: 0,
            },
            {
              id: "bump",
              type: "action",
              title: { en: "Bump", "zh-Hans": "增加" },
              handler: "bump",
            },
          ],
        },
      ],
    },
  ],
});

api.actions.bump = (values, context) => {
  const count = Math.min(10, Number(values.count ?? 0) + 1);
  api.storage.set("last", count);
  const zh = String(api.language).toLowerCase().startsWith("zh");
  return {
    ok: true,
    message: zh ? `计数现在是 ${count}` : `Count is now ${count}`,
    values: { count },
  };
};
```

完整可运行示例：[`examples/scripted-js/`](../examples/scripted-js/)，演示
`panel.log` / `console`、`panel.readText("note.txt")`、`panel.run("/bin/echo", ...)`
与 `bump` / `reset` / `echo` handler；[`examples/eq-presets/`](../examples/eq-presets/)
演示 10 点 `curve`、10 行 `slider-list`、`text` 预设名、动作写回后的动态
`describe` 刷新与 `panel.storage` 持久化。两者都附带 `PKGBUILD` 与 `debian/` 打包
配方。

## 6. 控件值持久化

- 面板只保存用户改过的 toggle / choice / slider / curve / slider-list / text 值，
  写入 `$XDG_CONFIG_HOME/denial-panel/values.json`（临时文件 + 原子重命名，权限
  0600）。curve 存数字数组，slider-list 存行 id 到数字的对象，text 存字符串；
  text 在回车或失焦提交时保存。
- 按 `扩展 id → item id` 索引；升级、重装扩展不会丢失用户值；卸载扩展后值仍保留。
- 未改动的项始终取 manifest（或动态 `describe` 页面）中的 `default`。存储值若已
  不符合当前控件类型 / 范围（例如选项被删掉），回退到默认值。
- `info` 与 `action` 没有可保存的值；脚本 `action` 返回的 `values` 更新会先校验再
  写入。
- 损坏或超大的 `values.json` 会被报告并暂时按默认值处理，在用户下次保存时覆盖。

## 7. 打包与安装

扩展只能通过发行版包管理器安装、升级和卸载。面板**不提供**内置安装器、
文件选择对话框或 `--install` / `--remove` 命令，也不解析 `.deb` / `.pkg.tar.zst`。

把扩展文件安装到系统目录：

```text
/usr/share/denial-panel/extensions/<extension-id>/
  extension.json
  main.js                # 可选 QuickJS 脚本
  其它随包资源           # 可选
```

面板通过 `$XDG_DATA_DIRS` 发现它；安装或升级后重启已打开的面板即可看到新页面。
包名、版本、依赖与文件权限由 PKGBUILD / `debian/control` 决定；扩展包通常依赖
`denial-panel`；QuickJS 扩展不需要自带 helper，它由 `denial-panel` 包提供。

Arch / pacman 示例（`PKGBUILD`）：

```sh
pkgname=denial-panel-demo
pkgver=1.0.0
pkgrel=1
pkgdesc="Demo extension for Denial Panel"
arch=('any')
license=('GPL-3.0-or-later')
depends=('denial-panel')
source=("extension.json")
sha256sums=('SKIP')

package() {
    install -Dm644 "$srcdir/extension.json" \
        "$pkgdir/usr/share/denial-panel/extensions/org.example.demo/extension.json"
}
```

Debian / Ubuntu 示例（`debian/control` 与 `debian/install`）：

```text
Source: denial-panel-demo
Section: utils
Priority: optional
Maintainer: Example Maintainer <example@example.org>
Build-Depends: debhelper-compat (= 13)
Standards-Version: 4.6.2

Package: denial-panel-demo
Architecture: all
Depends: denial-panel
Description: Demo extension for Denial Panel
 A declarative Denial Panel extension.
```

```text
extension.json usr/share/denial-panel/extensions/org.example.demo
```

从示例目录运行：

```sh
# Arch / pacman
makepkg -si

# Debian / apt
dpkg-buildpackage -us -uc -b
sudo apt install ../denial-panel-demo_1.0.0_all.deb
```

完整可复制的配方见 [`examples/hello/`](../examples/hello/) 与
[`examples/scripted-js/`](../examples/scripted-js/)；面板自身打包说明见
[`../packaging/README.md`](../packaging/README.md)。

## 8. 安全模型与限制

- 扩展是不可信输入：manifest 在显示前完整校验（大小、数量、id、文本、数值、
  路径、占位符、脚本入口），超限或非法字段直接拒绝该扩展。
- 面板进程不加载原生代码、不内嵌解释器；`command` 与脚本都以独立进程运行，
  不经过 shell。
- 脚本以当前用户权限运行，**不是降权沙箱**。QuickJS helper 的内存 / 栈 / 时间
  限制、无 Node API、显式宿主 API 与进程组隔离用于限制崩溃与失控行为，但没有
  seccomp / Landlock / 用户命名空间隔离；`panel.run` 可以显式启动绝对路径程序。
  安装不可信扩展包等同于允许其以当前用户身份运行程序。
- 面板不会提权；动作与脚本都没有 root 权限。需要特权时由扩展调用系统已有的
  polkit / D-Bus 服务，不要尝试在扩展里自己提权。
- 面板不支持任意自定义控件或原生页面；视觉与布局统一由面板用
  `denial-look-gpui` 绘制。脚本可以决定页面内容、动态 `info`、选项 / 滑块范围、
  动作与状态文字，并写回控件值。
- 动态页面只支持同步 `describe` / `action`，不支持流式进度或跨调用内存状态；
  动作执行期间不能并行执行第二个动作。

## 9. 调试与常见问题

- 从终端启动面板查看 stderr 日志；manifest 错误和脚本失败也会显示在首页警告区。
- 用 `--page <extension-id>/<page-id>` 直接打开页面（例如
  `--page org.example.demo/main`）。
- 用 `--set` 临时覆盖面板配置，例如
  `--set scripts.timeout_seconds=15 --set actions.timeout_seconds=120`；环境变量
  `DENIAL_PANEL_SCRIPTS_TIMEOUT_SECONDS` / `DENIAL_PANEL_ACTIONS_TIMEOUT_SECONDS`
  也可用。可用字段见 [`../config.schema.json`](../config.schema.json)。
- 手动测试 QuickJS helper：把请求 JSON（包含 `source`、`paths`、`state_file` 等字段）
  写到文件后运行 helper，确认 stdout 只有一个 JSON 对象、日志都写 stderr；例如
  `/usr/libexec/denial-panel/denial-panel-js < request.json`。
- 扩展脚本日志写入
  `$XDG_STATE_HOME/denial-panel/extensions/<extension-id>/script.log`，同时转发到
  面板 stderr。
- 找不到 QuickJS helper 时，设置
  `DENIAL_PANEL_JS_HELPER=/绝对路径/denial-panel-js`；相对路径或不存在会报错。
- 常见解析错误：
  - `program ... must be an absolute path`：`command.program` 必须是绝对路径且不含
    `.` / `..`；
  - `action must have either command or handler, not both`：二选一；
  - `uses a script handler but the extension has no script`：加了 `handler` 但顶层
    没有 `script`；
  - `dynamic requires a script`：写了 `dynamic: true` 但没有 `script`；
  - `pages is required unless the extension has a dynamic script`：静态扩展必须有
    `pages`；
  - `unknown script field "program"` / `unknown script engine "duktape" (expected quickjs)`：
    `script` 只接受 `engine: "quickjs"` 与 `entry`，不再支持 `program` / `args`；
  - `... must be a string or an object mapping language tags to strings`：本地化
    字段格式不对；
  - `describe response pages: ...`：脚本返回的页面结构 / 数值 / 数量超限；
  - `script wrote more than 1024 KiB to stdout`：脚本往 stdout 打印了非协议内容
    或输出过大。
- 动态脚本失败时保留上一次成功的页面，所以界面可能仍显示旧页面；看首页警告区
  或终端日志确认失败原因。
- 面板不提供扩展自己的配置页；扩展设置项直接作为页面控件声明，或由脚本读写
  自己的数据。面板自身配置不属于扩展。

## 10. 参考

- [`extension.schema.json`](../extension.schema.json)：manifest 完整 schema
- [`examples/README.md`](../examples/README.md)：可运行示例与本地试用命令
- [`examples/hello/`](../examples/hello/)：声明式扩展示例
- [`examples/scripted-js/`](../examples/scripted-js/)：QuickJS helper 示例
- [`../README.md`](../README.md)：面板功能、配置与打包说明
- [`../../../docs/decisions/0010-extensible-panel.md`](../../../docs/decisions/0010-extensible-panel.md)、
  [`0011-panel-quickjs-helper.md`](../../../docs/decisions/0011-panel-quickjs-helper.md)、
  [`0012-panel-package-manager-only.md`](../../../docs/decisions/0012-panel-package-manager-only.md)、
  [`0013-panel-i18n-and-control-motion.md`](../../../docs/decisions/0013-panel-i18n-and-control-motion.md)、
  [`0014-panel-quickjs-only-scripts.md`](../../../docs/decisions/0014-panel-quickjs-only-scripts.md)：
  扩展边界、脚本协议、包管理器安装、本地化与 QuickJS-only 决策
