<div align="center">
  <img src="./src-tauri/icons/128x128@2x.png" width="96" height="96" alt="ZMemo Logo" />
  <h1>ZMemo</h1>
  <p><strong>极简、顺手、极致低占用的跨平台桌面磁吸备忘录 &amp; 桌宠伙伴</strong></p>
  <p>
    <a href="https://github.com/zycl12138/ZMemo/releases/latest">
      <img src="https://img.shields.io/github/v/release/zycl12138/ZMemo?style=flat-square&color=0A84FF&label=Release" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/Platform-macOS%2012%2B%20%7C%20Windows%2010%2B-4c566a?style=flat-square" alt="Platform" />
    <img src="https://img.shields.io/badge/Stack-Tauri%20v2%20%C2%B7%20Rust%20%C2%B7%20Svelte%205%20%C2%B7%20SQLite-2E9E5B?style=flat-square" alt="Tech Stack" />
    <a href="./LICENSE">
      <img src="https://img.shields.io/github/license/zycl12138/ZMemo?style=flat-square&color=F59E0B" alt="MIT License" />
    </a>
  </p>
  <p>
    <a href="https://github.com/zycl12138/ZMemo/releases/latest">下载最新版</a>
    ·
    <a href="./CHANGELOG.md">更新日志</a>
    ·
    <a href="./docs/ARCHITECTURE.md">架构设计</a>
    ·
    <a href="https://github.com/zycl12138/ZMemo/issues">问题反馈</a>
  </p>
</div>

<p align="center">
  <img src="./docs/images/preview.png" alt="ZMemo 界面与多皮肤预览" width="100%" />
</p>

---

## 核心特性

### 🧲 贴边磁吸抽屉 + 撕出桌面便签
- **不占桌面**：主窗口平时自动收成屏幕边缘的 6px 微光细条，鼠标贴边滑出或按 ``Alt+` `` 瞬间呼出，失焦自动收起；也可切换为自由浮窗模式。
- **随时撕出**：单条待办、整个分组清单或迷你速记栏都能一键「撕出」钉在桌面，与主抽屉双向实时同步，并支持每张便签独立更换皮肤和透明度。
- **置顶防误触穿透**：桌面便签、清单、速记栏与桌宠均支持点击穿透（`Alt+Shift+P` 全局一键切换），内容始终置顶对照，鼠标直接点穿操作背后窗口。

### 📅 极简记录、按天整理与提醒闭环
- **按天自动分组**：便签按录入日期自动归为「今天 / 昨天 / 具体日期」，跨天未完成事项继续留在列表并标出记录日期，不怕遗漏。
- **历史复盘**：归档视图支持按「今天 / 本周 / 近 7 天 / 近 30 天」快速回看完成记录，支持一键复制复盘内容和导出 Markdown / JSON。
- **定时提醒与隐私保护**：跨平台日期 + 时分提醒、到点前桌宠提前冒泡提醒（可调关闭 / 3 / 5 / 10 分钟），并支持开启「防录屏 / 共享屏幕隐藏」自动隐去内容。

### 🎨 9 套内置皮肤，原生与可爱自由切换
| 分类 | 内置皮肤 |
| --- | --- |
| **系统原生** | 苹果原生毛玻璃（`NSVisualEffectView` 深浅自适应）、微软原生流光（Win11 `Mica` / Win10 `Acrylic`） |
| **可爱卡通** | 奶油线条小狗、草莓奶昔手账、元气像素宠物机、云朵奶猫绘本 |
| **炫酷氛围** | 液态极光玻璃、牛皮纸极简便签、赛博暗夜终端 |

### 🐱 轻盈桌面伙伴与本地 AI Agent 联动
- **4 种桌面伙伴**：内置实拍真猫 **「小满」** 与手绘小狗、奶猫、像素伙伴，支持窗口内或全桌面自由活动，支持精准轮廓点穿、实时跟手撸猫、气泡自动防出屏避让与「下班啦 / 开工啦」打车收放。
- **轻养成与专注**：番茄专注可直接绑定具体待办，结束一键打勾；支持挂机探险、盲盒摆件，养成中心关闭即销毁 WebView 不占常驻内存。
- **多 AI Agent 状态联动**：可选纯内存本地 Hook，自动识别并一键接管 **Claude Code、Codex、Antigravity、Cursor、Gemini CLI、WorkBuddy** 的工作 / 待确认 / 报错状态，全部关闭时零监听零开销。

### ⚡ 极致低耗与离线优先
- **静置零开销**：严格禁止桌宠常驻动画与模糊滤镜，休眠与隐藏状态下保持 **0 定时器 / ~0% CPU**，CI 内置性能红线门禁防回归。
- **本地数据自主掌控**：全部数据存储在本地 SQLite（WAL 模式），无强制账号、无后台遥测，数据表内置 ULID、软删除墓碑与版本字段，预留 `SyncProvider` 扩展口子。
- **安全自动更新**：GitHub Releases 签名分发，内置国内加速镜像与多线路自动回退，也可切换直连或自定义镜像地址。

---

## 下载与安装

前往 **[GitHub Releases](https://github.com/zycl12138/ZMemo/releases/latest)** 下载对应平台安装包：

| 平台 | 推荐安装包 | 系统要求 |
| --- | --- | --- |
| **macOS (Apple Silicon)** | `ZMemo_*_aarch64.dmg` | macOS 12+ |
| **macOS (Intel)** | `ZMemo_*_x64.dmg` | macOS 12+ |
| **Windows (x64)** | `ZMemo_*_x64-setup.exe` 或 `.msi` | Windows 10 / 11（需 WebView2） |

> **macOS 首次打开提示「已损坏 / 无法验证开发者」？**
> 开源版安装包目前未经过 Apple 付费公证，拖入「应用程序」后在终端执行一次即可正常打开：
> ```bash
> xattr -cr /Applications/ZMemo.app
> ```

---

## 常用快捷键与交互

| 操作 | 默认方式 | 说明 |
| --- | --- | --- |
| 呼出 / 收起主抽屉 | ``Alt+` `` | 可在「偏好设置 → 常规」修改或留空关闭 |
| 开关全部穿透窗口 | `Alt+Shift+P` | 一键在置顶防误触与可点击间切换，托盘也可恢复 |
| 展开 / 收起抽屉 | 鼠标贴屏幕边缘 | 默认磁吸贴边，可在设置中改为自由浮窗 |
| 撕出桌面便签 | 点击条目右侧撕出图标 | 支持单条便签、分组清单和迷你速记栏 |
| 桌宠互动 | 轻抚 / 单击 / 双击 / 拖拽 / 右键 | 右键菜单可随时切正常、静音、穿透、隐藏与透明度 |

---

## 本地开发与构建

### 环境要求
- **Node.js** 20+ 与 **pnpm**
- **Rust** stable 工具链
- [Tauri v2 系统依赖](https://v2.tauri.app/start/prerequisites/)（macOS Xcode Command Line Tools；Windows MSVC Build Tools + WebView2）

### 常用命令

```bash
# 1. 安装前端依赖
pnpm install

# 2. 启动桌面端开发模式
pnpm tauri dev

# 3. 类型检查 + 性能红线校验 + 生产构建
pnpm check && pnpm build

# 4. 运行 Rust 单元测试
cd src-tauri && cargo test --lib

# 5. 构建本机正式安装包
pnpm tauri build
```

---

## 项目结构

```text
ZMemo/
├── src/                      # Svelte 5 + TypeScript 前端（多窗口入口）
│   ├── entries/
│   │   ├── drawer/           # 主磁吸抽屉窗口
│   │   ├── sticky/           # 撕出便签 / 分组清单 / 速记栏窗口
│   │   ├── pet/              # 全桌面宠物独立窗口
│   │   ├── hub/              # 按需创建的宠物养成与 Agent 联动中心
│   │   └── reminder/         # 到点提醒浮窗
│   └── lib/                  # IPC 封装、皮肤系统、富文本与小满动画引擎
├── src-tauri/                # Rust + Tauri v2 后端
│   └── src/
│       ├── db/               # SQLite WAL Schema、仓储与模型
│       ├── commands/         # Tauri IPC 命令层
│       ├── window/           # 磁吸、便签穿透、桌宠物理/输入与本地 Hook
│       ├── platform/         # macOS / Windows 原生窗口质感与系统托盘
│       └── sync/             # 同步抽象层（SyncProvider）
├── scripts/                  # 性能红线门禁与更新日志提取脚本
└── docs/                     # 架构设计、宠物设计与展示资源
```

---

## 开源协议

本项目基于 **[MIT License](./LICENSE)** 开源，欢迎自由使用、反馈问题与提交 PR。
