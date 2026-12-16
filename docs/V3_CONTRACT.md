# ZMemo V3 Shared Upgrade Contract

This document freezes the exact cross-layer DTOs, Tauri IPC commands, events, and behavior invariants shared across the 3 parallel V3 workers (`v3-rust-core`, `v3-ui-compose-rich`, `v3-ui-desktop-pet`).

---

## 1. Frameless Unfocused Pinned Quick Compose (`targetType === "compose"`)

- In `StickyApp.svelte` (`isComposeMode`), track `composeHovered` + `composeFocused` + `skinPickerOpen`.
- `composeChromeVisible = composeHovered || composeFocused || skinPickerOpen`.
- **Unfocused & unhovered (`!composeChromeVisible`)**:
  - Outer `.sticky-card.is-compose-card` renders with completely transparent background, no outer border, no outer shadow, and hides `SkinDecorations`.
  - `.compose-toolbar` smoothly fades to `opacity: 0; pointer-events: none;`.
  - `.compose-input-row` displays as a self-contained floating glass pill (`background: var(--bg-popover)`, crisp `1px solid var(--border-shell)`, soft drop shadow).
  - If `showWindowPet` is active, `PetCompanion` (`context="compose"`) smoothly shifts downward (`composeCompact={true}`) so the pet perches directly on top of `.compose-input-row` instead of floating in mid-air.
- **Hovered, focused, or skin picker open (`composeChromeVisible`)**:
  - Outer frosted capsule and top micro-toolbar fade smoothly in (`150ms`), and the peeking pet lifts smoothly onto the capsule roof.

---

## 2. Edge-Only Magnetic Docking vs Free-Floating Drawer

### 2.1 `DrawerStateDto` (camelCase JSON)
```ts
export interface DrawerStateDto {
  collapsed: boolean;
  pinned: boolean;
  docked: boolean;       // NEW: true when edge-docked, false when freely floating on screen
  dockSide: 'left' | 'right';
  sleeping: boolean;
}
```
- Rust `DrawerStateDto` adds `#[serde(default = "default_true")] pub docked: bool`.
- Default on startup: `docked = true` (snapped to saved `dockSide`).

### 2.2 Drag-Drop & Auto-Collapse Semantics
- During `drawer_drag_move`:
  - `compute_dock_proximity` checks distance to safe outer screen edges (`DOCK_PROXIMITY_THRESHOLD = 56.0` logical px, never inter-monitor seams).
  - Emits `zmemo://dock-proximity` (`strength > 0` only within `<= 56px`).
- On `drawer_drag_end`:
  - If dropped within **`<= 56.0` logical px** of a safe outer edge:
    - `docked = true`, updates `dock_side` to that safe edge, smoothly animates flush to that screen edge (`0.18s`), persists `dock_side`, emits `zmemo://dock-proximity { snapped: true }`.
  - If dropped **farther than `56.0` logical px** from every safe outer edge (anywhere in the middle of primary or external monitor):
    - `docked = false` (Free-floating mode).
    - Keeps the drawer **right where the user dropped it**, softly clamped inside that monitor's work area (`clamp_floating_drawer_to_monitor`) so it is never lost offscreen — NEVER snaps or jumps to an edge.
    - Emits `zmemo://dock-proximity { side, strength: 0.0, snapped: false }` and `zmemo://drawer-state { docked: false, ... }`.
- When `!drawerState.docked` (Free-floating):
  - `DrawerApp.svelte::handleDrawerLeave()` MUST NOT auto-collapse on mouse leave.
  - Clicking the header collapse button (`drawer_collapse`) explicitly re-docks (`docked = true`) onto the nearest safe outer edge of the drawer's current monitor (`resolve_drag_drop_dock`), persists `dock_side`, and collapses to the 6px strip.
  - `drawer_expand` / `drawer_expand_at_cursor`: when already expanded and floating (`!collapsed && !docked`), shows & focuses in place without snapping; when collapsed, expands on cursor monitor (`docked = true`).

---

## 3. High-Emotional-Value, Fullscreen Cross-Screen & ZMemo-Aware Desktop Pet

### 3.1 `AppSettingsDto` & `UpdateSettingsInput` Extension
```ts
petMischiefEnabled: boolean; // default: true (persisted in app_settings_json)
```
- Persisted `pet_affection_score` (`i64`, `0..=100`, default `20`) stored in SQLite `sync_meta` table under key `'pet_affection_score'`.

### 3.2 `DesktopPetStateDto` Extension (camelCase JSON)
```ts
export type PetMoodKind = 'happy' | 'cozy' | 'needy' | 'mischief' | 'sleepy' | 'excited';
export type PetBubbleKind = 'chat' | 'note' | 'care' | 'mischief';
export type ZMemoPerchKind = 'compose' | 'list' | 'note' | 'group' | 'drawer';

export interface DesktopPetStateDto {
  x: number;
  y: number;
  facing: 'left' | 'right';
  surface: PetSurfaceKind;
  pose: DesktopPetPose;
  anim: string;
  chasingCursor: boolean;
  sleeping: boolean;
  bubbleText: string | null;
  ballActive: boolean;
  ballX: number;
  ballY: number;
  mood: PetMoodKind;                      // NEW
  affection: number;                      // NEW (0..=100)
  bubbleKind: PetBubbleKind;              // NEW
  anchoredZmemoType: ZMemoPerchKind | null; // NEW
}
```

### 3.3 `DesktopPetAction` Extension (`pet_trigger_action`)
Existing actions preserved: `'petted' | 'click' | 'ball' | 'wander' | 'sit' | 'climb-nearest' | 'return-to-window'`.
New actions added:
- `'feed'` — feeds pet a snack (happy munch animation, affection +4, cozy/happy mood, warm thank-you bubble).
- `'jump-to-zmemo'` — launches parabolic jump arc onto an open ZMemo pinned Compose bar, Sticky, or expanded Drawer (or friendly fallback bubble if none open).
- `'mischief-now'` — immediately triggers a playful Desktop Goose-inspired mischief move (cursor peek, healing mini-note, or squatting on an open ZMemo window) so users can experience it anytime.
- `'climb-edge'` — launches Shimeji vertical climb along the nearest monitor outer edge (works cleanly in Fullscreen Spaces with zero floating windows).

### 3.4 Fullscreen Cross-Screen & ZMemo Playground Mechanics
- **macOS Fullscreen Overlay**: `configure_desktop_pet_window` elevates `desktop-pet` to `NSStatusWindowLevel` (`25`, above `NSFloatingWindowLevel` stickies and fullscreen app toolbars), sets `CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, `setHidesOnDeactivate(false)`, `setExcludedFromWindowsMenu(true)`, `setHasShadow(false)`, `setOpaque(false)`.
- **Windows Fullscreen Overlay**: `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `HWND_TOPMOST` Z-order bump so clicking/dragging never steals focus.
- **ZMemo Window Discovery**: Rust collects all open ZMemo `sticky-*` windows (with exact `target_type`) and expanded `drawer` as high-priority perches.
  - For `compose` stickies, the visual perch top edge adjusts accurately (`y + 52.0` when unfocused frameless input pill, `y + 28.0` when focused capsule) so paws rest cleanly on the visible bar!
  - Dragging/dropping, jumping, or wandering onto any ZMemo window anchors the pet (`anchoredZmemoType = Some(kind)`), tracks window movement, reacts to `typing`/`note-added`/`note-completed` signals while perched, and falls gently if the window closes.
- **2-Stage Idle Mischief & Emotional Care (Zero Idle CPU via `Condvar`)**:
  - Time-of-day greetings & ~40-minute focus care reminder (`bubbleKind = "care"`).
  - When `pet_mischief_enabled` and idle >= 6 min without interaction:
    - Stage 1 (`mood = "needy"`, `bubbleKind = "mischief"`): hops/walks near cursor at safe offset (`~64px`) asking for head pats.
    - Stage 2 (`mood = "mischief"`, 90s later if still ignored): picks one of 3 gentle pranks (brief cursor nudge beside pointer, healing mini-note `bubbleKind = "note"`, or jumping onto an open ZMemo compose/sticky).
  - Petting, clicking, feeding, or completing a todo immediately calms mischief, increases `affection`, and persists it to `sync_meta`.
- **Zero-CPU Invariant**: All resting/bubble animations in `PetSprite.svelte` & `DesktopPetApp.svelte` remain strictly finite (no infinite idle animations); Rust `controller_loop` sleeps on `Condvar::wait_timeout` when idle (`0.0%` CPU).

---

## 4. Lightweight Rich-Text Notes (Sticky + Drawer + Markdown Export)

- Stored directly in existing `notes.content` (`TEXT`) as sanitized lightweight HTML. Plain-text notes remain 100% backwards-compatible.
- Strict client-side DOM sanitizer (`src/lib/utils/richtext.ts`):
  - Whitelisted tags: `b`, `strong`, `i`, `em`, `u`, `s`, `del`, `code`, `blockquote`, `ul`, `ol`, `li`, `br`, `p`, `div`, `mark`, `span`.
  - Whitelisted inline styles: `color` (hex/rgb safe check) on `span`, `font-size` (`11px`, `12.5px`, `15px`) on `span`, `background-color` (safe pastel highlight) on `mark`/`span`.
  - Strips all scripts, event attributes (`on*`), links with `javascript:`, unknown tags/styles.
- Reusable `src/lib/components/RichNoteEditor.svelte` wired into both `StickyApp.svelte` (`targetType === 'note'`) and `TodoItem.svelte` (expanded detail area).
- Rust `render_markdown_export` in `src-tauri/src/db/repository.rs` converts rich HTML tags cleanly into readable Markdown (`**bold**`, `*italic*`, `~~strike~~`, `` `code` ``, `- list`, `> quote`), while JSON export preserves raw `content`.

---

## 5. Strict Worker File Ownership (Zero Overlap)

- **Worker 1 (`v3-rust-core`)**: `src-tauri/**` ONLY.
- **Worker 2 (`v3-ui-compose-rich`)**: `src/lib/utils/richtext.ts`, `src/lib/components/RichNoteEditor.svelte`, `src/lib/components/icons.ts`, `src/lib/pet/PetCompanion.svelte`, `src/entries/sticky/StickyApp.svelte`, `src/entries/drawer/DrawerApp.svelte`, `src/entries/drawer/components/TodoItem.svelte`, `src/entries/drawer/components/SettingsPopover.svelte`.
- **Worker 3 (`v3-ui-desktop-pet`)**: `src/entries/pet/DesktopPetApp.svelte`, `src/entries/pet/pet.css`, `src/lib/pet/PetSprite.svelte`, `src/lib/pet/species.ts`, `src/lib/pet/lines.ts`.
- **Shared Contract (frozen before branching)**: `docs/V3_CONTRACT.md`, `src/lib/ipc/types.ts`, `src/lib/ipc/mock.ts`.
