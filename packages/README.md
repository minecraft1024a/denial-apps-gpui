# packages/

共享 Dart / Flutter package，命名 `denial_app_<topic>`，供 `apps/*/flutter` 复用。

规则：

- 不得依赖任何具体应用；只依赖 Flutter SDK、固定版本的 Denial SDK 与通用包。
- 每个 package 有 `README.md`、`pubspec.yaml`、`analysis_options.yaml` 与测试。
- 版本号用 `0.0.0`；应用通过 path 依赖引用。
- 颜色、圆角、动效、材料必须来自 `denial_flutter_sdk`，不得在此另立一套。

计划中的共享能力（按需建立）：

- `denial_app_config_ui`：按 `config.schema.json` 生成设置界面
- `denial_app_theme`：把 Denial 设置快照转换为 `ShellThemeData` 与
  `DenialApplicationTheme`
- `denial_app_bridge`：bridge 客户端与生成代码运行时
