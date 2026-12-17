<script lang="ts">
  import { ICONS } from '../../../lib/components/icons';
  import type { AppSettingsDto, DockSide, PlatformKind } from '../../../lib/ipc/types';

  export type OnboardingStep = 1 | 2 | 3 | 4 | 5;

  export interface SpotlightRect {
    left: number;
    top: number;
    width: number;
    height: number;
    radius: number;
    pointerX?: number;
  }

  interface Props {
    step: OnboardingStep;
    spotlight: SpotlightRect | null;
    shellWidth: number;
    shellHeight: number;
    dockSide: DockSide;
    settings: AppSettingsDto;
    feedback: string | null;
    canGoNext: boolean;
    hasTargetNote: boolean;
    step2AlreadyDone: boolean;
    hasSampleNote: boolean;
    sampleNoteTitle: string | null;
    userNoteTitle: string | null;
    hasPetVisible: boolean;
    petCenterX: number | null;
    onprev: () => void;
    onnext: () => void;
    onskip: () => void;
    onfillexample: () => void;
    oncreatepractice: () => Promise<void>;
    onfinish: (keepPracticeNote: boolean) => Promise<void>;
  }

  let {
    step,
    spotlight,
    shellWidth,
    shellHeight,
    dockSide,
    settings,
    feedback,
    canGoNext,
    hasTargetNote,
    step2AlreadyDone,
    hasSampleNote,
    sampleNoteTitle,
    userNoteTitle,
    hasPetVisible,
    petCenterX,
    onprev,
    onnext,
    onskip,
    onfillexample,
    oncreatepractice,
    onfinish
  }: Props = $props();

  const TOTAL_STEPS = 5;
  const CARD_SIDE_INSET = 12;
  const CARD_GAP = 12;

  let finishing = $state(false);
  let creatingPractice = $state(false);

  function formatShortcutDisplay(rawShortcut: string, platform: PlatformKind): string {
    const raw = (rawShortcut || 'Alt+Space').trim();
    const tokens = raw
      .split('+')
      .map((t) => t.trim())
      .filter(Boolean);
    if (tokens.length === 0) {
      return platform === 'macos' ? '⌥Space' : 'Alt+Space';
    }
    if (platform === 'macos') {
      const mapped = tokens.map((token) => {
        const lower = token.toLowerCase();
        if (lower === 'alt' || lower === 'option') return '⌥';
        if (
          lower === 'commandorcontrol' ||
          lower === 'cmdorctrl' ||
          lower === 'command' ||
          lower === 'cmd' ||
          lower === 'meta' ||
          lower === 'super'
        ) {
          return '⌘';
        }
        if (lower === 'shift') return '⇧';
        if (lower === 'control' || lower === 'ctrl') return '⌃';
        return token;
      });
      return mapped.join('');
    }
    return tokens
      .map((token) => {
        const lower = token.toLowerCase();
        if (lower === 'commandorcontrol' || lower === 'cmdorctrl' || lower === 'control' || lower === 'ctrl') {
          return 'Ctrl';
        }
        if (lower === 'option' || lower === 'alt') return 'Alt';
        if (lower === 'shift') return 'Shift';
        if (lower === 'super' || lower === 'meta' || lower === 'cmd' || lower === 'command') {
          return 'Win';
        }
        return token;
      })
      .join('+');
  }

  const shortcutDisplay = $derived(
    formatShortcutDisplay(settings.globalShortcut, settings.resolvedPlatform)
  );

  const edgeSideLabel = $derived(dockSide === 'left' ? '左' : '右');

  const safeW = $derived(Math.max(280, shellWidth || 348));
  const safeH = $derived(Math.max(360, shellHeight || 580));
  const petCalloutLeft = $derived(
    petCenterX !== null ? Math.max(60, Math.min(safeW - 60, Math.round(petCenterX))) : null
  );

  const hole = $derived.by(() => {
    if (!spotlight) return null;
    const left = Math.max(0, Math.min(safeW - 8, spotlight.left));
    const top = Math.max(0, Math.min(safeH - 8, spotlight.top));
    const right = Math.max(left + 8, Math.min(safeW, spotlight.left + spotlight.width));
    const bottom = Math.max(top + 8, Math.min(safeH, spotlight.top + spotlight.height));
    return {
      left,
      top,
      right,
      bottom,
      width: right - left,
      height: bottom - top,
      radius: spotlight.radius,
      pointerX: spotlight.pointerX ?? left + (right - left) / 2
    };
  });

  // Place card below spotlight by default; flip above spotlight when target sits in the lower half.
  const cardPlacement = $derived.by(() => {
    const estCardHeight = step === 5 ? 250 : 178;
    if (!hole) {
      return {
        placement: 'center' as const,
        top: Math.max(56, Math.round((safeH - estCardHeight) / 2)),
        bottom: null as number | null,
        arrowDir: 'none' as const,
        arrowLeft: 28
      };
    }

    const spaceBelow = safeH - hole.bottom - CARD_GAP - 12;
    const spaceAbove = hole.top - CARD_GAP - 12;
    const putAbove = spaceBelow < estCardHeight && spaceAbove > spaceBelow;

    const cardWidth = Math.max(180, safeW - CARD_SIDE_INSET * 2);
    const rawArrow = Math.round(hole.pointerX - CARD_SIDE_INSET - 6);
    const arrowLeft = Math.max(18, Math.min(cardWidth - 30, rawArrow));

    if (putAbove) {
      const bottom = Math.max(12, Math.round(safeH - hole.top + CARD_GAP));
      return {
        placement: 'above' as const,
        top: null as number | null,
        bottom,
        arrowDir: 'down' as const,
        arrowLeft
      };
    }

    const top = Math.max(
      12,
      Math.min(safeH - 120, Math.round(hole.bottom + CARD_GAP))
    );
    return {
      placement: 'below' as const,
      top,
      bottom: null as number | null,
      arrowDir: 'up' as const,
      arrowLeft
    };
  });

  const stepTitle = $derived.by(() => {
    if (step === 1) return '记一条待办';
    if (step === 2) return '完成一条';
    if (step === 3) return '把便签钉到桌面';
    if (step === 4) return `收到屏幕${edgeSideLabel}边，再叫出来`;
    return '全部学会啦';
  });

  async function handleFinishClick(keepPractice: boolean): Promise<void> {
    if (finishing) return;
    finishing = true;
    try {
      await onfinish(keepPractice);
    } finally {
      finishing = false;
    }
  }

  async function handleCreatePracticeClick(): Promise<void> {
    if (creatingPractice) return;
    creatingPractice = true;
    try {
      await oncreatepractice();
    } finally {
      creatingPractice = false;
    }
  }
</script>

<div class="onboarding-layer" role="dialog" aria-label="入门指引">
  <!-- 4-segment real cutout scrim so the target control stays 100% clickable -->
  {#if hole}
    <div
      class="scrim-part"
      style={`top:0;left:0;right:0;height:${hole.top}px;`}
      aria-hidden="true"
    ></div>
    <div
      class="scrim-part"
      style={`top:${hole.bottom}px;left:0;right:0;bottom:0;`}
      aria-hidden="true"
    ></div>
    <div
      class="scrim-part"
      style={`top:${hole.top}px;left:0;width:${hole.left}px;height:${hole.height}px;`}
      aria-hidden="true"
    ></div>
    <div
      class="scrim-part"
      style={`top:${hole.top}px;left:${hole.right}px;right:0;height:${hole.height}px;`}
      aria-hidden="true"
    ></div>

    <div
      class="spotlight-ring"
      style={`left:${hole.left}px;top:${hole.top}px;width:${hole.width}px;height:${hole.height}px;border-radius:${hole.radius}px;`}
      aria-hidden="true"
    ></div>
  {:else}
    <div class="scrim-part is-full" aria-hidden="true"></div>
  {/if}

  <!-- Floating Coach Card (never covers the spotlighted target) -->
  <div
    class="onboarding-card"
    style={cardPlacement.top !== null
      ? `top:${cardPlacement.top}px;`
      : cardPlacement.bottom !== null
        ? `bottom:${cardPlacement.bottom}px;`
        : undefined}
  >
    {#if cardPlacement.arrowDir === 'up'}
      <div
        class="card-arrow is-up"
        style={`left:${cardPlacement.arrowLeft}px;`}
        aria-hidden="true"
      ></div>
    {:else if cardPlacement.arrowDir === 'down'}
      <div
        class="card-arrow is-down"
        style={`left:${cardPlacement.arrowLeft}px;`}
        aria-hidden="true"
      ></div>
    {/if}

    <!-- Top Progress Bar + Step Counter + Skip -->
    <div class="onboarding-topbar">
      <div class="progress-wrap" aria-label={`第 ${step} 步，共 ${TOTAL_STEPS} 步`}>
        <div class="progress-dots">
          {#each [1, 2, 3, 4, 5] as idx (idx)}
            <span
              class="progress-dot"
              class:is-current={step === idx}
              class:is-passed={step > idx}
            ></span>
          {/each}
        </div>
        <span class="progress-label">{step} / {TOTAL_STEPS}</span>
      </div>

      {#if step < 5}
        <button type="button" class="skip-btn" onclick={onskip}>跳过</button>
      {/if}
    </div>

    <!-- Step Heading & Human Copy -->
    <div class="step-body">
      <div class="step-title">{stepTitle}</div>

      {#if feedback}
        <div class="feedback-pill" role="status" aria-live="polite">
          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" aria-hidden="true">
            <path
              d="M3.2 8.2 6.5 11.5 12.8 4.8"
              stroke="currentColor"
              stroke-width="2"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
          <span>{feedback}</span>
        </div>
      {:else if step === 1}
        <p class="step-desc">
          在亮起的输入框写一句待办，按 <kbd class="shortcut-kbd">Enter</kbd> 就能存下。
        </p>
        <div class="helper-row">
          <button type="button" class="chip-btn" onclick={onfillexample}>
            帮我填一句示例
          </button>
        </div>
      {:else if step === 2}
        {#if hasTargetNote}
          {#if step2AlreadyDone}
            <p class="step-desc">
              这条待办已经划掉啦！可直接点下方「下一步」，或再点左侧圆圈取消勾选重新体验。
            </p>
          {:else}
            <p class="step-desc">
              点亮起那条左侧的小圆圈，体验一下顺手划掉待办。
            </p>
          {/if}
        {:else}
          <p class="step-desc">
            先生成一条示例待办来练手（不会动你原有的待办），再点左侧圆圈划掉它。
          </p>
          <div class="helper-row">
            <button
              type="button"
              class="chip-btn is-accent"
              disabled={creatingPractice}
              onclick={() => void handleCreatePracticeClick()}
            >
              {creatingPractice ? '生成中…' : '生成一条示例待办'}
            </button>
          </div>
        {/if}
      {:else if step === 3}
        {#if hasTargetNote}
          <p class="step-desc">
            点右侧亮起的「撕出」图标，把这条便签独立钉在桌面上对照看。
          </p>
        {:else}
          <p class="step-desc">
            先生成一条示例便签来练手（不会动你原有的待办），再试着钉到桌面。
          </p>
          <div class="helper-row">
            <button
              type="button"
              class="chip-btn is-accent"
              disabled={creatingPractice}
              onclick={() => void handleCreatePracticeClick()}
            >
              {creatingPractice ? '生成中…' : '生成一条示例便签'}
            </button>
          </div>
        {/if}
      {:else if step === 4}
        <p class="step-desc">
          点右上角亮起的收起按钮，抽屉会缩成贴边细条。
        </p>
        <p class="step-sub">
          鼠标碰一下屏幕{edgeSideLabel}边，或按 <kbd class="shortcut-kbd">{shortcutDisplay}</kbd> 就能叫回来。
        </p>
      {:else}
        <div class="summary-list">
          <div class="summary-item">
            <span class="summary-badge">⋯</span>
            <div class="summary-copy">
              <strong>右上角更多菜单</strong>：换 9 套皮肤、改快捷键/停靠边、随时重看指引
            </div>
          </div>
          <div class="summary-item">
            <span class="summary-badge is-paw" aria-hidden="true">
              <svg viewBox="0 0 16 16" width="13" height="13" fill="currentColor">
                <path d={ICONS.paw} />
              </svg>
            </span>
            <div class="summary-copy">
              <strong>桌面宠物</strong>：{hasPetVisible
                ? '就在底部陪你，点击可互动，偏好设置里可换或关闭'
                : '在「偏好设置 → 桌面宠物」可随时开启或挑选喜欢的宠物'}
            </div>
          </div>
        </div>
      {/if}
    </div>

    <!-- Step Footer Navigation -->
    {#if step === 5}
      <div class="finish-actions">
        {#if hasSampleNote}
          <div class="practice-choice-note">
            刚才的示例便签{sampleNoteTitle
              ? `「${sampleNoteTitle.length > 16 ? `${sampleNoteTitle.slice(0, 16)}…` : sampleNoteTitle}」`
              : ''}：
          </div>
          <button
            type="button"
            class="primary-btn"
            disabled={finishing}
            onclick={() => void handleFinishClick(false)}
          >
            {finishing ? '处理中…' : '清理示例便签，开始使用'}
          </button>
          <div class="finish-secondary-row">
            <button
              type="button"
              class="ghost-btn"
              disabled={finishing}
              onclick={onprev}
            >
              上一步
            </button>
            <button
              type="button"
              class="secondary-btn"
              disabled={finishing}
              onclick={() => void handleFinishClick(true)}
            >
              保留这条便签
            </button>
          </div>
        {:else}
          {#if userNoteTitle}
            <div class="practice-choice-note">
              刚才记下的「{userNoteTitle.length > 16
                ? `${userNoteTitle.slice(0, 16)}…`
                : userNoteTitle}」已保留在清单中。
            </div>
          {/if}
          <div class="finish-secondary-row">
            <button
              type="button"
              class="ghost-btn"
              disabled={finishing}
              onclick={onprev}
            >
              上一步
            </button>
            <button
              type="button"
              class="primary-btn is-flex"
              disabled={finishing}
              onclick={() => void handleFinishClick(true)}
            >
              {finishing ? '进入中…' : '开始使用'}
            </button>
          </div>
        {/if}
      </div>
    {:else}
      <div class="card-nav">
        {#if step > 1}
          <button type="button" class="ghost-btn" onclick={onprev}>上一步</button>
        {:else}
          <span class="nav-hint">动手试一下会自动继续</span>
        {/if}

        {#if canGoNext}
          <button type="button" class="secondary-btn is-accent-text" onclick={onnext}>
            下一步
          </button>
        {/if}
      </div>
    {/if}
  </div>

  {#if step === 5 && hasPetVisible}
    <div
      class="pet-callout"
      style={petCalloutLeft !== null
        ? `left:${petCalloutLeft}px;right:auto;transform:translateX(-50%);`
        : undefined}
      aria-hidden="true"
    >
      宠物在这儿 ↓
    </div>
  {/if}
</div>

<style>
  .onboarding-layer {
    position: absolute;
    inset: 0;
    z-index: 30;
    pointer-events: none;
  }

  .scrim-part {
    position: absolute;
    background: rgba(10, 14, 24, 0.44);
    pointer-events: auto;
  }

  .scrim-part.is-full {
    inset: 0;
  }

  .spotlight-ring {
    position: absolute;
    z-index: 31;
    border: 2px solid var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft), 0 6px 20px rgba(0, 0, 0, 0.2);
    pointer-events: none;
    transition: left 160ms ease, top 160ms ease, width 160ms ease, height 160ms ease;
  }

  .onboarding-card {
    position: absolute;
    left: 12px;
    right: 12px;
    z-index: 33;
    pointer-events: auto;
    border-radius: 13px;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(22px);
    backdrop-filter: blur(22px);
    border: 1px solid var(--border-outer);
    box-shadow: var(--shadow-popover);
    padding: 12px 13px;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .card-arrow {
    position: absolute;
    width: 11px;
    height: 11px;
    background: var(--bg-popover);
    transform: rotate(45deg);
    pointer-events: none;
  }

  .card-arrow.is-up {
    top: -6px;
    border-left: 1px solid var(--border-outer);
    border-top: 1px solid var(--border-outer);
  }

  .card-arrow.is-down {
    bottom: -6px;
    border-right: 1px solid var(--border-outer);
    border-bottom: 1px solid var(--border-outer);
  }

  .onboarding-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .progress-wrap {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  .progress-dots {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .progress-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--border-outer);
    opacity: 0.55;
    transition: width 160ms ease, background-color 160ms ease, opacity 160ms ease;
  }

  .progress-dot.is-passed {
    background: var(--accent);
    opacity: 0.6;
  }

  .progress-dot.is-current {
    width: 16px;
    background: var(--accent);
    opacity: 1;
  }

  .progress-label {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .skip-btn {
    border: 0;
    background: transparent;
    color: var(--text-muted);
    font-size: 11.5px;
    padding: 2px 6px;
    border-radius: 6px;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .skip-btn:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .step-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .step-title {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--text-primary);
    line-height: 1.3;
  }

  .step-desc {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-secondary);
  }

  .step-sub {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.48;
    color: var(--text-muted);
  }

  .shortcut-kbd {
    display: inline-block;
    margin: 0 2px;
    padding: 1px 5px;
    border-radius: 5px;
    border: 1px solid var(--border-outer);
    background: var(--bg-chip);
    color: var(--text-primary);
    font-family: inherit;
    font-size: 11px;
    font-weight: 600;
    line-height: 1.35;
  }

  .helper-row {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
  }

  .chip-btn {
    border: 1px solid var(--border-subtle);
    border-radius: 999px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 11px;
    padding: 3px 9px;
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background-color 140ms ease;
  }

  .chip-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .chip-btn.is-accent {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  .feedback-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: 8px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    font-weight: 600;
  }

  .summary-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
    margin-top: 1px;
  }

  .summary-item {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 7px 8px;
    border-radius: 9px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
  }

  .summary-badge {
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .summary-badge.is-paw {
    font-size: 11px;
  }

  .summary-copy {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--text-secondary);
  }

  .summary-copy strong {
    color: var(--text-primary);
    font-weight: 600;
  }

  .card-nav {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-top: 2px;
    border-top: 1px solid var(--border-subtle);
  }

  .nav-hint {
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .ghost-btn {
    border: 0;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11.5px;
    padding: 4px 8px;
    border-radius: 7px;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .ghost-btn:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .secondary-btn {
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 11.5px;
    font-weight: 500;
    padding: 5px 10px;
    border-radius: 8px;
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background-color 140ms ease;
  }

  .secondary-btn:hover {
    border-color: var(--accent);
    color: var(--accent);
  }

  .secondary-btn.is-accent-text {
    color: var(--accent);
    border-color: var(--accent);
    background: var(--accent-soft);
    font-weight: 600;
  }

  .finish-actions {
    display: flex;
    flex-direction: column;
    gap: 7px;
    margin-top: 2px;
  }

  .practice-choice-note {
    font-size: 11px;
    color: var(--text-muted);
    line-height: 1.4;
  }

  .finish-secondary-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .primary-btn {
    width: 100%;
    border: 0;
    border-radius: 9px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 12px;
    font-weight: 600;
    padding: 8px 12px;
    cursor: pointer;
    transition: opacity 140ms ease;
  }

  .primary-btn.is-flex {
    flex: 1;
    width: auto;
  }

  .primary-btn:hover {
    opacity: 0.92;
  }

  .primary-btn:disabled,
  .secondary-btn:disabled,
  .ghost-btn:disabled,
  .chip-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .pet-callout {
    position: absolute;
    right: 14px;
    bottom: 84px;
    z-index: 33;
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 10.5px;
    font-weight: 600;
    line-height: 1.3;
    white-space: nowrap;
    width: max-content;
    max-width: calc(100% - 24px);
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.24);
    pointer-events: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .spotlight-ring,
    .progress-dot,
    .skip-btn,
    .chip-btn,
    .ghost-btn,
    .secondary-btn,
    .primary-btn {
      transition-duration: 0ms;
    }
  }
</style>
