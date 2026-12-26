# tools/

仓库级脚本与工具。要求：

- 脚本必须可重复运行、默认安全（不写用户真实配置 / 状态目录、不重启会话）。
- 每个脚本在文件头注释说明用途、用法与依赖；优先用 Python 3 / Shell，不自带
  庞大的运行时。
- 计划中的脚本：
  - `new-app`：按标准结构创建应用骨架（含 schema、README、packaging 模板）
  - `check`：格式、静态检查、生成物未漂移、schema 校验、依赖登记检查
  - `gen`：从 `config.schema.json` 与 bridge schema 生成 Rust / Dart 代码
  - `package`：构建 release 二进制并生成发行版包
- 脚本改动同样需要测试；`tools/check` 本身应能在干净 checkout 上运行。
