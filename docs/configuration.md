# 配置与自定义

目标是“高度可配置、高度自定义，但不混乱”：每个应用只有一份配置 schema、一套
XDG 路径、一套优先级规则；所有用户可见的可调项都能在设置界面找到，并自动写入文档。

## 1. 什么配置放哪里

| 内容 | 归属 | 位置 |
| --- | --- | --- |
| 明暗、强调色、玻璃透明度、圆角、字体、界面缩放、语言、动画减弱、输入法布局 | **Denial 设置**（只读） | `$XDG_RUNTIME_DIR/denial/settings.json` / Settings portal |
| 应用行为与偏好（默认视图、布局密度、功能开关、快捷键覆盖、外部工具路径等） | 应用配置 | `$XDG_CONFIG_HOME/denial-<app>/config.toml` |
| 窗口尺寸 / 位置、最近文件、会话恢复、滚动位置 | 应用状态 | `$XDG_STATE_HOME/denial-<app>/` |
| 缩略图、索引、可重建数据 | 应用缓存 | `$XDG_CACHE_HOME/denial-<app>/` |
| 锁、socket、PID | 运行期文件 | `$XDG_RUNTIME_DIR/denial-<app>/`（0700） |

规则：

- Denial 已有的设置**不得**复制成应用配置项；应用实时读取并响应变化。
- 状态与缓存不得写进配置；配置只保存用户的显式选择。
- `XDG_*` 未设置时按 XDG Base Directory 规范回退（如 `$HOME/.config`、
  `$HOME/.local/state`、`$HOME/.cache`）。

## 2. Schema 是唯一事实来源

每个应用在 `apps/<app>/config.schema.json` 定义配置。它是 JSON Schema
（draft 2020-12 子集）加 `x-` 扩展，工具据此生成：

- Rust：`apps/<app>/rust/src/config/generated.rs`（带 serde 的结构、默认值、校验）
- Dart：`apps/<app>/flutter/lib/config/generated.dart`（不可变模型、默认值）
- 设置界面：由共享包 `denial_app_config_ui`（计划中）按 schema 自动生成

在共享工具链落地前，第一个应用在自己的 `config/` 中按同一契约手写实现，并在
ADR 中记录生成方案。无论哪种方式，**运行时行为只能从 schema 声明的字段读取**，
不得存在隐藏配置或只在代码里出现的魔法开关。

### 2.1 字段约定

```json
{
  "schema_version": 1,
  "type": "object",
  "properties": {
    "editor": {
      "type": "object",
      "title": "编辑器",
      "properties": {
        "fontSize": {
          "type": "number",
          "title": "编辑器字号",
          "description": "相对 Denial 界面缩放的额外倍率。",
          "default": 1.0,
          "minimum": 0.75,
          "maximum": 3.0,
          "x-hot-reload": true,
          "x-widget": "slider"
        },
        "wordWrap": {
          "type": "boolean",
          "title": "自动换行",
          "default": true,
          "x-hot-reload": true
        },
        "theme": {
          "type": "string",
          "enum": ["system", "light", "dark"],
          "default": "system",
          "title": "明暗",
          "x-hot-reload": true
        }
      }
    },
    "shortcuts": {
      "type": "object",
      "title": "快捷键",
      "additionalProperties": { "type": "string" },
      "x-widget": "shortcuts",
      "x-hot-reload": true
    }
  }
}
```

必须遵守：

- 每个字段有 `type`、`title`（或 i18n key）、`description`、`default`；数值有
  `minimum` / `maximum`，枚举有完整 `enum`。
- 顶层必须有整数 `schema_version`，每次不兼容变更递增。
- 扩展键：
  - `x-hot-reload`（bool）：是否支持运行中应用；false 时 UI 显示“重启后生效”。
  - `x-widget`：自定义控件（`slider`、`shortcuts`、`path`、`color` 等）；未指定时
    由类型推断。
  - `x-advanced`（bool）：默认折叠到“高级”。
  - `x-unit`、`x-placeholder`、`x-secret`（secret 不落盘，改走 keyring / portal）。
  - `x-i18n`：标题 / 描述的本地化 key。
- 不允许 `any`、未约束的自由对象或没有默认值的必填项；不允许把 Denial 设置
  字段放进应用 schema。
- 数组值按“整体替换”处理；对象按 key 逐层合并（与 Denial 设置文档的合并规则
  一致）。

### 2.2 生成与校验

- 生成文件头写 `// GENERATED from config.schema.json — do not edit`，提交到仓库；
  `tools/check` 重新生成并检查无差异。
- CI / 检查必须验证：schema 合法、生成物最新、默认值能通过校验、每个字段都有
  文档描述。
- 运行时加载后再次校验（不能只信生成代码）。

## 3. 优先级

从低到高：

1. 内置默认值（schema 中的 `default`）
2. 系统配置：`$XDG_CONFIG_DIRS/denial-<app>/config.toml`（按 XDG 顺序，先找到的
   优先；通常 `/etc/xdg/denial-<app>/config.toml`）
3. 用户配置：`$XDG_CONFIG_HOME/denial-<app>/config.toml`
4. 环境变量：`DENIAL_<APP>_<PATH>`，路径用 `_` 连接、单词大写，例如
   `DENIAL_NOTES_EDITOR_FONTSIZE=1.4`；只接受与 schema 类型兼容的解析结果
5. CLI 参数：`--set editor.fontSize=1.4`、`--config <path>`（显式 `--config`
   替换用户配置路径，但不绕过 schema 校验）

规则：

- 对象逐层合并；标量与数组由高优先级整体替换。
- 非法值不生效，回退到下一层，并记录警告；设置界面显示哪一项被忽略。
- 命令行与环境变量只用于覆盖，不写回配置文件。
- `DENIAL_<APP>_*` 不用于保存密钥；密钥走 keyring / portal。

## 4. 文件格式与读写

- TOML；用户配置只保存与默认值不同的项（与 Denial 的 `settings.json` 习惯一致），
  保持文件小而可读。
- 写入使用保留注释与格式的 TOML 编辑（Rust 侧 `toml_edit`）；临时文件 + 原子
  重命名；文件权限 0600。
- 监听文件所在目录（兼容编辑器原子替换），防抖后重新加载。
- 未知键：保留在文件中、发出警告，不在重写时丢弃（前向兼容）。
- 配置损坏（TOML 解析失败）：保留原文件为 `config.toml.bak`，以默认值启动并在
  设置界面提示；不要静默覆盖用户文件。

## 5. 版本与迁移

- `schema_version` 从 1 开始，只增不减。
- 迁移是显式的纯函数链 `v1→v2→v3…`，每步有单元测试；在加载旧文件时自动运行，
  迁移前备份为 `config.toml.v<old>.bak`。
- 迁移不得静默丢弃用户数据：无法映射的字段保留到 `x-unknown` 或明确报告。
- 读取到比当前程序更新的 `schema_version`：拒绝写入，以只读模式加载可识别字段
  并提示用户升级应用。

## 6. 热重载

- 配置或 Denial 设置变化 → Rust 宿主重新校验、应用能热更新的部分 → 通过 bridge
  推送新快照（带 revision）→ Flutter 重建受影响的子树。
- `x-hot-reload: false` 的项保存后提示“重启后生效”，不在运行中假装生效。
- 不得为了热重载轮询文件；使用文件监听（inotify）并防抖。
- 热重载失败不能把应用留在半更新状态：先计算完整新快照，再原子切换。

## 7. 设置界面

- 由 schema 生成：分组来自 schema 的对象结构，标签 / 描述来自 `title` /
  `description` / i18n；自动提供搜索、恢复默认（单项与全部）、“高级”折叠、
  被忽略值的提示。
- 复杂控件（快捷键录制、路径选择、列表编辑）以 `x-widget` 注册，控件只负责
  编辑值，不绕过 schema 校验。
- 任何配置项都必须能在设置界面找到；不存在只能手改文件的隐藏项。反之，设置界面
  不提供 schema 之外的“影子设置”。
- 设置页的布局、颜色、材料遵循 Denial 主题与 `DenialApplicationFrame`；不自造
  一套设置窗口样式。
- 修改立即生效（除非标注需要重启）；写入失败要在设置页可见，而不是只写日志。

## 8. 快捷键与 action

- 每个可触发操作用稳定的 action ID 声明（`<app>.<area>.<action>`），带默认绑定、
  本地化名称与分组；Flutter 侧由 action 注册表生成 `Shortcuts` / `Actions`。
- 用户覆盖保存在 `[shortcuts]`，格式为 action ID → 按键组合；支持恢复默认；冲突
  时高亮并拒绝保存重复绑定。
- 禁止在 Widget 里散落 `LogicalKeyboardKey` 硬编码；禁止抓取窗口外的全局快捷键
  （需要全局快捷键时用桌面已有机制，不要自己 grab 键盘）。
- 触摸与鼠标操作必须覆盖同一批 action；快捷键只是加速方式。

## 9. 自定义与响应式布局

- **Denial 管外观**：颜色、强调色、明暗、玻璃、圆角、字体、缩放、reduced motion
  全部来自 Denial；应用不自建主题引擎。
- **应用管结构与密度**：schema 可提供布局密度（compact / comfortable）、默认
  视图、侧栏宽度、每行信息量、功能开关等；但不得覆盖 Denial 的无障碍与缩放。
- **断点**：使用 Denial 的窗口 / 屏幕尺寸与缩放计算 compact / regular / expanded，
  手机与桌面共用同一套 Widget，不按设备类型分叉两套 UI。
- **可扩展点**：如果应用允许用户自定义模板、外部工具或脚本，必须：
  - 在 schema 中声明类型与校验；
  - 不执行未经确认的任意 shell 字符串（参数数组，必要时走 portal / polkit）；
  - 在设置界面提供恢复默认与导入 / 导出（JSON，带 schema_version）。
- **无障碍**：所有自绘 / 自定义控件必须有语义标签、键盘可达、支持字体缩放与高
  对比；reduced motion 下关闭非必要动画。

## 10. 新配置项检查清单

- [ ] 这项是否其实是 Denial 设置？是 → 不加入应用配置
- [ ] 是否其实是状态或缓存？是 → 放对应 XDG 目录
- [ ] 已加入 `config.schema.json`：类型、默认值、范围、标题、描述、热重载标记
- [ ] 已重新生成 Rust / Dart 绑定（或按契约手写）并通过 `tools/check`
- [ ] 设置界面自动出现或已注册自定义控件
- [ ] 旧配置可迁移 / 保持兼容
- [ ] 应用 README 或生成文档已更新
