# tools/packaging/

Arch Linux 打包配方与 GitHub Actions 的 pacman 软件源发布流程。

- [`arch/PKGBUILD`](arch/PKGBUILD)：拆分包配方，构建
  `denial-panel`（含 `denial-panel-js` helper、desktop、metainfo、图标）、
  `denial-oobe` 与 `denial-oobe-service`（systemd unit、D-Bus 激活与总线策略）。
  配方直接构建当前 checkout，不拉取远程源码；版本号由 git 提交数与短 SHA 生成。
  两个架构共用同一个配方：`arch=('x86_64' 'aarch64')`。

## 本地构建

需要 Arch Linux、`base-devel`、`wayland`、`libxkbcommon`、`fontconfig`、
`libxcb`、`libxkbcommon-x11`、`vulkan-icd-loader`、`git`，以及 rustup 安装的
`1.98.0` 工具链（与 `rust-toolchain.toml` 一致）。因为 Rust 由 rustup 提供而不是
pacman 的 `rust` 包，本地验证时使用 `--nodeps` 跳过 makepkg 的依赖检查：

```sh
cd tools/packaging/arch
makepkg --nodeps
# 产物：denial-panel-*.pkg.tar.zst、denial-oobe-*.pkg.tar.zst、
#       denial-oobe-service-*.pkg.tar.zst
```

## GitHub Actions 与 pacman 软件源

[`.github/workflows/pacman-repo.yml`](../../.github/workflows/pacman-repo.yml) 在推送
`main`、Pull Request 与手动触发时构建两个架构：

| 架构 | Runner | 构建环境 |
| --- | --- | --- |
| `x86_64` | `ubuntu-24.04` | `archlinux:base-devel` 容器 |
| `aarch64` | `ubuntu-24.04-arm` | `menci/archlinuxarm:latest` 容器 |

非 PR 运行会用 `repo-add` 生成 `denial-apps-gpui.db` / `denial-apps-gpui.files`
数据库，把包和数据库上传到两个滚动更新的 GitHub Release：

- `pacman-x86_64`
- `pacman-aarch64`

每次发布都会重建对应 tag 的 release，只保留本次构建的三个包与数据库。Release
未签名，客户端在 `/etc/pacman.conf` 中添加：

```ini
[denial-apps-gpui]
SigLevel = Optional TrustAll
Server = https://github.com/minecraft1024a/denial-apps-gpui/releases/download/pacman-$arch
```

然后：

```sh
sudo pacman -Sy
sudo pacman -S denial-panel denial-oobe
```

`denial-oobe` 依赖 `denial-oobe-service`；`denial-panel` 的 QuickJS helper 安装在
`/usr/libexec/denial-panel/denial-panel-js`，由 `denial-panel` 自行查找。
