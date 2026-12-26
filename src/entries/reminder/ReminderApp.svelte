<script lang="ts">
  import SkinDecorations from '../../lib/components/SkinDecorations.svelte';
  import TodoCheckbox from '../../lib/components/TodoCheckbox.svelte';
  import { ICONS } from '../../lib/components/icons';
  import {
    completeReminderNote,
    detectInitialPlatform,
    dismissReminder,
    emitPetSignal,
    getReminderState,
    getSettings,
    isTauriRuntime,
    onReminderState,
    onSettingsChanged,
    resizeReminderWindow,
    startReminderDrag,
    updateNote
  } from '../../lib/ipc';
  import type {
    AppSettingsDto,
    ReminderCardItemDto,
    ReminderCardStateDto,
    UnlistenFn
  } from '../../lib/ipc/types';
  import {
    applyAppearanceAttributes,
    applySkinAttributes,
    playSkinSound,
    resolveSkinId
  } from '../../lib/skins';
  import { formatShortDateTime } from '../../lib/utils/format';

  const MAX_VISIBLE_ITEMS = 4;
  const SNOOZE_MINUTES = 10;
  const IDLE_SLEEP_DELAY_MS = 6000;
  const runtimeKind = isTauriRuntime() ? 'tauri' : 'browser';

  let settings = $state<AppSettingsDto>({
    skinId: 'auto',
    resolvedPlatform: detectInitialPlatform(),
    dockSide: 'right',
    hoverExpandDelayMs: 180,
    leaveCollapseDelayMs: 450,
    autoArchiveDoneHours: 24,
    globalShortcut: 'Alt+`',
    soundEnabled: false,
    contentProtected: false,
    showInDockOrTaskbar: true,
    customStickerDataUrl: null,
    customStickerLabel: null,
    onboardingDone: true,
    petId: 'auto',
    petInteractive: true,
    petMode: 'in-window',
    petSize: 'auto',
    petMischiefEnabled: true,
    autoCheckUpdates: true,
    updateCheckIntervalMinutes: 10,
    autoInstallUpdates: false,
    launchAtLogin: false,
    fontSizePx: 13,
    listDensity: 'comfortable',
    reminderAutoDismissSeconds: 0
  });

  let items = $state<ReminderCardItemDto[]>([]);
  let lastRevision = -1;
  let loaded = $state(false);
  let busyNoteIds = $state<Record<string, boolean>>({});
  let snoozing = $state(false);
  let dismissing = $state(false);
  let cardEl = $state<HTMLElement | null>(null);
  let lastReportedHeight = 0;

  // Sleep & focus state for 0% idle CPU/GPU when a reminder card sits unattended
  let docHidden = $state(typeof document !== 'undefined' ? document.hidden : false);
  let winBlurred = $state(typeof document !== 'undefined' ? !document.hasFocus() : false);
  let cardHovered = $state(false);
  let settleSleeping = $state(false);
  let sleepTimer: ReturnType<typeof setTimeout> | null = null;
  let autoDismissTimer: ReturnType<typeof setTimeout> | null = null;
  let autoDismissKey = '';
  let autoDismissRemainingMs = 0;
  let autoDismissStartedAt = 0;

  const isSleeping = $derived(docHidden || (settleSleeping && winBlurred && !cardHovered));
  const itemIdsKey = $derived(items.map((item) => item.id).join(','));
  const autoDismissSeconds = $derived.by(() => {
    const raw = settings.reminderAutoDismissSeconds;
    return typeof raw === 'number' && Number.isFinite(raw) && raw > 0 ? Math.round(raw) : 0;
  });
  const resolvedSkin = $derived(resolveSkinId(settings.skinId, settings.resolvedPlatform));
  const isSingle = $derived(items.length === 1);
  const singleItem = $derived(items.length === 1 ? items[0] : null);
  const visibleItems = $derived(items.slice(0, MAX_VISIBLE_ITEMS));
  const overflowCount = $derived(Math.max(0, items.length - MAX_VISIBLE_ITEMS));
  const headingText = $derived(
    items.length > 1 ? `有 ${items.length} 件事到点了` : '到点提醒'
  );

  function wakeCard(): void {
    settleSleeping = false;
    if (sleepTimer) {
      clearTimeout(sleepTimer);
      sleepTimer = null;
    }
  }

  function applyIncomingState(next: ReminderCardStateDto): void {
    if (next.revision < lastRevision) return;
    lastRevision = next.revision;
    items = next.items;
    loaded = true;
    wakeCard();
  }

  $effect(() => {
    if (docHidden) {
      if (sleepTimer) {
        clearTimeout(sleepTimer);
        sleepTimer = null;
      }
      settleSleeping = true;
      return;
    }
    if (!winBlurred || cardHovered) {
      wakeCard();
      return;
    }
    if (settleSleeping || sleepTimer) return;
    sleepTimer = setTimeout(() => {
      sleepTimer = null;
      if (winBlurred && !cardHovered) {
        settleSleeping = true;
      }
    }, IDLE_SLEEP_DELAY_MS);
  });

  $effect(() => {
    if (typeof document === 'undefined') return;
    applySkinAttributes(document.documentElement, {
      skinId: resolvedSkin,
      sleeping: isSleeping,
      runtime: runtimeKind,
      platform: settings.resolvedPlatform
    });
  });

  $effect(() => {
    applyAppearanceAttributes({
      fontSizePx: settings.fontSizePx,
      listDensity: settings.listDensity
    });
  });

  function stopAutoDismissTimer(recordElapsed: boolean): void {
    if (autoDismissTimer) {
      clearTimeout(autoDismissTimer);
      autoDismissTimer = null;
    }
    if (recordElapsed && autoDismissStartedAt > 0) {
      const elapsed = Math.max(0, Date.now() - autoDismissStartedAt);
      autoDismissRemainingMs = Math.max(0, autoDismissRemainingMs - elapsed);
      autoDismissStartedAt = 0;
    }
  }

  // Single finite auto-dismiss timer: pauses remaining ms on hover, resumes remainder on leave,
  // and only resets when the reminder item ID set or autoDismissSeconds setting changes.
  $effect(() => {
    const seconds = autoDismissSeconds;
    const key = itemIdsKey;
    const hovered = cardHovered;
    const hidden = docHidden;
    const isDismissing = dismissing;

    const cycleKey = seconds > 0 && key ? `${seconds}:${key}` : '';
    if (cycleKey !== autoDismissKey) {
      stopAutoDismissTimer(false);
      autoDismissKey = cycleKey;
      autoDismissRemainingMs = seconds > 0 && key ? seconds * 1000 : 0;
      autoDismissStartedAt = 0;
    } else if (autoDismissTimer) {
      stopAutoDismissTimer(true);
    }

    if (!cycleKey || hovered || hidden || isDismissing) {
      return;
    }

    const waitMs = Math.max(50, autoDismissRemainingMs);
    autoDismissStartedAt = Date.now();
    autoDismissTimer = setTimeout(() => {
      autoDismissTimer = null;
      autoDismissStartedAt = 0;
      autoDismissRemainingMs = 0;
      if (!cardHovered && !dismissing && items.length > 0) {
        void handleDismiss();
      }
    }, waitMs);

    return () => {
      stopAutoDismissTimer(true);
    };
  });

  $effect(() => {
    let active = true;
    const unlisteners: UnlistenFn[] = [];

    void (async () => {
      try {
        // Subscribe first so an update arriving while the card loads is never missed.
        const u1 = await onReminderState((nextState) => {
          applyIncomingState(nextState);
        });
        const u2 = await onSettingsChanged((nextSettings) => {
          settings = nextSettings;
        });
        if (!active) {
          u1();
          u2();
          return;
        }
        unlisteners.push(u1, u2);

        const [initialSettings, initialState] = await Promise.all([
          getSettings(),
          getReminderState()
        ]);
        if (!active) return;
        settings = initialSettings;
        applyIncomingState(initialState);
      } catch (err) {
        loaded = true;
        console.error('[ZMemo] reminder card init failed:', err);
      }
    })();

    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        event.preventDefault();
        void handleDismiss();
      }
    };
    const onBlur = (): void => {
      winBlurred = true;
    };
    const onFocus = (): void => {
      winBlurred = false;
      wakeCard();
    };
    const onVisibility = (): void => {
      docHidden = document.hidden;
    };

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('blur', onBlur);
    window.addEventListener('focus', onFocus);
    document.addEventListener('visibilitychange', onVisibility);

    return () => {
      active = false;
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('focus', onFocus);
      document.removeEventListener('visibilitychange', onVisibility);
      if (sleepTimer) {
        clearTimeout(sleepTimer);
        sleepTimer = null;
      }
      if (autoDismissTimer) {
        clearTimeout(autoDismissTimer);
        autoDismissTimer = null;
      }
      unlisteners.forEach((fn) => fn());
    };
  });

  function measureCardNaturalHeight(card: HTMLElement): number {
    const cs = getComputedStyle(card);
    let total =
      (parseFloat(cs.borderTopWidth) || 0) +
      (parseFloat(cs.borderBottomWidth) || 0) +
      (parseFloat(cs.paddingTop) || 0) +
      (parseFloat(cs.paddingBottom) || 0);
    for (const child of Array.from(card.children) as HTMLElement[]) {
      const childStyle = getComputedStyle(child);
      if (childStyle.position === 'absolute' || childStyle.position === 'fixed') {
        continue;
      }
      const mt = parseFloat(childStyle.marginTop) || 0;
      const mb = parseFloat(childStyle.marginBottom) || 0;
      const inner = child.firstElementChild as HTMLElement | null;
      if (inner && inner.classList.contains('reminder-measure-inner')) {
        const pt = parseFloat(childStyle.paddingTop) || 0;
        const pb = parseFloat(childStyle.paddingBottom) || 0;
        total += mt + mb + pt + pb + inner.offsetHeight;
      } else {
        total += mt + mb + child.offsetHeight;
      }
    }
    return Math.ceil(total);
  }

  $effect(() => {
    const el = cardEl;
    const itemCount = items.length;
    const idsKey = itemIdsKey;
    const dismissHintSec = autoDismissSeconds;
    const fontPx = settings.fontSizePx;
    const density = settings.listDensity;
    void [itemCount, idsKey, dismissHintSec, fontPx, density];
    if (!el || !isTauriRuntime() || typeof ResizeObserver === 'undefined') return;

    const syncHeight = (): void => {
      const measured = measureCardNaturalHeight(el);
      if (measured > 80 && Math.abs(measured - lastReportedHeight) >= 2) {
        lastReportedHeight = measured;
        void resizeReminderWindow(measured).catch(() => {});
      }
    };

    const rafId = requestAnimationFrame(syncHeight);
    const observer = new ResizeObserver(syncHeight);
    observer.observe(el);
    for (const inner of Array.from(el.querySelectorAll<HTMLElement>('.reminder-measure-inner'))) {
      observer.observe(inner);
    }
    return () => {
      cancelAnimationFrame(rafId);
      observer.disconnect();
    };
  });

  async function handleComplete(item: ReminderCardItemDto): Promise<void> {
    if (busyNoteIds[item.id] || snoozing || dismissing) return;
    busyNoteIds = { ...busyNoteIds, [item.id]: true };
    try {
      const updated = await completeReminderNote(item.id);
      if (updated && (updated.isDone || Boolean(updated.remindRepeat))) {
        if (settings.soundEnabled) {
          playSkinSound(resolvedSkin, 'check');
        }
        void emitPetSignal('note-completed').catch(() => {});
      }
    } catch (err) {
      console.error('[ZMemo] complete reminder note failed:', err);
    } finally {
      const next = { ...busyNoteIds };
      delete next[item.id];
      busyNoteIds = next;
    }
  }

  async function handleSnooze(targetItems: ReminderCardItemDto[]): Promise<void> {
    if (snoozing || dismissing || targetItems.length === 0) return;
    snoozing = true;
    const nextRemindAt = Date.now() + SNOOZE_MINUTES * 60_000;
    try {
      for (const item of targetItems) {
        await updateNote({
          id: item.id,
          remindAt: nextRemindAt
        });
      }
    } catch (err) {
      console.error('[ZMemo] snooze reminder failed:', err);
    } finally {
      snoozing = false;
    }
  }

  async function handleDismiss(): Promise<void> {
    if (dismissing) return;
    dismissing = true;
    stopAutoDismissTimer(false);
    autoDismissKey = '';
    autoDismissRemainingMs = 0;
    try {
      await dismissReminder();
    } catch (err) {
      console.error('[ZMemo] dismiss reminder failed:', err);
    } finally {
      dismissing = false;
    }
  }

  function handleHeaderPointerDown(event: PointerEvent): void {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('button, a, input')) return;
    void startReminderDrag().catch(() => {});
  }

  function formatCompactTime(ms: number): string {
    const label = formatShortDateTime(ms);
    if (label.startsWith('今天 ')) {
      return label.slice(3);
    }
    return label;
  }
</script>

<div class="reminder-viewport">
  <div
    bind:this={cardEl}
    class="reminder-card skin-surface"
    class:is-single={isSingle}
    class:is-multi={items.length > 1}
    role="dialog"
    tabindex="-1"
    aria-label="便签到点提醒"
    aria-live="polite"
    onpointerenter={() => {
      cardHovered = true;
    }}
    onpointerleave={() => {
      cardHovered = false;
    }}
  >
    <SkinDecorations skinId={resolvedSkin} compact={true} hideMascot={true} />

    <div
      class="reminder-header"
      class:has-washi={resolvedSkin === 'strawberry-journal'}
      role="presentation"
      onpointerdown={handleHeaderPointerDown}
    >
      <div class="header-lead">
        <span class="bell-badge" aria-hidden="true">
          <svg
            viewBox="0 0 16 16"
            width="13"
            height="13"
            fill="none"
            stroke="currentColor"
            stroke-width="1.65"
            stroke-linecap="round"
            stroke-linejoin="round"
          >
            <path d={ICONS.clock} />
          </svg>
        </span>
        <span class="header-title">{headingText}</span>
        {#if singleItem}
          <span class="single-time-pill" aria-label={`提醒时间 ${formatShortDateTime(singleItem.remindAt)}`}>
            {formatShortDateTime(singleItem.remindAt)}
          </span>
        {/if}
      </div>

      <button
        type="button"
        class="icon-close-btn"
        aria-label="关闭提醒卡片"
        title="知道了（Esc）"
        disabled={dismissing}
        onclick={() => void handleDismiss()}
      >
        <svg
          viewBox="0 0 16 16"
          width="12"
          height="12"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          aria-hidden="true"
        >
          <path d={ICONS.close} />
        </svg>
      </button>
    </div>

    {#if singleItem}
      <div class="single-body zm-scroll">
        <div class="single-body-inner reminder-measure-inner">
          {#if singleItem.groupName}
            <div class="group-tag">
              <span
                class="group-dot"
                style={`background:${singleItem.groupColor ?? 'var(--accent)'}`}
                aria-hidden="true"
              ></span>
              <span class="group-name">{singleItem.groupName}</span>
            </div>
          {/if}
          <p class="single-title" title={singleItem.title}>{singleItem.title}</p>
        </div>
      </div>

      <footer class="card-actions is-single-actions">
        <button
          type="button"
          class="action-btn is-primary"
          aria-label={`完成便签：${singleItem.title}`}
          disabled={Boolean(busyNoteIds[singleItem.id]) || snoozing || dismissing}
          onclick={() => void handleComplete(singleItem)}
        >
          完成
        </button>
        <button
          type="button"
          class="action-btn is-secondary"
          aria-label="10 分钟后再叫我"
          disabled={Boolean(busyNoteIds[singleItem.id]) || snoozing || dismissing}
          onclick={() => void handleSnooze([singleItem])}
        >
          10 分钟后再叫我
        </button>
        <button
          type="button"
          class="action-btn is-ghost"
          aria-label="知道了，关闭提醒卡片"
          disabled={dismissing}
          onclick={() => void handleDismiss()}
        >
          知道了
        </button>
      </footer>
    {:else if items.length > 1}
      <div class="multi-list zm-scroll" role="list" aria-label="到点便签列表">
        <div class="multi-list-inner reminder-measure-inner">
          {#each visibleItems as item (item.id)}
            <div class="reminder-row" role="listitem">
              <div class="row-check">
                <TodoCheckbox
                  checked={false}
                  skinId={resolvedSkin}
                  disabled={Boolean(busyNoteIds[item.id]) || snoozing || dismissing}
                  ariaLabel={`完成便签：${item.title}`}
                  ontoggle={() => void handleComplete(item)}
                />
              </div>
              <div class="row-main">
                {#if item.groupColor}
                  <span
                    class="row-group-dot"
                    style={`background:${item.groupColor}`}
                    aria-hidden="true"
                  ></span>
                {/if}
                <span class="row-title" title={item.title}>{item.title}</span>
              </div>
              <span class="row-time" title={formatShortDateTime(item.remindAt)}>
                {formatCompactTime(item.remindAt)}
              </span>
            </div>
          {/each}
        </div>
      </div>

      {#if overflowCount > 0}
        <div class="overflow-hint" aria-label={`还有 ${overflowCount} 条提醒`}>
          还有 {overflowCount} 条
        </div>
      {/if}

      <footer class="card-actions is-multi-actions">
        <button
          type="button"
          class="action-btn is-secondary"
          aria-label="全部 10 分钟后再叫我"
          disabled={snoozing || dismissing}
          onclick={() => void handleSnooze(items)}
        >
          10 分钟后再叫我
        </button>
        <button
          type="button"
          class="action-btn is-primary"
          aria-label="知道了，关闭提醒卡片"
          disabled={dismissing}
          onclick={() => void handleDismiss()}
        >
          知道了
        </button>
      </footer>
    {:else if loaded}
      <div class="empty-state">
        <p class="empty-text">这些提醒都处理好啦</p>
      </div>
    {/if}

    {#if autoDismissSeconds > 0 && items.length > 0}
      <div class="auto-dismiss-hint">未操作将在 {autoDismissSeconds} 秒后自动收起</div>
    {/if}
  </div>
</div>

<style>
  .reminder-viewport {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: stretch;
    justify-content: stretch;
    font-family: var(--font-sans);
    color: var(--text-primary);
  }

  :global(html[data-runtime="browser"]) .reminder-viewport {
    padding: 28px;
    align-items: center;
    justify-content: center;
  }

  .reminder-card {
    position: relative;
    width: 100%;
    height: 100%;
    max-height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    outline: none;
    background-color: var(--bg-shell);
    background-image: var(--bg-shell-image);
    border: 1px solid var(--border-shell);
    border-radius: var(--radius-shell);
    box-shadow: var(--shadow-shell);
    animation: zm-reminder-in 200ms cubic-bezier(0.22, 1, 0.36, 1) 1 both;
  }

  /* Crisp double-hairline framing so reminder cards remain clearly defined on bright
     wallpapers even when macOS native NSWindow shadow is disabled (.shadow(false)). */
  :global(html[data-runtime="tauri"]:not([data-skin="pixel-pet"]):not([data-skin="cyber-neon"]))
    .reminder-card {
    border-color: var(--border-outer, var(--border-shell));
    box-shadow: var(--shadow-shell), inset 0 0 0 1px var(--border-shell);
  }

  :global(html[data-runtime="browser"]) .reminder-card {
    width: 344px;
    height: auto;
    max-height: 388px;
    min-height: 0;
  }

  @keyframes zm-reminder-in {
    0% {
      opacity: 0;
      transform: translate3d(0, 6px, 0) scale(0.985);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  .reminder-header {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 12px 12px 6px 14px;
    cursor: grab;
    flex-shrink: 0;
  }

  .reminder-header.has-washi {
    padding-top: 16px;
  }

  .header-lead {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1 1 auto;
  }

  .bell-badge {
    width: 22px;
    height: 22px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .header-title {
    font-size: var(--zm-font-title, 13px);
    font-weight: 600;
    color: var(--text-primary);
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .single-time-pill {
    font-size: var(--zm-font-meta, 11px);
    font-weight: 500;
    color: var(--accent);
    background: var(--accent-soft);
    padding: 2px 7px;
    border-radius: 999px;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .icon-close-btn {
    width: 24px;
    height: 24px;
    border: none;
    border-radius: 7px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    padding: 0;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .icon-close-btn:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .icon-close-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
    box-shadow: var(--focus-ring);
  }

  .single-body {
    position: relative;
    z-index: 3;
    padding: 4px 14px 12px;
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
  }

  .single-body-inner {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .group-tag {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    align-self: flex-start;
    padding: 1px 7px 1px 6px;
    border-radius: 999px;
    background: var(--bg-chip);
    font-size: var(--zm-font-meta, 11px);
    color: var(--text-secondary);
  }

  .group-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .group-name {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .single-title {
    margin: 0;
    font-size: calc(15px * var(--zm-font-scale, 1));
    line-height: 1.45;
    font-weight: 500;
    color: var(--text-primary);
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    text-overflow: ellipsis;
    overflow-wrap: anywhere;
    word-break: break-word;
    user-select: text;
    -webkit-user-select: text;
  }

  .multi-list {
    position: relative;
    z-index: 3;
    padding: 4px 10px 6px;
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
  }

  .multi-list-inner {
    display: flex;
    flex-direction: column;
    gap: var(--zm-row-gap, 2px);
  }

  .reminder-row {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: var(--zm-row-pad-y, 6px) 8px;
    border-radius: var(--row-radius, 8px);
    background-color: var(--row-bg, transparent);
    border: 1px var(--row-border-style, solid) var(--row-border, transparent);
    transition: background-color 140ms ease;
  }

  .reminder-row:hover {
    background-color: var(--row-bg-hover, var(--bg-chip));
  }

  .reminder-row + .reminder-row::before {
    content: '';
    position: absolute;
    top: -1px;
    left: 10px;
    right: 10px;
    height: 1px;
    background: var(--row-divider, var(--border-subtle));
    pointer-events: none;
  }

  .row-check {
    padding-top: 1px;
    flex-shrink: 0;
  }

  .row-main {
    display: flex;
    align-items: baseline;
    gap: 6px;
    flex: 1 1 auto;
    min-width: 0;
  }

  .row-group-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
    transform: translateY(-1px);
  }

  .row-title {
    font-size: var(--zm-font-title, 13px);
    line-height: 1.4;
    color: var(--text-primary);
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    text-overflow: ellipsis;
    overflow-wrap: anywhere;
    word-break: break-word;
    min-width: 0;
  }

  .row-time {
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.4;
    color: var(--text-muted);
    white-space: nowrap;
    flex-shrink: 0;
    padding-top: 1px;
    font-variant-numeric: tabular-nums;
  }

  .overflow-hint {
    position: relative;
    z-index: 3;
    margin: 0 14px 8px;
    font-size: var(--zm-font-meta, 11px);
    color: var(--text-secondary);
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--bg-chip);
    align-self: flex-start;
    flex-shrink: 0;
  }

  .card-actions {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 8px 12px 12px;
    border-top: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .card-actions.is-multi-actions {
    justify-content: flex-end;
  }

  .action-btn {
    border: 1px solid transparent;
    border-radius: var(--radius-card, 9px);
    padding: 6px 11px;
    font-size: var(--zm-font-body, 12px);
    font-weight: 500;
    line-height: 1.25;
    cursor: pointer;
    white-space: nowrap;
    transition: background-color 140ms ease, border-color 140ms ease, opacity 140ms ease,
      transform 100ms ease;
  }

  .action-btn:active:not(:disabled) {
    transform: scale(0.97);
  }

  .action-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .action-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
    box-shadow: var(--focus-ring);
  }

  .action-btn.is-primary {
    background: var(--accent);
    color: var(--accent-contrast);
  }

  .action-btn.is-primary:hover:not(:disabled) {
    opacity: 0.92;
  }

  .action-btn.is-secondary {
    background: var(--bg-chip);
    border-color: var(--border-subtle);
    color: var(--text-primary);
  }

  .action-btn.is-secondary:hover:not(:disabled) {
    background: var(--bg-card-hover);
  }

  .action-btn.is-ghost {
    background: transparent;
    color: var(--text-secondary);
    padding: 6px 9px;
    margin-left: auto;
  }

  .action-btn.is-ghost:hover:not(:disabled) {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .empty-state {
    position: relative;
    z-index: 3;
    padding: 20px 14px 24px;
    text-align: center;
  }

  .empty-text {
    margin: 0;
    font-size: var(--zm-font-title, 13px);
    color: var(--text-secondary);
  }

  .auto-dismiss-hint {
    position: relative;
    z-index: 3;
    padding: 0 14px 10px;
    margin-top: -4px;
    font-size: var(--zm-font-meta, 11px);
    line-height: 1.35;
    color: var(--text-muted);
    text-align: center;
    user-select: none;
    -webkit-user-select: none;
    flex-shrink: 0;
  }

  /* Skin-specific fine tuning (Safari 15 safe, zero CSS nesting) */
  :global(html[data-skin="pixel-pet"]) .reminder-card {
    border-width: 2px;
  }

  :global(html[data-skin="pixel-pet"]) .action-btn,
  :global(html[data-skin="pixel-pet"]) .bell-badge,
  :global(html[data-skin="pixel-pet"]) .single-time-pill,
  :global(html[data-skin="pixel-pet"]) .overflow-hint {
    border-radius: 3px;
  }

  :global(html[data-skin="cyber-neon"]) .reminder-card {
    border-color: rgba(31, 240, 255, 0.34);
  }

  :global(html[data-skin="cyber-neon"]) .action-btn.is-primary {
    color: #061018;
    font-weight: 600;
  }

  :global(html[data-skin="craft-paper"]) .reminder-card {
    border-color: rgba(140, 74, 39, 0.28);
  }

  @media (prefers-reduced-motion: reduce) {
    .reminder-card {
      animation: none !important;
    }

    .icon-close-btn,
    .reminder-row,
    .action-btn {
      transition: none !important;
    }

    .action-btn:active:not(:disabled) {
      transform: none !important;
    }
  }
</style>
