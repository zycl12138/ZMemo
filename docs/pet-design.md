# ZMemo 桌面宠物升级方案与玩法设计文档（B 档 · 中度轻养成）

> **状态**：已确认定稿（先治本清零双端高占用，再分期增量落地；本文档作为 `docs/pet-design.md` 随代码同步维护）。  
> **锁定方向**：先治本降耗（macOS & Windows 空闲 0% CPU / 0 写盘 / 绝不推高 WindowServer 与 DWM）｜双端 100% 零系统隐私权限（不做全局键盘监听）｜B 档中度轻养成｜全物种共享养成进度、按物种保留独立纪念日｜可插拔模块架构，随时可增减。

---

## 〇、最高前置：双端高占用 / WindowServer 卡顿根因审计与治本方案（P0-A）

> **现场实证（macOS 运行 4h51m 实测）**：`zmemo` 累计烧 CPU `9m30s`（115 MB）、`WebKit.GPU` 累计 `15m25s`（58 MB）、桌宠 `WebKit.WebContent` 累计 `10m32s`（148 MB），合计 35+ 分钟纯 CPU 并持续推高 `WindowServer` 导致妙控板卡顿；而同期抽屉与便签 `WebContent` 仅消耗 `7s` 与 `1.8s`。Windows 端虽无 macOS 全局鼠标钩子，但同样受以下第 2、3、4、5 项影响，会推高 `dwm.exe` 与 `msedgewebview2.exe`。

### 现存 5 大根因与双端治本方案

| # | 根因（代码定位） | 影响平台 | 治本方案 |
|---|---|---|---|
| **1** | **全局无节流 `MouseMoved` 钩子 + 同步 WindowServer RPC**（`sticky_input.rs:124-209`）：只要开任意便签，就在主线程挂全系统 90–125Hz `MouseMoved` 监听，悬停时每帧同步调用 `windowNumberAtPoint:belowWindowWithWindowNumber:`，直接卡滞妙控板 HID 管道 | macOS | ① 普通矩形便签（无透明穿透边距）完全撤销全局监听，仅用窗口自身 `NSTrackingArea(MouseEnteredAndExited)`；② 仅 `compose` 穿透速记栏保留必要检测，且先做纯内存缓存矩形边界快速短路 + `33ms` / `4pt` 节流，**仅在进出边界状态切换瞬间**查一次 `windowNumberAtPoint`（WindowServer RPC 削减 >99%） |
| **2** | **全桌面宠物白天永不深睡 + 62.5Hz 挪窗 + 高频枚举系统窗口**（`pet.rs:370, 1665, 3806-3822, 4207-4240`、`macos.rs:244-354`、`windows.rs:270-335`）：白天每 16–33s 自动醒来跑 62.5Hz 挪窗（Windows 还缺 `SWP_NOSIZE`）；安静模式地面待机每 10s 仍调 `CGWindowListCopyWindowInfo`/`EnumWindows` + 阻塞主线程读坐标；追鼠标睡着仍 156ms 轮询；`app.emit` 广播给全部 WebView | macOS + Windows | ① **智能闲置深睡**：无互动 3~5 分钟自动进入真休眠（`Condvar` 长休眠至交互/新事件唤醒），提供「活力档位：安静 / 适中(默认省电) / 活泼」；② 地面安静/休眠 **0 次枚举窗口**，趴窗顶栏检查拉长至 2~3s；缓存 macOS `pid -> ignored` 映射；Windows 纯位移走 `SWP_NOSIZE` 快速路径；③ 追鼠标静止退避至 500–1000ms 且不查显示器；④ `desktop-pet-state` 改为 `emit_to("desktop-pet")`，`native-hover`/`dock-proximity` 改为 `emit_to("drawer")`；漫步自适应 **30fps（33ms）**，拖拽保持跟手 |
| **3** | **小满 WebGL1 周期自唤醒 + GPU→2D 回读拷贝 + 卸载不释放**（`XiaomanSprite.svelte:268-278, 801-806`、`renderer.ts:579-580, 644-662`）：清醒时每 4.5–11s 唤醒 28fps WebGL 渲染并回读至 2D canvas；抽屉折叠/切换物种从不释放 WebGL 上下文和纹理 | macOS + Windows | ① 闲置微动作拉长至 20–40s，进入静息/深睡即完全停帧（0 fps）；② 抽屉折叠、隐身、切换物种或卸载组件时**立即释放 WebGL 纹理、离屏 canvas 与上下文**；③ 补齐 `sticky/compose` 窗内宠物自动休眠计时器，消除长时间常亮 |
| **4** | **双重模糊 + `CABackdropLayer` 泄漏 + 透明窗阴影 + 无限 CSS 动画**（`skins.css:1486`、`StickyApp.svelte:1851`、`DesktopPetApp.svelte:1519`、`sticky.rs:397-420`、`SkinDecorations.svelte:89-125`、`ReminderApp.svelte:83`）：原生毛玻璃叠加 CSS `backdrop-filter`；不透明皮肤写 `blur(0px)` 仍创建合成层；普通便签与提醒卡未关 macOS 透明阴影；极光/像素无限动画与三重 `drop-shadow` | macOS + Windows | ① 原生毛玻璃窗口移除重复 CSS `backdrop-filter`，不透明皮肤强制 `backdrop-filter: none`；② 桌宠气泡改纯半透明高质感背景（去掉 `blur(18px)`）；③ 普通便签与提醒卡显式 `.shadow(false)` 改 CSS 轻量阴影；④ `data-sleeping="true"` 真正撤除 `will-change` 与重滤镜，收敛极光/像素无限动画与多重 `drop-shadow`；⑤ 修复提醒卡硬编码 `sleeping: false` |
| **5** | **拖拽便签每像素同步写 SQLite**（`sticky.rs:473-477`）：拖动 1 秒触发数十次阻塞 SQLite `UPDATE` 与桌宠唤醒 | macOS + Windows | ① 拖拽/缩放坐标改为 **500ms 防抖 + 松手后合并写盘 1 次**，并防抖通知桌宠；② `schema.rs` 补充 WAL 推荐的 `PRAGMA synchronous = NORMAL`（崩溃安全且显著降低 SSD `fsync` 写放大） |

### 零伤盘运行诊断日志（双端导出可分析）
- 严格复用现有纯内存环形日志（[`src-tauri/src/diagnostics.rs`](../src-tauri/src/diagnostics.rs)，上限 500 条 / <128 KB RAM，**平时 0 字节写盘**，仅硬崩溃写 1 份 `crash-latest.log`）。
- 新增 **纯内存原子性能计数器（Perf Telemetry）**（零额外线程、零写盘）：
  - 累计统计：运行时长、SQLite 写盘总次数（按模块：`notes` / `sticky` / `pet_rpg` / `settings`）、窗口枚举次数（`CGWindowList`/`EnumWindows`）、桌宠窗口移动次数、IPC 定向/广播次数、WebGL 渲染活跃时长、防打扰/深睡切换次数。
  - **异常阈值自告警（频率防刷）**：仅当检测到异常尖峰（如单分钟写盘 >20 次、单分钟窗口枚举 >30 次、Hook 异常爆发）时，往内存环写入 1 条精简 `WARN`（同类 5 分钟最多 1 条），绝不写磁盘。
  - **一键导出即定位**：点击「导出诊断日志」时自动附上 **「资源与磁盘健康摘要」** 段，macOS 与 Windows 端出现任何卡顿或高占用，导出 1 份 `.txt` 即可秒级定位根因。

---

## 一、核心设计底线与产品定位

1. **严格保留全部存量（第一红线）**：
   - 现有 4 物种（小满实拍 WebGL1 42 张 WebP 资产与 `XIAOMAN_ROLL_ENABLED = false`、小狗/奶猫/像素 SVG）、5 档尺寸、9 套皮肤协同、窗口内单宠跨窗穿梭、全桌面跨屏/爬窗/荡摆/抛球物理、三餐小碗、生日/到家日纪念、30 天记忆台词、到点提醒联动、11 项桌面右键入口与 8 项窗口内右键入口**全部原样保留且可用**。
2. **双端 100% 零系统隐私权限**：
   - **不做全局键盘监听**，不触发 macOS「输入监控 / 辅助功能 / 录屏」任何系统授权弹窗，避免自签名版本更新后权限重置。
   - 全部行为联动仅使用零权限源：ZMemo 应用内打字与待办操作、番茄专注计时、零权限全局鼠标活跃度（现有 `NSEvent::mouseLocation` / `GetCursorPos`）、以及用户主动开启的本地外部状态文件 Hook。
3. **轻负担、零惩罚**：
   - 饱食度离线不衰减、归零**绝不死亡/掉级/删档**（仅切换萎靡提示并暂停派去探险）；
   - 右键「喂小零食」**永远保留免费基础口粮兜底**，没买高级零食也能照常互动；
   - **不做违和 P 图换装**，统一采用「桌面小摆件 + 轻光环/贴纸」方案，实拍小满与矢量宠物同样自然好看。
4. **极致低资源与零伤盘红线（CPU / 内存 / GPU / SSD 量化约束）**：
   - **磁盘零损耗（Zero-SSD-Wear）**：
     - 严禁一切高频写盘：鼠标充能、饱食/精力变化、单次互动、多 Agent 状态上报、番茄读秒**100% 纯内存计算**，严禁定时器写库、严禁写运行日志；
     - **多 Agent 并发 Hook 改为纯内存 `127.0.0.1` 本地 HTTP**（默认关闭，0 字节写盘、0 目录轮询），彻底避免多 Agent 写临时文件造成 SSD 写放大；
     - 饱食/精力衰减采用**惰性时间戳结算**（记录上次时间戳，用到再算，待机 0 写盘）；
     - SQLite `sync_meta` 写入实行**脏标记 + 最长 5~10 分钟合并节流 + 退出统一 flush**，无实质改动 0 字节写盘，并评估开启 WAL 推荐的 `PRAGMA synchronous = NORMAL` 降低 `fsync` 写放大；
     - 外置 JSON 配置启动时只读加载一次进内存，运行期 0 磁盘 IO；
     - **量化红线**：空闲挂机 1 小时 **0 字节写盘**；正常活跃使用 1 小时宠物写盘 **≤ 10 次、总量 < 50 KB**。
   - **CPU / GPU 极简占用（不用时归零）**：
     - 沿用 Rust 单线程 `Condvar` 休眠，空闲静止 **0% CPU**；专注隐身 / 全屏 / 锁屏时暂停渲染、停止动画、挂起物理线程（**CPU 0%、GPU 0%**）；
     - 零权限鼠标活跃度检测采用**自适应退避低频采样**（无移动时自动拉长到 5~10s，隐身/全屏/休眠完全停采），绝不开高频轮询；
     - 番茄专注与探险倒计时不在桌面每秒刷帧（仅状态变化或分钟级刷新；`pet-hub` 打开时才在面板内读秒）；
     - 桌面盲盒、小摆件、光环**禁止无限循环 CSS/rAF 动画**（仅触发时短动 2~3 秒即静置），杜绝拖高 macOS WindowServer / 核显占用；小满延续 45s 静止自动释放 WebGL 显存纹理。
   - **内存极致克制（按需加载、用完即销）**：
     - 独立管理面板 `pet-hub` 按需创建、**关闭即 `destroy()` 彻底销毁 WebView（日常 0 MB 常驻内存）**，独立入口 `hub.html` 不污染 `pet.html`；
     - 所有内存集合设硬上限（并发 Agent 槽位 ≤ 16、`eventId` 环形去重 ≤ 64、明信片保留上限 100、外置配置只读驻留），杜绝长时挂机内存增长；
     - **量化红线**：关闭 `pet-hub` 时，宠物升级新增 Rust 内存 **< 1 MB**、WebView 增量 **< 3 MB**。
5. **可插拔模块设计（方便后续随时增减）**：
   - 所有新增玩法按独立模块解耦，核心物理引擎（`pet.rs` / `pet_physics.rs`）只消费标准化事件与外观指令，不写死具体道具/探险/事件逻辑；
   - 所有物品、摆件、设施、探险剧本、微事件均外置为 JSON 配置文件，**增删改一个玩法只需增减配置或拨动模块开关，无需动主引擎**。

---

## 二、存量基线与向后兼容方案

| 持久化键（SQLite `sync_meta`） | 现有用途 | 升级后的兼容策略 |
|---|---|---|
| `app_settings_json` | `petId / petMode / petSize / petInteractive / petMischiefEnabled / petRoutineEnabled` | 原字段零改动；新增字段全部加 `#[serde(default)]`，缺省走原有默认行为 |
| `pet_affection_score` | `0–100` 全局亲密度（驱动猫傲娇 `<45`、踩奶 `>=35`、叼球 `>=20`、5 颗爱心） | **原样保留并持续反向镜像** `min(100, bond)`，确保老逻辑与回滚旧版 100% 兼容 |
| `pet_memory_json` | `version: 1`，按物种存生日/到家日/首见日、30 天活跃记录、三餐与回忆防重 | **原样保留**，作为陪伴天数、纪念日与回忆台词的唯一数据源 |
| `pet_rpg_json`（**新增**） | `schemaVersion: 1`，全物种共享的轻养成存档 | 首次启动自动用老 `pet_affection_score` 初始化 `bond`；损坏/缺字段自动容错回落，支持一键 JSON 导出/还原 |

---

## 三、完整玩法模块清单（B 档 · 可插拔）

每个模块都支持独立开关或裁剪，便于后续扩展（如未来想追加换装系统、7 日性格进化、15 秒微游戏或 LLM 对话，均预留标准插槽）：

| 模块 ID | 模块名称 | 核心内容 | 依赖配置 / 插槽 | 后续增减方式 |
|---|---|---|---|---|
| **M1** | **防打扰 4 态与微活动带** | `正常 / 半透明防误触(穿透) / 专注隐身 / 静音` 一键切换（挂右键胶囊、托盘菜单、全局快捷键）；全桌面新增可选「底部微活动带」（可调宽度/对齐，默认仍为自由栖息+爬窗） | `app_settings_json` + 启用已有 `pet_set_click_through` | 随时可在设置切回默认自由模式 |
| **M2** | **轻养成数值与行为充能** | 4 维克制数值：`饱食 / 心情 / 精力 (0–100)` + `等级 / 亲密 Bond / 小鱼干`；通过 ZMemo 记待办、勾完成、番茄专注、零权限鼠标活跃度与外部 Hook 无痛充能，每满一轮掉落桌面盲盒 | `pet_rpg_json` + `data/pet/rewards.json` | 关闭「轻养成展示」即可退回纯桌宠体验 |
| **M3** | **陪跑番茄专注** | 25 / 45 分钟（或自定义）轻量计时，专注期间宠物进入专属安静陪伴态，结束后发高额小鱼干/经验与连击加成；支持拖文字到宠物身上快速记一条 ZMemo 待办 | `pet_rpg_json` + 复用 ZMemo 记事接口 | 独立状态片段，可单独隐藏入口 |
| **M4** | **精选零食、桌面小摆件与后期自动化** | 保留免费基础小饼干兜底；小铺可用小鱼干兑换精选零食（最爱冻干/咖啡/幸运饼干）、**桌面小摆件**（咖啡杯/小盆栽/小纸箱/夜灯/书本，适配小满实拍不 P 脸）与 3 件自动化设施（自动喂食器 / 招财小盆栽 / 寻宝幸运符） | 外置 `data/pet/items.json` + 独立 `PropOverlay` 图层 | 改 JSON 即可增删道具/摆件，零代码改动 |
| **M5** | **挂机探险与故事明信片** | 消耗精力派宠物外出 15 / 30 / 60 分钟（或桌面边缘出差），跨重启自动结算，带回小鱼干、随机摆件/纪念品和一张带趣味文案的**探险明信片**，收进回忆墙 | 外置 `data/pet/expeditions.json` + `pet_rpg_json.postcards` | 改 JSON 即可扩充探险路线与故事库 |
| **M6** | **多 Agent 并发工作流 Hook（纯内存 0 写盘）** | 默认关闭（0 线程、0 CPU、0 写盘）；开启后启动极轻本地回环 HTTP（`127.0.0.1:<端口>`，事件阻塞等待、空闲 0% CPU），全部 Agent 状态**纯内存 `HashMap` 聚合（0 字节磁盘写入）**，支持最多 16 个并发 Agent 按优先级点名提示（`needs_attention > error > success(短暂庆祝) > running/coding/thinking > idle`），10 分钟无心跳自动惰性过期，`success` 按 `agentId+eventId` 幂等防刷奖 | 独立轻量监听器 `pet_hook.rs` + `pet-hub` 实时 Agent 状态列表（一键复制 `curl` 脚本） | 设置内一键启停，完全解耦 |
| **M7** | **轻系统感知与低频微事件** | 可选久坐连肝提醒（60/90 分钟温和气泡）、可选 CPU 高负载/低电量表情（15s 低频采样，默认关闭）、可控频率桌面微事件（静默/低频/活跃：闪光小鱼干、抱书阅读、节日小贴纸） | 外置 `data/pet/micro_events.json` | 各自独立开关，关闭即 0 采样 |
| **M8** | **按需面板 `pet-hub` & 扩展插槽** | 关闭即销毁（0 常驻内存）的独立窗口（520×600，跟随 9 套皮肤），4 个清晰分页：`状态与番茄` / `小铺与摆件` / `探险明信片` / `联动与存档`；抽象 `DialogueProvider` 接口预留未来接入大模型 | 独立入口 `hub.html`，不污染 `pet.html` 体积 | 未来加新分页（如进化/图鉴/微游戏）直接挂 Tab |

---

## 四、玩法与架构详细流程图（6 张）

### 图 1：核心轻养成闭环总览（纯零权限）

```mermaid
flowchart LR
    subgraph Sources["日常真实行为（100% 零系统隐私权限）"]
        S1["ZMemo 记待办 / 勾完成 / 全清"]
        S2["陪跑番茄专注 25 / 45 分钟"]
        S3["全局鼠标活跃度（零权限计数）"]
        S4["外部 AI Agent / 脚本 Hook（可选）"]
    end

    subgraph Engine["轻养成数值核心（全物种共享 · 零死亡惩罚）"]
        E1["行为充能进度（满 500 结算 / 满 3000 掉盲盒）"]
        E2["亲密度 Bond（只增不减 · 镜像旧好感）"]
        E3["小鱼干 Coins"]
        E4["饱食 / 心情 / 精力（离线不扣饱食）"]
    end

    subgraph Play["轻互动与长线情绪价值"]
        P1["即时陪伴：动作 / 气泡 / 三餐小碗 / 庆祝"]
        P2["差异化投喂（保留免费小饼干兜底）"]
        P3["挂机探险 15 / 30 / 60 分钟"]
        P4["故事明信片墙 & 陪伴统计"]
        P5["桌面小摆件 & 轻光环（小满无损）"]
        P6["后期自动化：自动喂食器 / 招财小盆栽 / 幸运符"]
    end

    S1 --> E1
    S1 --> P1
    S2 --> E2
    S2 --> E3
    S2 --> P1
    S3 --> E1
    S4 --> P1
    S4 -->|"success 奖励"| E2
    S4 -->|"success 奖励"| E3

    E1 --> E2
    E1 --> E3
    E1 -->|"桌面盲盒"| P5
    E4 -->|"心情>=80 元气+25%"| E2
    E4 -->|"消耗精力"| P3
    P3 --> E3
    P3 --> P4
    P3 --> P5

    E3 --> P2
    E3 --> P5
    E3 --> P6
    P2 --> E4
    P6 -.->|"饱食<30自动喂食 / 定时滴小鱼干"| E4
    P6 -.->|"定时产出"| E3
```

---

### 图 2：防打扰 4 态与桌面栖息空间状态机

```mermaid
stateDiagram-v2
    [*] --> Normal: 启动（默认延续原配置）

    state Normal {
        [*] --> FreeRoam: 自由栖息 + 爬窗 / 跳便签（默认现状）
        FreeRoam --> BottomStrip: 切换「底部微活动带」
        BottomStrip --> FreeRoam: 切回「自由栖息」
    }

    Normal --> Ghost: 切「半透明防误触」（开启鼠标穿透）
    Normal --> Hidden: 切「专注隐身」（隐藏窗口并停渲染）
    Normal --> Muted: 切「静音模式」（关闭气泡与音效）
    Normal --> AutoSleep: 外部全屏应用 / 锁屏 / 久不操作

    Ghost --> Normal: 托盘右键 / 全局快捷键一键恢复
    Hidden --> Normal: 托盘右键 / 全局快捷键一键恢复
    Muted --> Normal: 右键菜单 / 托盘菜单恢复
    AutoSleep --> Normal: 退出全屏 / 唤醒自动恢复
```

---

### 图 3：事件与交互优先级仲裁流程（零打扰保障）

```mermaid
flowchart TD
    In["任意宠物事件 / 定时唤醒"] --> C0{"处于 专注隐身 / 外部全屏 / 锁屏？"}
    C0 -->|"是"| R0["停止渲染与轮询（0% CPU，延期重试）"]
    C0 -->|"否"| C1{"用户正在 拖拽 / 点击 / 打开右键菜单？"}
    C1 -->|"是"| R1["最高优先级：立即响应用户手势"]
    C1 -->|"否"| C2{"ZMemo 到点提醒卡片正在显示？"}
    C2 -->|"是"| R2["优先联动提醒卡片，屏蔽自主与微事件"]
    C2 -->|"否"| C3{"8 秒内 ZMemo 正在打字或处于引导中？"}
    C3 -->|"是"| R3["仅安静敲字同步，屏蔽气泡/捣乱/走动"]
    C3 -->|"否"| C4{"番茄专注 / 外部 Agent Hook 处于活跃态？"}
    C4 -->|"是"| R4["呈现专注陪伴 / Hook 对应姿态（超时自动回落）"]
    C4 -->|"否"| C5{"命中 生日/纪念日/三餐小碗/久坐提醒？"}
    C5 -->|"是"| R5["按现有优先级展示（不重复、无惩罚）"]
    C5 -->|"否"| R6["执行常规自主行为：散步 / 物种习性 / 低频微事件"]
```

---

### 图 4：现有手势零破坏与新交互入口流转图

```mermaid
flowchart TD
    User["用户与桌面宠物交互"] --> G1["单击 / 5 连击"]
    User --> G2["双击"]
    User --> G3["慢速来回抚摸 >=0.8s"]
    User --> G4["左键拖拽拎起抛投"]
    User --> G5["拖放文本到宠物身上"]
    User --> G6["右键点击宠物"]
    User --> G7["托盘右键 / 全局快捷键"]

    G1 --> O1["保留现有渐进 5 连击（小满仍禁打滚）+ 充能"]
    G2 --> O2{"设置「双击动作」"}
    O2 -->|"默认：丢毛线球"| O2A["保留现有毛线球玩法"]
    O2 -->|"可选：打开养成中心"| O2B["打开按需 pet-hub 窗口"]
    O2 -->|"可选：番茄专注"| O2C["快速开始/查看番茄钟"]
    O2 -->|"可选：防打扰切换"| O2D["切换半透明穿透 / 正常"]

    G3 --> O3["保留现有呼噜/傲娇规则 + 增加心情与亲密（带上限）"]
    G4 --> O4["保留现有 60fps 阻尼荡摆 + 重力抛投"]
    G5 --> O5["快速创建一条 ZMemo 待办并触发庆祝"]

    G6 --> MTop["顶部 5 格紧凑胶囊：喂食 / 专注 / 探险 / 养成中心 / 防打扰"]
    G6 --> MOld["下方紧凑分组：完整保留原有全部 11 项桌面菜单 / 8 项窗内菜单"]

    MTop -->|"养成中心"| Hub["按需打开 pet-hub（关闭即销毁，0 常驻内存）"]
    G7 -->|"一键切换/找回"| Focus["在正常 / 半透明穿透 / 专注隐身间安全往返"]
```

---

### 图 5：挂机探险、自动喂食器与多 Agent 并发 Hook 时序图

```mermaid
sequenceDiagram
    participant A1 as Agent A（如后端服务）
    participant A2 as Agent B（如 ZMemo 打包）
    participant Hook as 本地 HTTP 127.0.0.1（纯内存 · 0写盘）
    participant Engine as Rust 宠物引擎（聚合仲裁器）
    participant Store as SQLite sync_meta（脏标记节流落盘）
    participant UI as 桌宠窗口 / pet-hub

    rect rgb(235, 245, 255)
        Note over A1,UI: 场景 A：挂机探险（跨重启自动结算）
        A1->>Engine: 用户派出探险 30 分钟（扣精力，记 end_at_ms）
        Engine->>Store: 写入 pet_rpg_json.activeExpedition
        Engine->>UI: 宠物切入出差/边缘挂机状态
        Note over Engine: 即使中途重启或休眠，唤醒后对比当前时间 >= end_at_ms
        Engine->>Engine: 按 expeditions.json 抽选小鱼干 + 摆件/纪念品 + 明信片
        Engine->>Store: 写回奖励与明信片记录
        Engine->>UI: 宠物欢快返回，弹出明信片领取提示
    end

    rect rgb(240, 252, 244)
        Note over A1,UI: 场景 B：后期自动喂食器（防疲惫）
        Engine->>Engine: 在线饱食缓慢降至 < 30（离线绝不扣）
        Engine->>Engine: 检测到已拥有自动喂食器且库存有口粮
        Engine->>Store: 消耗 1 份口粮，恢复饱食并节流存盘
        Engine->>UI: 播放轻嚼动画 + 简短气泡（不打断打字）
    end

    rect rgb(255, 248, 236)
        Note over A1,UI: 场景 C：多 Agent 并发 Hook（纯内存本地 HTTP · 0 磁盘写入 + 优先级仲裁）
        A1->>Hook: POST /pet-hook {agentId: "backend", state: "coding", label: "后端服务"}
        A2->>Hook: POST /pet-hook {agentId: "zmemo", state: "running", label: "ZMemo打包"}
        Hook->>Engine: 事件驱动唤醒，纯内存 HashMap 聚合 2 个活跃 Agent（上限 16）
        Engine->>UI: 保持搬砖姿态，气泡「2 个 Agent 正在并行干活…」
        A1->>Hook: POST /pet-hook {agentId: "backend", state: "needs_attention", note: "方案待确认"}
        Engine->>Engine: 仲裁：needs_attention 优先于 Agent B 的 running
        Engine->>UI: 举牌点名提醒「[后端服务] 方案待确认 · 另有 1 个干活中」
        A2->>Hook: POST /pet-hook {agentId: "zmemo", state: "success", eventId: "r-012"}
        Engine->>Engine: 按 agentId+eventId 幂等发奖（仅内存累加），短暂庆祝 6s 后继续显示待确认
        Note over Store: 全程 0 字节写盘；累计奖励随 5~10 分钟节流周期或退出时合并落盘
        Note over Engine,UI: 单个 Agent 超过 10 分钟无心跳自动惰性过期；全部结束才回落 idle
    end
```

#### 多 Agent 并发 Hook 协议与聚合细则（零伤盘版）
- **纯内存传输（绝不写盘、绝不互相覆盖）**：采用 `127.0.0.1:47891`（端口被占自动顺延并在 `pet-hub` 显示）极轻本地 HTTP（仅绑定本机回环，校验无跨域 `Origin` + 本地随机 Token `X-ZMemo-Token`，防浏览器 CSRF），所有 Agent 状态直接存在 Rust 内存 `HashMap`（最多 16 槽，单条请求 `<2KB`）。**全程 0 字节磁盘写入、0 目录轮询**；无请求时监听线程阻塞在内核 `accept`，**空闲 0% CPU**；默认关闭时不启监听线程。
- **标准 JSON 字段**：`agentId`（唯一标识）、`label`（短展示名，如 `后端服务`）、`state`（7 态枚举）、`note`（可选短提示，截断至 28 字）、`eventId`（可选，用于 `success` 奖励幂等去重）、`ttlSec`（可选超时秒数，默认 600s、上限 3600s，防止长编译/训练任务被误判过期）；`POST` 一次仅 ~1ms，`curl` / 任意脚本跨 macOS & Windows 通用。
- **聚合优先级**：`needs_attention`（等你拍板） > `error`（报错提醒） > `success`（刚完成，短暂庆祝 6 秒） > `running / coding / thinking`（干活中） > `idle`（全部空闲或全部超时）。
- **防刷与隐私**：`success` 同 `agentId + eventId` 只发 1 次奖（内存环形去重 64 条）并受每小时上限保护；不记录代码/对话正文，所有状态仅驻留本机内存（重启自然清空）；`pet-hub` 的「外部联动」页展示全部活跃 Agent 卡片列表，支持手动「结束/清除」与一键复制 `curl` / Agent 通用接入提示词。

---

### 轻养成数值与经济平衡草案（待确认）
- **日常无痛产出预期**：正常办公一天（记/勾待办 + 1~2 个番茄专注 + 零权限鼠标活跃 + 1~2 次探险）约得 **120~220 小鱼干**。
- **消费与解锁节奏**：精选零食 `15~40` 小鱼干；桌面小摆件 `80~200` 小鱼干（1~2 天稳定解锁一件）；自动化设施 `300~600` 小鱼干（第 3~7 天自然解锁自动喂食器/招财小盆栽/寻宝幸运符，从照顾期过渡到轻松收菜期）。
- **三维衰减与恢复（惰性时间戳计算，平时 0 写盘）**：
  - 饱食 `0..100`：仅在线 `-6/小时`，离线不扣、归零绝不死亡；免费小饼干 `+25` 饱食兜底；
  - 精力 `0..100`：探险消耗（15m 耗 20 / 30m 耗 35 / 60m 耗 60），待机与**离线均自动恢复 `+15/小时`**；
  - 心情 `0..100`：基础 `60`，抚摸/爱吃零食/番茄拉至 `≥80` 触发「元气状态（小鱼干 & 经验 +25%）」。
- **番茄 × 备忘录联动**：支持绑定一条未完成待办，结束时宠物弹窗气泡提示一键勾选完成；提前中止零惩罚（满 5 分钟按比例给鼓励小鱼干）；「仅窗口内模式」下养成、番茄、探险、盲盒、多 Agent 气泡同样可用。

---

### 图 6：可插拔模块架构与持久化 ER 图

```mermaid
erDiagram
    APP_SETTINGS_JSON ||--o{ PET_ENGINE : "配置与模块开关（全部向后兼容）"
    PET_AFFECTION_SCORE ||--|| PET_RPG_JSON : "首次迁移继承，后续持续反向镜像 min(100, bond)"
    PET_MEMORY_JSON ||--o{ PET_ENGINE : "按物种独立：生日/到家日/30天活跃/三餐防重"
    PET_RPG_JSON ||--o{ PET_ENGINE : "全物种共享：schemaVersion=1 轻养成存档"
    EXTERNAL_JSON_TABLES ||--o{ PET_ENGINE : "只读外置配置：items / expeditions / micro_events"

    APP_SETTINGS_JSON {
        string petId "原有"
        string petMode "原有"
        string petSize "原有"
        bool petInteractive "原有"
        bool petMischiefEnabled "原有"
        bool petRoutineEnabled "原有"
        string petDesktopZoneMode "新增：free | bottom-strip"
        int petStripWidthPct "新增：30..100"
        string petStripAlign "新增：left | center | right"
        string petFocusMode "新增：normal | ghost | hidden | muted"
        string petDoubleClickAction "新增：ball | hub | pomodoro | ghost"
        bool petHookEnabled "新增：默认 false"
        bool petSystemMetricsEnabled "新增：默认 false"
        string petEventFrequency "新增：off | low | active"
        int petSedentaryMinutes "新增：0=关闭 | 60 | 90"
    }

    PET_RPG_JSON {
        int schemaVersion "1（支持未来自动升级）"
        int level "等级"
        int xp "当前经验"
        int bond "亲密度（只增不减）"
        int coins "小鱼干"
        int hunger "饱食 0..100（零死亡）"
        int moodScore "心情 0..100（>=80 元气+25%）"
        int energy "精力 0..100"
        int chargeProgress "行为充能计数"
        int pendingBoxes "待开桌面盲盒数"
        json inventory "食物/道具/摆件/自动化设施库存"
        json activeProps "已摆放桌面小摆件（最多2个）"
        json activeExpedition "进行中的探险（含结束时间戳）"
        json postcards "探险故事明信片记录"
        json stats "累计专注分钟/探险次数/盲盒数"
    }

    EXTERNAL_JSON_TABLES {
        json items_json "零食 / 摆件 / 自动化设施定义"
        json expeditions_json "探险时长 / 奖励池 / 故事文案模板"
        json micro_events_json "低频随机微事件与节日彩蛋"
    }
```

---

## 五、分期实施与验收路线图（P0-A → P0-B → P1 → P2）

> 严格遵守：**先治本降耗，再叠新玩法；每期独立可编译、独立验收、附带存量回归清单 + 双端空闲/交互 CPU、内存与写盘次数自检**；未获你每期确认不越步开发。

### P0-A｜双端极致降耗与 WindowServer / DWM 治本清零 + 零伤盘性能诊断（最高前置）
- **改动范围**：
  - Rust：`window/sticky_input.rs`（macOS 普通便签去除全局 `MouseMoved` 监听、仅穿透速记栏节流 + 边沿查 `windowNumberAtPoint`）、`window/pet.rs`（智能闲置深睡 + 活力档位、地面安静/休眠 0 窗口枚举、追鼠标退避、精准 `emit_to`、漫步 30fps 自适应）、`platform/macos.rs`（缓存 PID 忽略表、普通便签/提醒卡 `.shadow(false)`）、`platform/windows.rs`（纯位移 `SWP_NOSIZE` 快速路径）、`window/sticky.rs`（拖拽坐标 500ms 防抖合并写盘）、`db/schema.rs`（WAL `PRAGMA synchronous = NORMAL`）、`diagnostics.rs`（纯内存原子性能计数器 + 阈值异常日志 + 导出报告「资源与磁盘健康摘要」）。
  - Frontend：`skins.css` / `StickyApp.svelte` / `DesktopPetApp.svelte` / `ReminderApp.svelte`（消除原生毛玻璃 + CSS `backdrop-filter` 双重模糊与 `blur(0px)` 泄漏、去掉桌宠气泡模糊、修复提醒卡常亮）、`XiaomanSprite.svelte` & `renderer.ts`（闲置微动作降频至 20–40s、折叠/切物种/隐身彻底释放 WebGL 上下文与纹理）、`SkinDecorations.svelte` / `SkinHeaderAccent.svelte` / `PetSvgLayer.svelte`（消除三重 `drop-shadow` 与常驻 `will-change`，休眠真正卸载 GPU 合成层）。
- **P0-A 硬验收红线（macOS + Windows 双端）**：
  1. 存量视觉与交互无损（所有皮肤、便签悬停恢复透明、桌宠移动/爬窗/小满表现正常）；
  2. 空闲挂机 30 分钟以上：`zmemo` + `WebKit.GPU`/`WebView2 GPU` + 桌宠 `WebContent` 均趋近 **0% CPU**，无妙控板/鼠标卡顿，**WindowServer / DWM 零额外推高**；
  3. 空闲挂机期间导出诊断报告显示：**SQLite 写盘增量 = 0 次（0 字节）、窗口枚举增量 = 0 次**；拖拽便签一次仅产生 1 次坐标落盘；
  4. 导出诊断日志能清晰展示双端运行健康摘要且绝不含便签正文。

### P0-B｜轻养成底座 + 防打扰 4 态 + 底部微活动带 + 番茄专注（绑定待办）
- **改动范围**：
  - Rust：`db/models.rs`、`db/repository.rs`、`window/pet_rpg.rs`（新增全物种共享 `pet_rpg_json` 与惰性时间戳结算 + 5~10m 脏标记节流落盘）、`window/pet_physics.rs`（底部微活动带约束）、`window/pet.rs`（接入 4 态防打扰 + `pet_set_click_through` 缓存、锁屏/休眠零权限挂起、自适应退避零权限鼠标充能/盲盒/番茄专注）、`platform/tray.rs`（托盘菜单一键切换/找回防打扰状态；全局快捷键默认留空防撞键）、`commands/pet.rs`、`data/pet/items.json`。
  - Frontend：`src/entries/hub/`（独立 `hub.html`，关闭即 `destroy()` 0 常驻内存，Windows 沿用 `async fn + spawn_blocking` 防 WebView2 死锁，CSS 严格兼容 Safari 15）、`DesktopPetApp.svelte` & `PetCompanion.svelte`（全桌面与窗内双模式对齐、顶部 5 格胶囊 + 完整保留旧菜单、静置盲盒提示、番茄绑定待办、拖文字记待办、自定义双击）、`SettingsPopover.svelte`。
- **数据兼容**：自动从 `pet_affection_score` 初始化 `pet_rpg_json.bond` 并保持双写镜像；新增设置字段全部默认值兼容。
- **P0-B 验收点**：
  1. 存量回归：4 物种渲染（含小满禁打滚）、爬窗/跳便签/抛球/摸头/三餐小碗/纪念日/窗口内穿梭 100% 正常；
  2. 防打扰 4 态（含隐身 0% CPU/GPU）可从右键/托盘/抽屉安全往返；
  3. 底部微活动带与自由栖息切换平滑无瞬移，双端跨 DPI 正常；
  4. 记待办、勾完成、番茄专注（含绑定待办一键勾选）、零权限鼠标活跃可稳定充能并掉落静置盲盒；
  5. 关闭 `pet-hub` 后进程/内存彻底回收，空闲 0 写盘、~0% CPU。

### P1｜挂机探险明信片 + 桌面小摆件 & 后期自动化 + 外部 Agent Hook
- **改动范围**：
  - Rust：`window/pet_expedition.rs`（15/30/60m 探险计时与跨重启结算，惰性时间对比 0 写盘）、`window/pet_hook.rs`（默认关闭 0 线程；开启后启动纯内存 `127.0.0.1` 本地 HTTP，0 字节写盘、0 目录轮询，最多 16 个并发 Agent 优先级聚合仲裁、10 分钟单 Agent 惰性超时与 `eventId` 幂等防刷）、`window/pet_rpg.rs`（自动喂食器 / 招财小盆栽 / 寻宝幸运符惰性结算）、`data/pet/expeditions.json`。
  - Frontend：`src/lib/pet/PetPropOverlay.svelte`（独立小摆件与轻光环层，严格不破坏小满实拍脸部与 SVG 变形）、`pet-hub` 开放完整「探险明信片」墙与「外部联动」多 Agent 实时状态板（含一键复制接入脚本与清理过期状态）、右键快速喂食可选库存高级零食（无库存自动回落免费小饼干）。
- **P1 验收点**：
  1. 派出探险后重启应用仍能按时间准确结算并生成明信片；
  2. 饱食 `<30` 且有自动喂食器和口粮时自动喂食；无口粮时不报错不惩罚；
  3. 并发向 `127.0.0.1` Hook 接口推送 3 个不同 Agent 的状态（如 A `needs_attention` + B `coding` + C `success`），全程 0 字节写盘、互不覆盖、正确点名优先提醒 A、B 干活时不会误回落 `idle`，且 C 的 `success` 仅幂等发奖一次；
  4. 小满摆放咖啡杯/小盆栽/纸箱等摆件观感自然、不遮挡实拍主体。

### P2｜轻系统感知 + 低频微事件 + `DialogueProvider` 插件槽 + 存档备份还原
- **改动范围**：
  - Rust：可选低频系统状态采样（CPU >75% 持续过热 / 低电量 <20%，15s 采样且默认关闭、全屏暂停）、久坐连肝提醒（60/90m 配置）、可控频率微事件调度器（`data/pet/micro_events.json`）、存档导出/校验还原命令（仅导出宠物数据，绝不含便签正文）。
  - Frontend：抽象 `DialogueProvider` 接口（默认 `LocalRuleDialogueProvider`，注入饱食/心情/探险经历/陪伴天数上下文，预留未来接入大模型）；`pet-hub` 补齐「陪伴统计」与「一键备份/还原宠物存档」。
- **P2 验收点**：
  1. 系统监控关闭时 0 额外轮询；开启后全屏/休眠自动暂停；
  2. 微事件「静默 / 低频 / 活跃」切换即时生效，打字/全屏/提醒时绝不打扰；
  3. 宠物存档导出→还原无损且与 ZMemo 便签数据完全隔离；
  4. 全套存量回归清单 + 空闲/交互 CPU 内存自检通过。

---

## 六、后续随时增减模块指南（预留扩展点）
如果你将来某天想在 B 档基础上再加回 C 档的玩法，这套架构已预留好零重构接缝：
- **想加更多零食/摆件/探险故事**：直接编辑 `items.json` / `expeditions.json`，零代码改动。
- **想加「7 日性格分支进化 / 矢量换装 / 15 秒微游戏」**：直接以独立模块挂载到 `pet-hub` 新分页与 `pet_rpg_json`（升级 `schemaVersion: 2` 自动迁移），不影响已有存档。
- **想接大模型和宠物聊天**：只需实现一个 `LlmDialogueProvider` 替换默认 `LocalRuleDialogueProvider`，自动拿到宠物当前饱食、心情、刚探险回来的明信片记忆作为上下文。
