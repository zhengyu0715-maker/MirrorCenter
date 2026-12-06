# MirrorCenter — 投屏启动器

MirrorCenter 是一个 Windows 投屏**启动器**：它自动识别用 USB 线连接的手机（安卓 / 鸿蒙 / iPhone），点一下就拉起对应的投屏工具。它本身不做投屏画面和控制，投屏由三个成熟工具负责：

| 设备 | 投屏工具 |
|---|---|
| 安卓 | [scrcpy](https://github.com/Genymobile/scrcpy) |
| 鸿蒙 NEXT | [hnscrcpy](https://github.com/taxiao213/hnscrcpy) |
| iPhone | [iPhone Link](https://github.com/kelvindaniyar/iphone-link) |

技术栈：Rust + Slint 原生界面，**不需要 WebView2**，离线电脑也能跑。

## 文件夹布局（一个文件夹 = 完整离线包）

```
MirrorCenter/
├── MirrorCenter.exe          ← 本启动器
├── mirrorcenter.toml         ← 设置（自动生成，拷走不丢）
├── scrcpy/                   ← scrcpy 便携包（含 scrcpy.exe、adb.exe）
├── hnscrcpy/                 ← hnscrcpy 安装包（hnscrcpy-*-setup.exe）
├── iPhoneLink/               ← iPhone Link 安装包（iPhone-Link-*-Setup.exe）
├── ddi/                      ← 苹果 DDI 文件（5 个）
├── drivers/                  ← （可选）苹果驱动 .inf 文件
└── codecs/                   ← （可选）HEVC 解码器 .appx 文件
```

启动器会自动在同目录子文件夹和系统安装位置查找工具；找不到时可在「设置」页手动指定路径。

> 本仓库只包含启动器源码，不包含 scrcpy / hnscrcpy / iPhone Link / DDI 等第三方组件，请从各自官方发布页下载后按上表摆放。

## 使用方法

1. **设备页**：USB 线连接手机，列表自动刷新（也可点「刷新设备」）。点设备卡片上的「投屏」即可启动对应工具。安卓未授权时请在手机上点「允许 USB 调试」。
2. **组件页**：查看每个组件是否就绪。hnscrcpy / iPhone Link 未安装时点「安装」（静默安装，弹一次管理员确认）；苹果驱动和 HEVC 解码器缺失时点「一键安装苹果驱动与解码器」；DDI 文件就绪后点「部署 DDI」。
3. **设置页**：手动指定各工具路径，保存到 `mirrorcenter.toml`。

安卓投屏关闭时不会断开 adb 连接（启动器给 scrcpy 指定了 adb 路径）。

## 离线电脑使用说明

1. 在有网电脑上把上表文件夹组装齐，用 U 盘拷到离线电脑。
2. 打开 MirrorCenter，「组件」页点一次「一键安装苹果驱动与解码器」（弹一次管理员确认），再点「部署 DDI」。
3. 插手机，在「设备」页点「投屏」。

## iPhone 两阶段说明（重要）

iPhone 的开发者磁盘镜像（DDI）签名必须联网向苹果服务器申请，**无法离线生成**，所以分两步：

1. **有网电脑先连一次**：iPhone 打开开发者模式（设置 → 隐私与安全性 → 开发者模式，需重启两次），用 iPhone Link 在有网电脑上投屏一次，DDI 会装入手机。
2. **之后离线电脑可用**：只要 iPhone 不重启，DDI 一直有效，离线电脑可直接投屏。**iPhone 一旦重启（或没电关机），DDI 失效**，需回有网电脑重做第 1 步。

DDI 文件（`BuildManifest.plist`、`Image.dmg`、`Image.dmg.cryptex_info`、`Image.dmg.root_hash`、`Image.dmg.trustcache`）可从 [doronz88/DeveloperDiskImage](https://github.com/doronz88/DeveloperDiskImage) 获取，放到 `ddi/` 文件夹后点「部署 DDI」。

## 组件下载地址

- scrcpy：https://github.com/Genymobile/scrcpy/releases （Windows 压缩包，解压到 `scrcpy/`）
- hnscrcpy：https://github.com/taxiao213/hnscrcpy/releases （Windows 安装包，放到 `hnscrcpy/`；其自带 hdc 和 hosScrcpy JAR）
- iPhone Link：https://github.com/kelvindaniyar/iphone-link/releases （Setup.exe，放到 `iPhoneLink/`；自带苹果驱动和 HEVC 解码器）

## 构建

GitHub Actions 自动构建 Windows 便携版（`windows-latest`，`cargo build --release`），产物为 `MirrorCenter-windows-x64.zip`。本地构建：安装 Rust 后 `cargo build --release`。

## 已知限制

- 只支持有线 USB，不支持无线投屏。
- iPhone 设备名通过系统 PnP 设备列表识别，可能显示为驱动名。
- 静默安装参数按常见安装器（Inno Setup / WiX）尝试，失败时自动打开安装界面手动完成。
