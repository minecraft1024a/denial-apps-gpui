# 0011. JavaScript 脚本提供者使用独立 QuickJS helper 进程

- 状态：已被 0014 部分取代（删除外部解释器形式并扩展 QuickJS 宿主 API / 日志）
- 日期：2026-12-31
- 相关：[ADR-0010](0010-extensible-panel.md)、
  [ADR-0014](0014-panel-quickjs-only-scripts.md)、
  [`apps/panel/README.md`](../../apps/panel/README.md)、[`docs/reuse.md`](../reuse.md)

## 背景

ADR-0010 让 `denial-panel` 的扩展可以用外部脚本提供者（解释器绝对路径 +
参数数组，JSON over stdin/stdout）提供动态页面与动作逻辑，并明确面板不内嵌脚本
运行时、不把扩展代码加载进面板进程。实际编写 JavaScript 扩展时，如果要求用户
额外安装 Node.js / Deno 等运行时，会引入很重的依赖，也容易把 Node 的隐式文件、
进程与网络能力暴露给扩展。

需要在不改变 ADR-0010 安全边界的前提下支持 JavaScript：

- 脚本逻辑必须继续在独立进程中运行，面板通过 JSON 协议、进程组超时和输出上限
  隔离它，不能把 JS 引擎链接进 `denial-panel` 进程。
- 需要一个小型、可静态编译进 helper 的 JS 引擎，带内存 / 栈 / 执行时间限制，
  默认没有 Node API、模块加载器、网络或隐式文件系统访问。
- 宿主能力必须显式、有限且可审计，不能提供“任意文件 / 任意进程”的隐式全局。

## 选项

1. **在面板进程内嵌 QuickJS / rquickjs**：依赖最少、调用直接；但会把 C 引擎和
   JS 执行放进面板进程，脚本崩溃或内存耗尽可能影响面板，违背“单进程 Rust + GPUI
   且脚本逻辑隔离”的既有边界；不选。
2. **要求系统安装 Node.js / Deno / Bun**：实现简单、生态完整；但依赖庞大，且默认
   暴露 Node 标准库与网络能力，不适合作为设置面板扩展的默认运行时；不选。
3. **独立的 `denial-panel-js` helper 进程 + QuickJS（`rquickjs`）+ 显式宿主 API**：
   面板继续只认识 ADR-0010 的外部进程 JSON 协议；helper 是随面板分发的独立二进制，
   内置 QuickJS，配置内存 / 栈 / 时间限制，只暴露小型 `panel` API；满足隔离与
   低依赖，选此方案。
4. **其他 JS 引擎 / 解释器**：
   - Boa：纯 Rust，但依赖数量多、默认体积与能力偏大，且没有直接的内存上限接口；
   - Rhai：小而安全，但不是 JavaScript；
   - mlua：Lua，不是 JavaScript；
   - Duktape 绑定维护不足；
   - V8 / wasm 运行时体积和依赖过重。
   均不选。

## 决定

- **Manifest 形式**：`script` 支持两种互斥写法：
  - 外部解释器：`{ "program": "/usr/bin/python3", "args": [...] }`（沿用 ADR-0010）；
  - QuickJS：`{ "engine": "quickjs", "entry": "main.js" }`。`entry` 必须是相对
    扩展目录的路径，不能是绝对路径或含 `.` / `..` / 空路径段；面板读取时要求它是
    扩展目录内的普通 UTF-8 文件，最大 512 KiB，并拒绝逃逸扩展目录的符号链接。
- **进程边界不变**：面板把 `source` 与 `timeout_ms` 加入协议 v1 请求，启动独立的
  `denial-panel-js` 子进程（独立进程组），继续写一个 JSON 请求、读一个上限 1 MiB
  的 JSON 响应、stderr 保留 16 KiB、超时后 `kill(-pgid, SIGKILL)`。面板二进制
  不链接 `rquickjs` / QuickJS；QuickJS 只在 helper 中运行。helper 自己按
  `timeout_ms` 设置中断截止时间并清理它启动的子进程；面板额外等待 500 ms 后以进程组
  超时兜底。
- **Helper 运行模型**：`apps/panel/src/bin/denial-panel-js/` 使用 `rquickjs 0.15.0`
  （MIT，编译 QuickJS-NG C 源码，Linux 使用预生成绑定，无需网络或 bindgen）。
  每个请求创建全新的 `Runtime` / `Context`；设置 64 MiB 内存上限、512 KiB 栈上限、
  GC 阈值与 interrupt handler；不配置模块加载器，不提供 Node.js 全局、网络、
  计时器或隐式文件系统访问。
- **显式宿主 API**：JavaScript 只能通过全局 `panel` 对象访问宿主：
  - `panel.extension`、`panel.extensionDir`：只读字符串；
  - `panel.describe(values, context)`：脚本定义，返回 `{ pages: [...] }`；
  - `panel.actions.<handler>(values, context)`：动作处理函数；
  - `panel.log(...args)`：写 stderr（单次 4 KiB，面板仅保留前 16 KiB）；
  - `panel.readText(relativePath)`：只读取扩展目录内规范化后仍在目录内的 UTF-8
    文本文件（相对路径、拒绝 `.` / `..` / 绝对路径 / 逃逸符号链接，最大 256 KiB）；
  - `panel.run(program, args?)`：直接执行绝对路径程序（无 shell、不含 `.` / `..` /
    控制字符），最多 64 个参数、每个 4 KiB；stdin 关闭，stdout / stderr 各 256 KiB
    上限，受剩余脚本超时约束；返回 `{ success, code, stdout, stderr }`。helper 用
    独立进程组运行该程序，超时或输出超限时杀掉整个子进程组；设置
    `PR_SET_PDEATHSIG` 以防 helper 被兜底杀掉后直接子进程残留。
  - 所有宿主调用失败都转成 JS 异常，最终由 helper 映射为 `{"error": "..."}`；
    处理函数必须同步返回可 JSON 序列化对象。
- **安全边界说明**：helper 与外部脚本提供者一样以当前用户权限运行，不是降权沙箱；
  `panel.run` 显式提供执行能力，`panel.readText` 限制在扩展目录内。没有 seccomp /
  Landlock / 用户命名空间隔离，安装不可信扩展包仍等同于允许其以当前用户身份运行
  程序。QuickJS 内存 / 栈 / 时间限制、无 Node API 和进程组隔离用于限制崩溃与失控
  行为，而不是防御恶意本地代码。
- **分发与查找**：`denial-panel-js` 由面板发行版包随 `denial-panel` 一起安装，
  推荐路径 `/usr/libexec/denial-panel/denial-panel-js`；也支持放在 `denial-panel`
  同目录、上级目录、`/usr/lib/denial-panel/`、`/usr/bin/`。`DENIAL_PANEL_JS_HELPER`
  可指定绝对路径（测试 / 打包覆盖），相对路径直接报错。扩展包只需依赖
  `denial-panel`，不需要自己打包 helper。

## 影响

- 目录：新增 `apps/panel/src/bin/denial-panel-js/`、`apps/panel/tests/quickjs.rs`、
  `apps/panel/examples/scripted-js/`；更新 `extension.schema.json`、manifest /
  script / helper 查找逻辑与 README。
- 依赖：workspace 新增 `rquickjs = "=0.15.0"`（含 `rquickjs-core` /
  `rquickjs-sys` 传递依赖，MIT），仅由 `denial-panel-js` 使用；已登记到
  `docs/reuse.md` 第 13 节，`Cargo.lock` 锁定版本。
- 测试：helper 单元测试覆盖 describe / action、宿主 API、目录逃逸、相对路径 /
  非法参数、超时中断、子进程组超时、内存上限、非法请求；集成测试用真实
  `denial-panel-js` 运行 `examples/scripted-js/` 并验证死循环超时与 helper 查找。
- 已知限制：QuickJS 处理函数同步、不支持 Promise / 模块；每次请求重新创建
  runtime，无跨调用内存状态；QuickJS 引擎本身的 C 代码攻击面仍存在（只在 helper
  进程中）；没有操作系统级沙箱；未做视觉与真实桌面端到端验证。
