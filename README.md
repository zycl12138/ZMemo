# ZMemo

极简、高颜值、极致低内存与低 CPU 占用的跨平台桌面磁吸备忘录（macOS 12+ & Windows 10+）。

## 核心特性

- **贴边磁吸抽屉 + 撕出桌面便签（形态 C）**：主窗口平时缩成 4~6px 屏幕边缘微光细条，鼠标悬停滑出，单条或单组可随时“撕出”钉在桌面并双向实时同步。
- **双系统原生质感**：macOS 采用原生 `NSVisualEffectView` 毛玻璃 + `NSPanel` 全屏浮窗 + 菜单栏联动；Windows 11 采用原生 `Mica` 云母，Windows 10 自动降级原生 `Acrylic` 亚克力并优化拖拽流畅度。
- **9 套内置精品皮肤 + 自定义贴纸**：含 2 套双系统原生风、4 套原创矢量可爱卡通风（奶油线条小狗、草莓奶昔手账、元气像素宠物机、云朵奶猫绘本）、3 套酷炫氛围风（液态极光玻璃、牛皮纸、赛博暗夜终端）。
- **离线优先，预留同步口子**：本地 SQLite（WAL 模式）存储，所有核心数据表自带 ULID、软删除墓碑、版本号、毫秒级时间戳与设备 ID，并预留 `SyncProvider` 扩展接口。

## 架构文档

详见 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)。

## 下载与更新

安装包与更新日志发布在 [GitHub Releases](https://github.com/zycl12138/ZMemo/releases)，支持应用内自动检查更新。

## 开源协议

本项目基于 [MIT License](./LICENSE) 开源。

