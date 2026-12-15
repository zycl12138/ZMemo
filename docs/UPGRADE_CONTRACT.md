# ZMemo V2 升级前后端共享契约（跨屏 + 零点击悬停 + 磁吸融合 + 独立列表/输入框 + 互动/全桌面 Shimeji 桌宠）

本文件是 `rust-xscreen-pet`（`src-tauri/**`）与 `ui-interact-pet`（`vite.config.ts`, `pet.html`, `src/**`）两个并行子工作区的唯一接口契约，双方必须 100% 严格遵守，保证合并后零冲突直接联调通过。

## 1. 新增配置字段（完全向下兼容旧本地 SQLite 数据）

在 `AppSettingsDto` 与 `UpdateSettingsInput` 新增 1 个字段（带 `#[serde(default)]`）：
- `petMode: 'in-window' | 'desktop'`（Rust: `pet_mode: String`，**默认 `"in-window"`**）
  - `"in-window"`：仅窗口内陪伴（默认，不创建独立 `desktop-pet` 窗口，省内存）
  - `"desktop"`：全桌面自由跨屏 Shimeji 桌宠（创建独立 `desktop-pet` 小窗；抽屉/便签内自动隐藏避免重复分身）

## 2. 扩展 `StickyTargetType`（零 SQLite 迁表）

`StickyTargetType = 'note' | 'group' | 'list' | 'compose'`：
- `'note'`：单条便签（默认 `280×300`，最小 `220×200`）
- `'group'`：指定分组便签（默认 `292×348`，最小 `240×220`）
- `'list'`：独立钉住待办列表（`targetId = 'all'` 或 `<groupId>`，默认 `300×380`，最小 `250×240`）
- `'compose'`：独立钉住极速输入框胶囊（`targetId = 'quick'`，默认 `336×112`，最小 `260×92`，上方预留伙伴趴边探头空间）

## 3. 窗口与入口契约

| 窗口 | Label | URL | 说明 |
| :--- | :--- | :--- | :--- |
| 主抽屉 | `drawer` | `index.html` | 单窗体贴边抽屉 + 6px 边缘条 + 36px 水滴预展 |
| 撕出桌面小窗 | `sticky-<id>` | `sticky.html?id=<id>` | 支持 `note` / `group` / `list` / `compose` 四种形态 |
| 全桌面跨屏桌宠 | `desktop-pet` | `pet.html` | `156×156` 透明无边框置顶浮窗，仅在 `petMode === 'desktop' && petId !== 'none'` 时创建，切换回 `in-window` 或 `none` 立刻销毁释放内存 |

`src-tauri/capabilities/default.json` 的 `"windows"` 必须包含：`["drawer", "sticky-*", "desktop-pet"]`。

## 4. 新增 Tauri IPC 命令契约（camelCase JSON）

### 4.1 抽屉拖拽返回状态
- `drawer_drag_start() -> void`（标记拖动中，启用磁吸靠近检测与 Win10 亚克力保护）
- `drawer_drag_end() -> DrawerStateDto`（结束拖动：识别当前所在屏幕，若靠近安全外边缘或跨到新屏，自动更新 `dockSide` 并用平滑原生动画吸贴该屏外边缘，持久化设置并广播 `zmemo://drawer-state` 与 `zmemo://settings-changed`）

### 4.2 跨窗伙伴信号广播
- `emit_pet_signal({ signal: string, count?: number }) -> void`
  - `signal`: `'note-added' | 'note-completed' | 'all-done' | 'typing' | 'overdue' | 'celebrate'`
  - Rust 向所有窗口广播 `zmemo://pet-signal`，并同步触发 `desktop-pet` 引擎做出相应动作/气泡。

### 4.3 全桌面 Shimeji 桌宠控制命令
- `get_desktop_pet_state() -> DesktopPetStateDto`
- `pet_drag_start({ anchorX: number, anchorY: number }) -> DesktopPetStateDto`
  - `anchorX` / `anchorY` 为鼠标在 `156×156` 窗口内的逻辑偏移，Rust 立刻进入 `drag` 状态并切换为 `dangle` 姿势。
- `pet_drag_move() -> void`
  - Rust 直接读取系统实时全局光标坐标（避免窗口自移动导致的坐标回环抖动），原子移动 `desktop-pet` 窗口跨任意屏幕并记录速度样本。
- `pet_drag_end() -> DesktopPetStateDto`
  - 根据最近 ~80ms 拖动速度计算抛投初速度，启动轻量 60fps 重力抛物线 + 屏幕外墙反弹 + 落在第三方软件窗口顶边或屏幕底边；落地后自动停表（0% 待机 CPU）。
- `pet_set_chase_cursor({ enabled: boolean }) -> DesktopPetStateDto`
- `pet_trigger_action({ action: string }) -> DesktopPetStateDto`
  - `action`: `'petted' | 'click' | 'ball' | 'wander' | 'sit' | 'climb-nearest' | 'return-to-window'`
  - 当 `action === 'return-to-window'` 时，将 `settings.petMode` 更新为 `"in-window"`、销毁 `desktop-pet` 并广播 `zmemo://settings-changed`！
- `pet_set_click_through({ enabled: boolean }) -> void`

## 5. 新增广播事件契约（Rust -> Frontend）

```ts
export const EVENT_NATIVE_HOVER = 'zmemo://native-hover' as const;
export const EVENT_DOCK_PROXIMITY = 'zmemo://dock-proximity' as const;
export const EVENT_DESKTOP_PET_STATE = 'zmemo://desktop-pet-state' as const;
export const EVENT_PET_SIGNAL = 'zmemo://pet-signal' as const;

export interface NativeHoverEvent {
  inside: boolean;
  localY: number | null;
  windowHeight: number | null;
}

export interface DockProximityEvent {
  side: 'left' | 'right';
  strength: number; // 0..1，距边缘 <= 56px 线性增长
  snapped: boolean; // 松手吸贴完成瞬间发一次 true
}

export type PetSurfaceKind =
  | 'floor'
  | 'window-top'
  | 'climb-left'
  | 'climb-right'
  | 'air'
  | 'drag';

export interface DesktopPetStateDto {
  x: number;
  y: number;
  facing: 'left' | 'right';
  surface: PetSurfaceKind;
  pose:
    | 'sit'
    | 'stand'
    | 'walk'
    | 'sleep'
    | 'happy'
    | 'worried'
    | 'dangle'
    | 'climb'
    | 'fall'
    | 'petted';
  anim: string;
  chasingCursor: boolean;
  sleeping: boolean;
  bubbleText: string | null;
  ballActive: boolean;
  ballX: number;
  ballY: number;
}

export interface PetSignalEvent {
  signal: 'note-added' | 'note-completed' | 'all-done' | 'typing' | 'overdue' | 'celebrate';
  count?: number;
}
```

## 6. 兼容性与极致低资源红线

- **Safari 15 (macOS 12) 前端硬红线**：所有新 CSS 禁止原生 CSS Nesting (`& .foo`)、`color-mix()`、`oklch()`/`oklab()`、`@starting-style`、`100dvh`、`:has()`；`backdrop-filter` 必配 `-webkit-backdrop-filter`。
- **0 敏感权限**：macOS 侧严禁调用需要「辅助功能」或「输入监控」权限的 API；仅使用公开的 `NSTrackingArea`、`NSHapticFeedbackManager`、`NSEvent::mouseLocation`、`CGWindowListCopyWindowInfo`。
- **0% 待机 CPU**：抽屉收起、便签失焦、以及桌面桌宠坐定/落地后必须停止所有动画循环与轮询计时器。
