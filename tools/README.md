# tools/

仓库级脚本与工具。要求：

- 脚本必须可重复运行、默认安全（不写用户真实配置 / 状态目录、不重启会话 /
  greetd）。
- 每个脚本在文件头注释说明用途、用法与依赖；优先用 Python 3 / Shell，不自带
  庞大的运行时。
- 计划中的脚本：
  - `new-app`：按标准结构创建会话组件或 greeter 骨架（含 schema、README、
    packaging 模板）
  - `check`：格式、clippy、测试、schema 校验、依赖登记检查
  - `package`：构建 release 二进制并生成发行版包

当前已落地：

- [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD)：Arch Linux 拆分包配方，
  由 `.github/workflows/pacman-repo.yml` 用于构建 `x86_64` / `aarch64` 包并发布
  pacman 软件源；说明见 [`packaging/README.md`](packaging/README.md)。

脚本改动同样需要测试；`tools/check` 本身应能在干净 checkout 上运行。
