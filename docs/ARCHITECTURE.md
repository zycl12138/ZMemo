# ZMemo 架构与前后端共享契约

本文件是主抽屉前端（`ui-skins`）与 Rust 原生底座（`rust-core`）之间的唯一共享契约，双方严格遵守此协议以保证合并后零冲突对接。

## 1. 技术栈与兼容性硬约束

- **框架**：Tauri v2 (Rust) + Svelte 5 (TypeScript) + Vite + 内嵌 SQLite (`rusqlite` bundled, WAL 模式)
- **macOS 最低支持**：`macOS 12.0 (Monterey)`（2021 年发布），`bundle.macOS.minimumSystemVersion = "12.0"`，支持 Universal Binary (`x86_64` + `aarch64`)。
- **macOS 12 WKWebView (Safari 15) 前端强制红线**：
  - `vite.config.ts` 必须配置 `build.target = ['es2020', 'safari15']`、`build.cssTarget = 'safari15'`。
  - **严禁使用 Safari 15 不支持的现代 CSS**：禁止原生 CSS Nesting (`& .child`)、禁止 `color-mix()`、禁止 `oklch()`/`oklab()`、禁止 `@starting-style`、禁止 `100dvh`。
  - 毛玻璃必须同时写 `-webkit-backdrop-filter` 与 `backdrop-filter`。
- **Windows 最低支持**：Windows 10 (1803+) 与 Windows 11。
  - Win11 使用 `Mica` + 原生圆角；Win10 自动降级 `Acrylic` + 拖拽期间临时去模糊防卡顿。
- **极致低资源红线**：
  - 主抽屉与边缘触发条**二合一**（仅 1 个 `drawer` 窗口，收起时缩小到贴边 6px 细条，绝不多开隐形触发 WebView 窗口）。
  - 双入口拆包：`index.html`（主抽屉）与 `sticky.html`（极简撕出便签，禁止引入设置/归档重组件）。
  - 休眠 0% CPU：收到 `sleeping: true` 或窗口失焦时，全局暂停所有 CSS 动画 (`data-sleeping="true"`) 且不跑任何 `requestAnimationFrame` / 轮询定时器。
  - 所有内置卡通角色与装饰必须为 100% 原创轻量内联 SVG（严禁使用受版权保护的第三方商业 IP 原图或大体积 PNG/GIF）。

## 2. 窗口标签与路由契约

| 窗口 | Window Label | Frontend URL | 说明 |
| :--- | :--- | :--- | :--- |
| 主磁吸抽屉 | `drawer` | `index.html` | 单例主窗口，展开 `348x580`，收起缩为 `6x136` 边缘感应微光条 |
| 撕出桌面便签 | `sticky-<stickyId>` | `sticky.html?id=<stickyId>` | 按需创建的轻量独立窗口，关闭即销毁释放内存 |

## 3. 皮肤 ID 契约（9 套内置 + `auto`）

皮肤 ID 必须完全一致：

1. `auto`（系统自动：macOS -> `macos-native`，Windows -> `windows-native`）
2. `macos-native`（苹果原生毛玻璃）
3. `windows-native`（微软原生流光：Win11 Mica / Win10 Acrylic）
4. `creamy-puppy`（奶油线条小狗 — 原创炭笔线条小狗 + 爪印勾选 + 摇尾巴冒爱心）
5. `strawberry-journal`（草莓奶昔手账 — 马卡龙底色 + 顶部斜贴和纸胶带 + 草莓波浪划线）
6. `pixel-pet`（元气像素宠物机 — 掌机边框 + 像素云朵 + 宠物爱心槽随打勾增长）
7. `cloud-cat`（云朵奶猫绘本 — 柔蓝棉花糖阴影 + 角落打盹圆脸云朵猫）
8. `aurora-glass`（液态极光玻璃 — 半透明玻璃 + 极慢流动极光 + 鼠标探照灯高光）
9. `craft-paper`（牛皮纸极简便签 — 暖牛皮纸纹理 + 折角阴影 + 钢笔划掉）
10. `cyber-neon`（赛博暗夜终端 — 深黑透底 + 霓虹边框 + 等宽字体 + 可选轻音效）

## 4. SQLite 本地存储与同步预留 Schema

4 张核心表，全部开启 `PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;`：

1. **`groups`**（轻色点分组）：
   - `id TEXT PRIMARY KEY` (ULID)
   - `name TEXT NOT NULL`
   - `color TEXT NOT NULL` (如 `#FF7A90`, `#5AC8FA`, `#FFCC00`)
   - `sort_order REAL NOT NULL`
   - 同步字段：`created_at INTEGER NOT NULL`, `updated_at INTEGER NOT NULL`, `deleted_at INTEGER`, `version INTEGER NOT NULL DEFAULT 1`, `device_id TEXT NOT NULL`, `sync_status TEXT NOT NULL DEFAULT 'pending'`
2. **`notes`**（备忘待办条目）：
   - `id TEXT PRIMARY KEY` (ULID)
   - `group_id TEXT` (可为空，代表默认收件箱)
   - `title TEXT NOT NULL`
   - `content TEXT NOT NULL DEFAULT ''`
   - `is_done INTEGER NOT NULL DEFAULT 0`
   - `done_at INTEGER`
   - `is_pinned INTEGER NOT NULL DEFAULT 0` (列表置顶)
   - `is_menubar_pinned INTEGER NOT NULL DEFAULT 0` (钉在菜单栏/托盘提示的最多 1 条)
   - `is_archived INTEGER NOT NULL DEFAULT 0`
   - `sort_order REAL NOT NULL`
   - `remind_at INTEGER`
   - 同步字段：`created_at INTEGER NOT NULL`, `updated_at INTEGER NOT NULL`, `deleted_at INTEGER`, `version INTEGER NOT NULL DEFAULT 1`, `device_id TEXT NOT NULL`, `sync_status TEXT NOT NULL DEFAULT 'pending'`
3. **`sticky_windows`**（纯本机窗口状态，不同步）：
   - `id TEXT PRIMARY KEY` (ULID)
   - `target_type TEXT NOT NULL` (`'note'` | `'group'`)
   - `target_id TEXT NOT NULL`
   - `skin_id TEXT` (NULL 表示跟随全局皮肤)
   - `x REAL NOT NULL`, `y REAL NOT NULL`, `width REAL NOT NULL`, `height REAL NOT NULL`
   - `always_on_top INTEGER NOT NULL DEFAULT 1`
   - `is_open INTEGER NOT NULL DEFAULT 1`
   - `updated_at INTEGER NOT NULL`
4. **`sync_meta`**（同步与全局配置元数据）：
   - `key TEXT PRIMARY KEY`
   - `value TEXT NOT NULL`
   - 预留键：`device_id`, `last_sync_cursor`, `sync_provider`, `app_settings_json`

默认首次启动自动播种 3 个轻色点分组：`工作 (#5AC8FA)`、`生活 (#FF7A90)`、`灵感 (#FFCC00)`。

## 5. Tauri IPC 命令契约（严格遵守名称与 camelCase JSON）

> **重要约定**：所有结构体 DTO 与 Input 统一使用 `#[serde(rename_all = "camelCase")]`；前端传参对象键名与 Rust 参数名严格一致（见下表）。

### 5.1 共享 DTO 结构 (TypeScript / Rust 一一对应)

```ts
export interface GroupDto {
  id: string;
  name: string;
  color: string;
  sortOrder: number;
  createdAt: number;
  updatedAt: number;
  version: number;
}

export interface NoteDto {
  id: string;
  groupId: string | null;
  title: string;
  content: string;
  isDone: boolean;
  doneAt: number | null;
  isPinned: boolean;
  isMenubarPinned: boolean;
  isArchived: boolean;
  sortOrder: number;
  remindAt: number | null;
  createdAt: number;
  updatedAt: number;
  version: number;
  deviceId: string;
  syncStatus: 'pending' | 'synced';
}

export interface StickyWindowDto {
  id: string;
  targetType: 'note' | 'group';
  targetId: string;
  skinId: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  alwaysOnTop: boolean;
  isOpen: boolean;
}

export interface AppSettingsDto {
  skinId: string; // 'auto' 或 9 套皮肤 ID 之一
  resolvedPlatform: 'macos' | 'windows' | 'linux';
  dockSide: 'left' | 'right';
  hoverExpandDelayMs: number;   // 默认 180
  leaveCollapseDelayMs: number; // 默认 450
  autoArchiveDoneHours: number; // 默认 24 (隔天自动归档)
  globalShortcut: string;       // 默认 'Alt+Space'
  soundEnabled: boolean;        // 默认 false
  contentProtected: boolean;    // 隐私防录屏开关，默认 false
  showInDockOrTaskbar: boolean; // 默认 true
  customStickerDataUrl: string | null; // 自定义角落萌物贴纸
  customStickerLabel: string | null;
}

export interface DrawerStateDto {
  collapsed: boolean;
  pinned: boolean;
  dockSide: 'left' | 'right';
  sleeping: boolean;
}

export interface SyncStatusDto {
  enabled: boolean;
  provider: string; // 'noop'
  deviceId: string;
  pendingCount: number;
  lastSyncCursor: string | null;
}
```

### 5.2 Commands 列表

**分组与备忘 CRUD：**
- `list_groups() -> GroupDto[]`
- `create_group({ input: { name: string, color: string } }) -> GroupDto`
- `delete_group({ id: string }) -> void`
- `list_notes({ query: { groupId?: string | null, includeArchived?: boolean, search?: string | null } }) -> NoteDto[]`
- `create_note({ input: { title: string, content?: string, groupId?: string | null, remindAt?: number | null } }) -> NoteDto`
- `update_note({ input: { id: string, title?: string, content?: string, groupId?: string | null, clearGroup?: boolean, isPinned?: boolean, remindAt?: number | null, clearRemind?: boolean } }) -> NoteDto`
- `toggle_note_done({ id: string }) -> NoteDto`
- `set_note_archived({ id: string, archived: boolean }) -> NoteDto`
- `pin_note_to_menubar({ id: string | null }) -> void`（传入 `null` 取消菜单栏置顶）
- `delete_note({ id: string }) -> void`（软删除，写 `deleted_at`）
- `restore_note({ id: string }) -> NoteDto`（用于 2 秒撤回）
- `run_auto_archive() -> number`（归档超过设定小时数的已完成条目，返回归档数）
- `export_notes({ format: 'markdown' | 'json' }) -> string`

**主抽屉磁吸与窗口控制：**
- `get_drawer_state() -> DrawerStateDto`
- `drawer_expand() -> DrawerStateDto`
- `drawer_collapse() -> DrawerStateDto`
- `drawer_set_pinned({ pinned: boolean }) -> DrawerStateDto`
- `drawer_set_dock_side({ side: 'left' | 'right' }) -> DrawerStateDto`
- `drawer_drag_start() -> void`（Win10 拖拽防亚克力卡顿钩子）
- `drawer_drag_end() -> void`

**撕出桌面便签（形态 C）：**
- `list_sticky_windows() -> StickyWindowDto[]`
- `get_sticky_window({ id: string }) -> StickyWindowDto | null`
- `open_sticky_window({ input: { targetType: 'note' | 'group', targetId: string, skinId?: string | null } }) -> StickyWindowDto`
- `close_sticky_window({ id: string }) -> void`
- `set_sticky_skin({ id: string, skinId: string | null }) -> StickyWindowDto`
- `set_sticky_always_on_top({ id: string, alwaysOnTop: boolean }) -> StickyWindowDto`

**设置与同步预留：**
- `get_settings() -> AppSettingsDto`
- `update_settings({ input: Partial<AppSettingsDto> }) -> AppSettingsDto`
- `get_sync_status() -> SyncStatusDto`

### 5.3 Events 列表（Rust -> Frontend 广播）

- `zmemo://notes-changed` -> `{ reason: string }`
- `zmemo://drawer-state` -> `DrawerStateDto`
- `zmemo://settings-changed` -> `AppSettingsDto`
- `zmemo://sticky-sleep` -> `{ label: string, sleeping: boolean }`
