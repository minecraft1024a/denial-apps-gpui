# 0014. 面板脚本提供者只保留 QuickJS，并扩展显式宿主 API 与日志

- 状态：已接受
- 日期：2026-12-31
- 相关：[ADR-0010](0010-extensible-panel.md)、
  [ADR-0011](0011-panel-quickjs-helper.md)、
  [ADR-0012](0012-panel-package-manager-only.md)、
  [ADR-0013](0013-panel-i18n-and-control-motion.md)、
  [`apps/panel/README.md`](../../apps/panel/README.md)、
  [`apps/panel/docs/plugins.md`](../../apps/panel/docs/plugins.md)

## 背景

ADR-0010 允许扩展声明任意外部解释器（`script { program, args }`），ADR-0011 又加入
独立的 `denial-panel-js` QuickJS helper。两套脚本提供者并存导致 manifest、协议、
文档与测试都要维护两条路径，外部解释器还要求用户额外安装 Python / Node / shell
等运行时，能力与权限边界也不一致。

同时，实际编写 QuickJS 扩展时缺少常用但可审计的宿主能力：向子进程传 stdin /
工作目录 / 环境变量 / 较短超时、保存少量扩展私有状态、读取环境变量与 XDG 路径、
读写当前用户可访问的文本文件，以及统一转发和保存脚本日志。日志此前只在失败时
截断显示在错误里，成功调用时看不到。

## 选项

1. **保留外部解释器与 QuickJS 双路径，只补 API**：兼容已有扩展，但继续要求
   维护两套 manifest / 协议与文档，外部解释器仍带来额外运行时依赖；不选。
2. **彻底删除外部解释器，只留 QuickJS，并补齐显式宿主 API 与日志**：manifest
   只有一个明确形式 `{ "engine": "quickjs", "entry": "main.js" }`；面板仍只通过
   独立 helper 进程执行脚本，所有新能力都作为 `panel` 上的显式函数提供，有硬上限
   与错误处理；选此方案。
3. **允许脚本自带原生扩展 / 在面板内执行 JS**：能力更强但破坏进程隔离与“面板不
   加载原生代码”的边界；不选。

## 决定

采用方案 2：

- **脚本提供者只剩 QuickJS**：删除 `script { program, args }` 与解释器占位符展开；
  `script` 只接受 `{ "engine": "quickjs", "entry": "<relative .js>" }`，未知字段
  （包括 `program` / `args`）直接拒绝。`action.command` 仍直接执行绝对路径程序，
  不经过 shell，保持不变。`examples/scripted/` 删除，只保留 `examples/scripted-js/`。
- **协议不变但补字段**：面板仍向 `denial-panel-js` 写一个 JSON 请求、读一个 JSON
  响应，进程组超时与输出上限不变；请求必带 `source`、`timeout_ms`、`paths`
  （`home` / `data` / `config` / `state` / `cache`）与 `state_file`。
- **`panel.run(program, args?, options?)` 选项**：新增 `input`（≤ 1 MiB UTF-8）、
  `cwd`（绝对路径，不含 `.` / `..` / 控制字符）、`env`（≤ 64 项，合并到继承环境，
  键 ≤ 256 字节、值 ≤ 4096 字节）、`timeoutMs`（1–120000，且不超过剩余脚本超时）。
  stdout / stderr 各 256 KiB 上限；超时或输出超限杀掉子进程组；仍无 shell。
- **`panel.storage`**：`get` / `set` / `delete` / `keys`，数据保存在
  `$XDG_STATE_HOME/denial-panel/extensions/<id>/state.json`（`schema_version: 1`，
  原子写入、0600），最多 256 KiB / 256 个 key / key 128 字节，JSON 值；与控件值
  `values.json` 分开。
- **只读环境与路径**：`panel.getenv(name)` 返回字符串或 `null`；`panel.paths` 是
  面板解析的只读 `{ home, data, config, state, cache }` 对象。
- **文件 API**：`panel.readText(relative)` 仍只读扩展目录内的文本文件（最大
  256 KiB）。新增 `panel.readFile(absolute)` 与 `panel.writeFile(absolute, text)`，
  只处理 UTF-8 普通文件，最大 256 KiB，拒绝 `.` / `..` / 控制字符；写入使用同目录
  临时文件 + 原子重命名，新文件 0600，已有文件保留权限，不创建父目录，拒绝符号
  链接 / 目录目标。
- **日志**：`panel.log(...args)` 与 `console.log/warn/error`（以及 `info` / `debug`）
  写入 helper stderr，单条 4 KiB、单次请求保留前 16 KiB。面板始终把 stderr 转发到
  自身 stderr（带扩展 id 与 `op` 前缀），并追加到
  `$XDG_STATE_HOME/denial-panel/extensions/<id>/script.log`（0600，达到 256 KiB 后
  轮转为 `script.log.1`）；失败时 stderr 仍附在错误提示里。不增加内置日志查看页。
- **限制不变**：QuickJS 每请求新 runtime / context，内存 64 MiB、栈 512 KiB、时间
  由 interrupt handler 截止；无 Node API、模块加载器、网络或定时器；处理函数必须
  同步；所有宿主能力以当前用户权限运行，不提权，不提供 `sudo` / root API。

## 影响

- 代码：`apps/panel/src/platform/manifest.rs` 只解析 QuickJS 形式；`command.rs`
  删除解释器占位符展开；`script.rs` 统一走 QuickJS helper、转发并落盘 stderr；
  `paths.rs` 新增 state / cache / home 与扩展 state / log 路径；
  `src/bin/denial-panel-js/engine.rs` 实现全部新宿主 API、限制与单元测试。
- Schema / 文档：`extension.schema.json` 的 `script` 改为单一 QuickJS 对象；
  `config.schema.json`、`apps/panel/README.md`、`apps/panel/docs/plugins.md`、
  `examples/README.md`、`packaging/`、根 `README.md`、`docs/reuse.md` 与 ADR 索引
  同步更新；ADR-0010 / 0011 标注被本 ADR 部分取代。
- 测试：helper 单元测试覆盖 storage、文件 API、getenv、paths、console、`panel.run`
  选项、超时与内存限制；集成测试用真实 `denial-panel-js` 运行 `scripted-js` 示例
  并验证 `script.log` 写入。
- 兼容性：旧的 `script { program, args }` 扩展不再加载，需要改写为 QuickJS；
  声明式 `pages` / `action.command` 扩展不受影响。
- 已知限制：仍无 seccomp / Landlock 等 OS 级沙箱；`panel.readFile` /
  `panel.writeFile` / `panel.run` 能访问当前用户本来就能访问的资源，安装不可信扩展
  仍等同于允许其以当前用户身份运行程序。未做视觉验证。
