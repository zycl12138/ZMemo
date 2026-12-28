# ZMemo 工程开发与极致低资源性能红线（硬约束）

> 以下性能红线是 ZMemo 项目的**硬约束**，后续所有新增功能、交互调整、动画升级、重构或 Bug 修复都必须严格遵守，并且测试/冒烟必须通过对应检查；无法满足时必须明确说明“不可行”并给出替代方案，**严禁用模糊描述绕过或虚报未实测数据**。

## 一、项目技术栈与运行环境基准

- **技术栈**：Tauri v2（Rust）+ Svelte 5 + Vite + SQLite WAL（`rusqlite` bundled）+ 原生 OS 浮层（macOS `AppKit` / Windows `Win32`）
- **运行环境**：macOS（Apple Silicon / Intel，支持多显示器/Retina 混合 DPI）与 Windows 10/11（支持混合 DPI 100%–200% 多屏）
- **典型常驻形态**：边缘贴边主抽屉（隐藏时零渲染）+ 置顶悬浮便签（`compose` 胶囊 + 便签/清单卡片）+ 独立桌面透明宠物窗 + 轻量提醒调度器

---

## 二、性能红线（硬约束，不可突破）

### 1. CPU 与 GPU / 合成器红线
- **空闲 CPU**：单核平均 `< 0.5%`；桌面宠物空闲动画 `< 1%`；空闲/后台稳态峰值 `< 3%`。
- **macOS GPU & `WindowServer` 红线**：
  - 空闲稳态 `com.apple.WebKit.GPU` `< 1%`（禁止 Canvas2D `ctx.clip()` 逐三角渲染、禁止无限 CSS 动画、禁止 `filter`/`backdrop-filter` 叠加在透明宠物层）。
  - 桌面空闲整机 GPU 占用 `< 5%`（基线增量接近 0）。
  - ZMemo 引起的 `WindowServer` CPU 增量 `< 3%`；失焦悬浮便签必须使用 `NSVisualEffectState::FollowsWindowActiveState` 冻结实时高斯模糊。

### 2. 内存红线（按 Tauri + OS WebView 框架边界分层约束）
- **Rust 主进程常驻物理内存（`phys_footprint` / 工作集）**：`< 50 MB`（整机 RSS/工作集基线持续跟踪，目标 `< 80 MB`，峰值 `< 120 MB`）。
- **单可见 WebView 实例**：`< 40 MB`，堆内存 `< 50 MB`；窗口隐藏/托盘化后禁止增长，长时运行 **0 持续上涨 / 0 泄漏**。
- **图片/动画图集与解码缓存**：严格 LRU 上限 `< 12 MB`（硬顶 `< 20 MB`）：
  - `src/lib/pet/xiaoman/renderer.ts`：`MAX_CACHED_ATLASES <= 5`（`<= 10 MB`）；
  - `src/lib/pet/xiaoman/partMesh.ts`：`MAX_TILE_PIXEL_CACHE <= 8`（`<= 2 MB`）；
  - 隐藏、休眠、切换场景或卸载时立即淘汰非核心缓存。

### 3. 磁盘与安装包红线
- **数据目录**：常规便签数据 `< 20 MB`（不含用户主动粘贴的大型附件）。
- **安装包**：`< 30 MB`。
- **写入频率**：空闲时 `0` 磁盘写入；编辑防抖 `>= 500 ms`（当前采用防抖/脏标刷新，严禁每次击键或每帧落盘）；开启 SQLite WAL 模式并只增量更新变更记录。

### 4. 启动与响应红线
- **冷启动**：`< 1 s`；后台常驻时主窗口/便签唤起 `< 150 ms`。

### 5. 电源、唤醒与线程/句柄红线
- **空闲唤醒**：禁止空转轮询；空闲稳态唤醒频率最小化（提醒器长休眠上限 `MAX_SLEEP_SECS > 60`，严格 `< 1 次/分钟`；桌面宠物空闲无事件时通过 `Condvar` 彻底睡眠）。
- **线程数**：ZMemo 业务自建常驻线程 `< 6`；OS 总线程数长时运行 0 泄漏。
- **句柄/FD**：ZMemo 主进程打开句柄/FD `< 100`，长时运行 0 泄漏。

### 6. 桌面宠物专项红线
- **帧率分层**：
  - 空闲待机：`<= 5 fps`（`IDLE_PART_STEP_MS >= 200 ms`）或静态帧（`0` 定时器）。
  - 交互激活：`<= 30 fps`（Rust `motion_frame_interval >= 33 ms`，前端 `MICRO_STEP_MS / PET_STEP_MS / LOOK_STEP_MS / TWEEN_SUBSTEP_MS >= 33 ms`）；**严禁 `60 fps` 常驻或无限循环动画**。
- **脏区/按需渲染**：状态未变化时不重绘；禁止 Canvas2D `ctx.clip()` 逐三角遮罩循环（局部形变必须使用零 `clip` 离屏 `ImageData` 像素映射，每帧最多 `1` 次 `drawImage`）。
- **透明窗口与全局鼠标监听**：
  - 无命中区域时点击穿透；
  - 全局 `MouseMoved` 监听在鼠标远离窗口时必须基于纯 Rust 缓存矩形做节流（`>= 120 ms`），严禁在未节流路径上高频调用 `NSWindow.frame()` / `ignoresMouseEvents()` 等 AppKit/Win32 API。
- **最小化/锁屏/遮挡/托盘隐藏**：立即暂停动画、释放定时器并淘汰非核心图集缓存。

### 7. 便签与数据专项红线
- 列表/搜索在 `1000+` 条便签下保持流畅（按需渲染/分页或虚拟化），无主线程卡顿；关闭/隐藏便签时释放前端定时器与监听句柄。

### 8. 提醒专项红线
- 必须使用单调度器（`zmemo-reminder` 线程 + `Condvar` 最小堆/最近到期时间休眠），禁止为每条提醒单独开定时器，禁止秒级空轮询；`MAX_SLEEP_SECS >= 120`（严格 `< 1 次/分钟`），同时保留系统睡眠唤醒与时钟回拨恢复。

### 9. 网络专项红线
- 默认零网络请求；仅在用户显式触发检查更新或已授权场景发请求，无后台心跳轮询。

---

## 三、自动化门禁与修改必跑验证

每次修改代码后，**必须**执行以下验证并全部绿灯：

```bash
# 1. 前端类型检查 + 性能红线静态扫描（含 src/ 与 src-tauri/src/）
pnpm check

# 2. 零 clip 像素变形 & 前端核心回归测试
node scripts/test-xiaoman-partmesh.mjs
node scripts/test-quickparse-regressions.mjs
node scripts/test-richtext-regressions.mjs
node scripts/test-edit-date-regressions.mjs

# 3. 生产构建（确认 pet.html / sticky.html / index.html 产物干净）
pnpm build

# 4. Rust 零警告编译 + 全量单元测试
RUSTFLAGS="-D warnings" cargo test --manifest-path src-tauri/Cargo.toml --lib
```

涉及窗口渲染、桌宠动画、悬浮便签、输入穿透、提醒调度或资源占用的变更，还必须进行**真机前后实测对比**（至少覆盖：无 ZMemo 对照基线、多悬浮窗空闲待机、全局鼠标扫屏、高频交互/AI Hook、休眠/隐藏稳态），并在交付说明中输出真实实测数据表（未实测项明确标注“待实测”，严禁编造数字）。

---

## 四、工作纪律

- 严禁为“省事”引入额外重型依赖或后台常驻守护进程。
- 优先保证数据安全、跨屏/混合 DPI 正确性与最小改动面。
- 如某需求与上述红线冲突，必须先明确告知“不可行”并提出低资源替代方案，获用户确认后再实施。
