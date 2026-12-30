# ZMemo 本地自定义桌宠图集包规范（Custom Pet Packs）

ZMemo 支持完全离线的**本地自定义桌宠图集包**，采用**双档兼容方案**：
- **极简档（5 分钟上手）**：只需 1 张透明抠图（PNG / WebP）+ 5 行 `manifest.json`，零动画帧也能即插即用，空闲态严格 0 定时器。
- **专业档（小满级真实感）**：支持 20+ 真实动作图集（精灵表 Sprite Sheet）、脚底对齐（`groundY`）、零重影光学桥接（`smoothTransition`）、走路步频随移速自适应防滑步（`walkSpeedRef`）与静置偶发微动作（`idleMicroActions`）。

---

## 一、存放目录与导入方式

在 ZMemo 设置页「宠物 → 选择宠物 → 本地自定义图集包」中，既可以直接点击 **「导入图集包」** 选择本地文件夹导入，也可以点击 **「打开目录」** 直接将制作好的文件夹拷贝进以下目录后点 **「刷新」**：

| 平台 | 默认目录路径 |
| --- | --- |
| **macOS** | `~/Library/Application Support/com.zmemo.app/pet-packs/<pack-id>/` |
| **Windows** | `%APPDATA%\com.zmemo.app\pet-packs\<pack-id>\` |

> 目录名与 `manifest.json` 中的 `id` 需保持规范：`^[a-z0-9][a-z0-9_-]{0,47}$`，且不能与内置 ID（`auto` / `none` / `puppy` / `cat` / `pixel` / `xiaoman`）冲突。

---

## 二、5 分钟上手：极简静态单帧包

只需准备一个文件夹，例如 `my-cat/`：

```text
my-cat/
├── manifest.json
└── idle.png
```

`manifest.json` 只需 5 行：

```json
{
  "id": "my-cat",
  "name": "我家橘猫",
  "states": {
    "idle": { "src": "idle.png" }
  }
}
```

- 仅提供 `idle` 时，所有姿态（坐、趴、睡、走、摸头、爬墙等）都会自动安全回退到 `idle`，绝不报错。
- 单帧图片（`frameCount: 1`）渲染完成后**零定时器、零重绘**，空闲 CPU 占用严格接近 0%。

---

## 三、专业档：接近小满水准的 20+ 动作真实宠物包

如果想把自家猫咪/狗狗做成接近内置「小满」的细腻真实桌宠，可按精灵表网格（例如 4×2 共 8 帧、每帧 256×256 的 WebP 透明图）拆分动作：

```text
my-real-cat/
├── manifest.json
├── avatar.webp
└── sheets/
    ├── stand_idle.webp
    ├── blink_purr.webp
    ├── walk.webp
    ├── trot.webp
    ├── sleep.webp
    ├── stand_to_lie.webp
    ├── stretch.webp
    ├── groom.webp
    ├── yawn.webp
    ├── knead.webp
    ├── scratch.webp
    ├── bat_paw.webp
    ├── belly_roll.webp
    ├── pounce.webp
    ├── eat.webp
    ├── climb.webp
    ├── dangle.webp
    ├── peek.webp
    ├── alert.webp
    └── pout.webp
```

完整 `manifest.json` 示例：

```json
{
  "schemaVersion": 1,
  "id": "my-real-cat",
  "name": "团子本猫",
  "author": "YourName",
  "version": "1.0.0",
  "description": "我家 3 岁布偶猫的 20 动作实拍图集包",
  "preview": "avatar.webp",
  "defaultWidth": 140,
  "habitProfile": "cat",
  "groundY": 0.955,
  "facing": "right",
  "smoothTransition": true,
  "walkSpeedRef": 76,
  "idleMicroActions": true,
  "states": {
    "idle":         { "src": "sheets/stand_idle.webp",   "cols": 4, "rows": 2, "frameCount": 8, "fps": 4,  "loop": false },
    "stand":        { "src": "sheets/stand_idle.webp",   "cols": 4, "rows": 2, "frameCount": 8, "fps": 4,  "loop": false },
    "sit":          { "src": "sheets/sleep.webp",        "cols": 4, "rows": 2, "frameCount": 1, "fps": 4,  "loop": false },
    "lie":          { "src": "sheets/sleep.webp",        "cols": 4, "rows": 2, "frameCount": 1, "fps": 4,  "loop": false },
    "loaf":         { "src": "sheets/sleep.webp",        "cols": 4, "rows": 2, "frameCount": 4, "fps": 4,  "loop": false },
    "sleep":        { "src": "sheets/sleep.webp",        "cols": 4, "rows": 2, "frameCount": 8, "fps": 4,  "loop": false },
    "walk":         { "src": "sheets/walk.webp",         "cols": 4, "rows": 2, "frameCount": 8, "fps": 10, "loop": true  },
    "trot":         { "src": "sheets/trot.webp",         "cols": 4, "rows": 2, "frameCount": 8, "fps": 12, "loop": true  },
    "run":          { "src": "sheets/trot.webp",         "cols": 4, "rows": 2, "frameCount": 8, "fps": 14, "loop": true  },
    "happy":        { "src": "sheets/pounce.webp",       "cols": 4, "rows": 2, "frameCount": 8, "fps": 10, "loop": false },
    "worried":      { "src": "sheets/pout.webp",         "cols": 2, "rows": 2, "frameCount": 4, "fps": 6,  "loop": false },
    "climb":        { "src": "sheets/climb.webp",        "cols": 4, "rows": 2, "frameCount": 8, "fps": 9,  "loop": true  },
    "dangle":       { "src": "sheets/dangle.webp",       "cols": 2, "rows": 2, "frameCount": 4, "fps": 5,  "loop": true  },
    "fall":         { "src": "sheets/pounce.webp",       "cols": 4, "rows": 2, "frameCount": 4, "fps": 8,  "loop": true  },
    "eat":          { "src": "sheets/eat.webp",          "cols": 4, "rows": 2, "frameCount": 8, "fps": 6,  "loop": false },
    "petted":       { "src": "sheets/blink_purr.webp",   "cols": 4, "rows": 2, "frameCount": 8, "fps": 8,  "loop": false },
    "peek":         { "src": "sheets/peek.webp",         "cols": 2, "rows": 2, "frameCount": 4, "fps": 4,  "loop": false },
    "blink_purr":   { "src": "sheets/blink_purr.webp",   "cols": 4, "rows": 2, "frameCount": 8, "fps": 7,  "loop": false },
    "stand_to_lie": { "src": "sheets/stand_to_lie.webp", "cols": 4, "rows": 2, "frameCount": 8, "fps": 8,  "loop": false },
    "stretch":      { "src": "sheets/stretch.webp",      "cols": 4, "rows": 2, "frameCount": 8, "fps": 6,  "loop": false },
    "groom":        { "src": "sheets/groom.webp",        "cols": 4, "rows": 2, "frameCount": 8, "fps": 6,  "loop": false },
    "yawn":         { "src": "sheets/yawn.webp",         "cols": 4, "rows": 2, "frameCount": 8, "fps": 5,  "loop": false },
    "knead":        { "src": "sheets/knead.webp",        "cols": 4, "rows": 2, "frameCount": 8, "fps": 6,  "loop": false },
    "scratch":      { "src": "sheets/scratch.webp",      "cols": 4, "rows": 2, "frameCount": 8, "fps": 9,  "loop": false },
    "bat_paw":      { "src": "sheets/bat_paw.webp",      "cols": 4, "rows": 2, "frameCount": 8, "fps": 8,  "loop": false },
    "belly_roll":   { "src": "sheets/belly_roll.webp",   "cols": 4, "rows": 2, "frameCount": 8, "fps": 7,  "loop": false },
    "pounce":       { "src": "sheets/pounce.webp",       "cols": 4, "rows": 2, "frameCount": 8, "fps": 9,  "loop": false },
    "alert":        { "src": "sheets/alert.webp",        "cols": 2, "rows": 2, "frameCount": 4, "fps": 7,  "loop": false },
    "pout":         { "src": "sheets/pout.webp",         "cols": 2, "rows": 2, "frameCount": 4, "fps": 6,  "loop": false }
  }
}
```

---

## 四、`manifest.json` 全部字段与限制表

### 顶层字段

| 字段 | 必填 | 类型 | 默认值 | 范围 / 说明 |
| --- | --- | --- | --- | --- |
| `id` | 是 | `string` | — | `^[a-z0-9][a-z0-9_-]{0,47}$`，不得与内置 ID 重名 |
| `name` | 是 | `string` | — | 展示名称（建议 1~16 字，最长 32 字） |
| `schemaVersion` | 否 | `number` | `1` | 当前固定为 `1` |
| `author` | 否 | `string` | `null` | 作者署名 |
| `version` | 否 | `string` | `null` | 版本号（如 `"1.0.0"`） |
| `description` | 否 | `string` | `null` | 简短介绍 |
| `preview` | 否 | `string` | `states.idle.src` | 头像/预览图相对路径（推荐正方形透明图） |
| `defaultWidth` | 否 | `number` | `100` | 「宠物尺寸 = 自动」时的默认逻辑宽度，钳制在 `68 ~ 180` px |
| `habitProfile` | 否 | `"cat" \| "puppy" \| "pixel"` | `"cat"` | 决定日常习性、台词风格与投喂/小动作倾向 |
| `groundY` | 否 | `number` | `0.95` | 脚底落脚点在画布中的归一化纵坐标，钳制在 `0.50 ~ 1.00` |
| `facing` | 否 | `"right" \| "left"` | `"right"` | 原图默认朝向；朝左时渲染器会自动镜像，确保行走与转向一致 |
| `smoothTransition` | 否 | `boolean` | `true` | 开启跨状态 3 步零重影光学桥接与多帧平滑过渡（遵循系统减弱动态） |
| `walkSpeedRef` | 否 | `number` | `72` | 走路基准移速（px/s），钳制 `24 ~ 240`，按 `moveSpeed / walkSpeedRef` 动态调速防滑步 |
| `idleMicroActions` | 否 | `boolean` | `true` | 静置时每隔 18~28 秒偶发播放一次 `blink_purr / yawn / groom / stretch / scratch` |
| `states` | 是 | `Record<string, StateSpec>` | — | 至少包含 `idle` 状态 |

### 单个状态 `StateSpec` 字段

| 字段 | 必填 | 类型 | 默认值 | 范围 / 说明 |
| --- | --- | --- | --- | --- |
| `src` | 是 | `string` | — | 包内相对路径，仅支持 `.webp` / `.png` / `.svg`（禁止 `..` 与绝对路径） |
| `cols` | 否 | `number` | `1` | 精灵表列数，钳制 `1 ~ 32` |
| `rows` | 否 | `number` | `1` | 精灵表行数，钳制 `1 ~ 32` |
| `frameCount` | 否 | `number` | `cols * rows` | 有效帧数，钳制 `1 ~ cols * rows`；`frameCount === 1` 时零定时器 |
| `fps` | 否 | `number` | `8`（空闲 `4`） | 播放帧率；空闲类强钳制 `<= 5 fps`，交互/运动类强钳制 `<= 30 fps` |
| `loop` | 否 | `boolean` | `true` | 是否循环播放；`false` 时播完停在最后一帧并释放定时器 |

### 体积与文件数硬限制

| 限制项 | 上限 | 说明 |
| --- | --- | --- |
| 单包文件数 | `<= 64` | 含 `manifest.json` 与所有图片资源 |
| 单文件体积 | `<= 2 MB` | 推荐每张精灵表压为 WebP（100~300 KB） |
| 单包总体积 | `<= 16 MB` | 避免占用本地磁盘与内存 |

---

## 五、支持的 29 个动作名与智能回退链

渲染器按优先级自动匹配最贴合当前状态的动作；缺失动作时逐级回退，最终保底 `idle`：

| 场景 / 触发动作 | 状态优先级回退链 |
| --- | --- |
| 拎起悬空（`dangle` / `pickup`） | `dangle` → `fall` → `walk` → `idle` |
| 坠落 / 腾空（`fall`） | `fall` → `pounce` → `dangle` → `walk` → `idle` |
| 爬窗 / 扒边（`climb` / `mantle`） | `climb` → `walk` → `idle` |
| 探头张望（`peek` / 速记胶囊顶部） | `peek` → `sit` → `stand` → `idle` |
| 睡觉（`sleep`） | `sleep` → `lie` → `loaf` → `idle` |
| 睡前打哈欠（`sleep + yawn`） | `yawn` → `sleep` → `lie` → `loaf` → `idle` |
| 奔跑（`run`） | `run` → `trot` → `walk` → `idle` |
| 小跑（`trot`） | `trot` → `run` → `walk` → `idle` |
| 行走（`walk`） | `walk` → `trot` → `run` → `idle` |
| 摸头 / 呼噜（`petted`） | `petted` → `blink_purr` → `happy` → `sit` → `idle` |
| 伸懒腰（`stretch`） | `stretch` → `stand` → `idle` |
| 舔爪理毛（`lick-paw` / `groom`） | `groom` → `sit` → `idle` |
| 打哈欠（`yawn`） | `yawn` → `sleep` → `lie` → `idle` |
| 踩奶（`knead`） | `knead` → `loaf` → `lie` → `happy` → `idle` |
| 挠痒（`scratch`） | `scratch` → `sit` → `idle` |
| 拍球 / 拍边缘 / 打招呼（`push-ball` / `bat-edge` / `wave` / `greet`） | `bat_paw` → `happy` → `stand` → `idle` |
| 翻肚皮打滚（`roll` / `belly_roll`） | `belly_roll` → `happy` → `lie` → `idle` |
| 扑击（`pounce`） | `pounce` → `happy` → `run` → `walk` → `idle` |
| 开心跳跃 / 庆祝（`hop` / `celebrate` / `wag`） | `happy` → `pounce` → `bat_paw` → `stand` → `idle` |
| 警觉竖耳（`alert` / `perk`） | `alert` → `stand` → `sit` → `idle` |
| 委屈撇嘴（`pout` / `snub`） | `pout` → `worried` → `sit` → `idle` |
| 揣手手（`loaf` / `wait-lie`） | `loaf` → `sit` → `lie` → `idle` |
| 进食（`eat`） | `eat` → `happy` → `sit` → `idle` |
| 站姿切趴姿过渡 | 自动插入 `stand_to_lie`（若包内存在且为多帧） |

---

## 六、性能红线与安全规则

为了守住 ZMemo「桌面常驻极致低资源」硬红线，所有自定义包在加载与运行时都会自动执行以下约束：

1. **帧率硬上限**：
   - 空闲类状态（`idle` / `stand` / `sit` / `lie` / `loaf` / `sleep`）：步进间隔强钳制 `>= 200 ms`（`<= 5 fps`）。
   - 交互与运动状态（`walk` / `run` / `pounce` 等）：步进间隔强钳制 `>= 33 ms`（`<= 30 fps`）。
   - 单帧状态（`frameCount <= 1`）、窗口隐藏、锁屏或托盘休眠时：**0 定时器 / 0 重绘**。
2. **内存与图集缓存共享**：
   - 自定义图集包与内置「小满」共享全局 **最多 5 张解码图集 LRU 缓存（< 10 MB）**，切换宠物自动互斥释放；窗口休眠 5 秒或卸载时自动淘汰非核心缓存。
   - 纯 2D `<canvas>` 渲染，**零 `ctx.clip()`、零 CSS `filter` / `backdrop-filter`、零 `infinite` 动画**。
3. **路径与 SVG 安全规范**：
   - 严禁路径穿越（`..`）、绝对路径或软链接逃逸包目录。
   - 推荐使用 **WebP / PNG**。如使用 **SVG**，必须为纯静态矢量图，**严格禁止以下内容**（导入/扫描时将被拦截）：
     - `<script>` 标签与任意 `on*` 事件属性（如 `onclick`、`onload`）
     - `<foreignObject>` 与 `<iframe>`
     - `javascript:` / 外部 `http://` / `https://` 资源引用（`href` / `xlink:href` / `url(...)`）
     - SMIL 动画标签（`<animate>` / `<animateTransform>` / `<set>`）与 CSS `infinite` 动画或 `drop-shadow` / `blur` 滤镜

---

## 七、真实宠物照片抠图、底边对齐与留白避坑指南

把自家猫咪/狗狗照片做成桌宠时，最常见的问题都出在**抠图细节、脚底对齐与画布留白**，按以下清单处理可一次成型：

1. **优先用 WebP 透明图，单帧推荐 256×256 正方形**：
   - 8 帧动作拼成 `1024×512`（4 列 × 2 行）的 WebP，有损质量 82~88 即可兼顾清晰毛发与极小体积（通常仅 100~220 KB）。
2. **抠图重点检查尾巴、胡须与毛边**：
   - 自动抠图容易丢掉细尾巴或留下白边/灰边；导出前务必分别在**纯白背景**和**深黑背景**下各检查一遍，确认没有白边杂色或断尾。
3. **底边对齐（消除「脚底悬空」）**：
   - 将所有动作帧中宠物的**脚掌底端统一对齐到同一条水平基准线**（推荐画布高度的 `95%` 左右，并在 `manifest.json` 中设置 `"groundY": 0.95`）。
   - 如果图片底部本身带透明空白，导致桌宠看起来浮在空中，可适当调小 `groundY`（例如 `0.88`）或裁掉多余底部透明边。
4. **四边预留安全边距（避免大幅度动作被裁切）**：
   - 静止站姿左右与顶部至少留出 **10%~15% 透明余量**，给 `stretch`（伸懒腰）、`pounce`（扑击）、`belly_roll`（翻肚皮）等大幅度动作留足展开空间，避免在紧凑悬浮便签或最大尺寸下耳朵、尾巴被画布边缘切掉。
5. **统一朝向与比例**：
   - 同一个包内所有动作保持**一致的自然朝向**（例如全部面朝右侧，设 `"facing": "right"`）和**一致的头身比例**；切忌站姿很大、趴姿突然缩小，否则切换状态时会有明显跳变感。
6. **上线前总览抽查**：
   - 导入后建议在「桌面模式 + 大/超大尺寸」与「窗口内悬浮便签模式」下各测一遍：观察静止是否脚贴地、走路是否滑步（滑步时微调 `walkSpeedRef`）、切换姿态是否无重影。
