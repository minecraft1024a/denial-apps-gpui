# denial-greeter-oobe-protocol

`denial-oobe`（以 `greeter` 用户运行的首次启动向导）与
`denial-oobe-service`（root 系统服务）之间的契约：D-Bus 名字与对象路径、状态词、
输入校验规则。它不依赖任何第三方 crate，也不接触系统；两边共用同一份定义，
状态词和校验不会各自漂移。

## 内容

- 常量：`NAME`（`org.denialwm.Oobe1`）、`PATH`（`/org/denialwm/Oobe1`）、
  `INTERFACE`。
- `said` 模块：状态词 `ok` / `taken` / `unavailable` / `checking` /
  `up-to-date` / `finished` / `offline` / `failed`，以及
  `progress <done> <total>`、`output <line>` 与 `failed <why>` 的构造和解析。
- `terminal_line`：把包管理器输出的一行去掉 ANSI 转义与控制字符、裁剪尾部空白，
  并按字符数截断。
- 输入校验（OOBE 先检查并显示原因，服务端再检查一次）：
  - `check_name` / `NameFault`：与 `useradd` 和 shadow-utils `NAME_REGEX` 一致
    （小写字母开头、最多 32 字符、只含小写字母 / 数字 / `_` / `-`、不以 `-` / `_`
    结尾）；
  - `check_real_name`：GECOS 显示名，最多 128 字节、无控制字符；
  - `check_password`：非空、最多 1024 字节、不含换行；
  - `check_group`：组名 1–32 字符，字母 / 数字 / `_` / `-`，不以 `-` 开头；
  - `check_locale`：ASCII 字母 / 数字 / `_ - . @`，不以 `-` 开头；
  - `check_timezone`：ASCII 字母 / 数字 / `/ _ - + .`，相对路径与 `.` / `..`
    段被拒绝，服务还会确认它存在于 `/usr/share/zoneinfo` 下。

## 测试

```sh
cargo test -p denial-greeter-oobe-protocol
```

单元测试覆盖名字、密码、组、locale、时区规则、状态词往返解析与输出行清理。
