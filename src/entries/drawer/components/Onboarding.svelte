<script lang="ts">
  import type { AppSettingsDto, DockSide, PetId, PlatformKind } from '../../../lib/ipc/types';
  import {
    CLOUD_CAT_SVG,
    CREAMY_PUPPY_SVG,
    PET_AVATAR_CAT_SVG,
    PET_AVATAR_NONE_SVG,
    PET_AVATAR_PIXEL_SVG,
    PET_AVATAR_PUPPY_SVG,
    PIXEL_PET_SVG
  } from '../../../lib/skins/mascots';
  import type { CheckboxStyle, ConcreteSkinId } from '../../../lib/skins/types';

  interface Props {
    step: 1 | 2 | 3;
    step3Completed: boolean;
    spotlightBottom: number;
    dockSide: DockSide;
    settings: AppSettingsDto;
    skinId: ConcreteSkinId;
    onupdatesettings: (patch: Partial<AppSettingsDto>) => Promise<void>;
    onnext: () => void;
    onpracticecollapse: () => void;
    onskip: () => void;
  }

  let {
    step,
    step3Completed,
    spotlightBottom,
    dockSide,
    settings,
    skinId,
    onupdatesettings,
    onnext,
    onpracticecollapse,
    onskip
  }: Props = $props();

  interface SkinOption {
    value: string;
    previewId: ConcreteSkinId;
    label: string;
    checkboxStyle: CheckboxStyle;
    isDark: boolean | 'auto';
  }

  interface PartnerOption {
    id: Exclude<PetId, 'auto'>;
    label: string;
    avatar: string;
  }

  const PARTNER_OPTIONS: readonly PartnerOption[] = [
    { id: 'puppy', label: '小狗', avatar: PET_AVATAR_PUPPY_SVG },
    { id: 'cat', label: '奶猫', avatar: PET_AVATAR_CAT_SVG },
    { id: 'pixel', label: '像素', avatar: PET_AVATAR_PIXEL_SVG },
    { id: 'none', label: '不要伙伴', avatar: PET_AVATAR_NONE_SVG }
  ];

  const nativePreviewId = $derived<ConcreteSkinId>(
    settings.resolvedPlatform === 'windows' ? 'windows-native' : 'macos-native'
  );

  const skinOptions = $derived<readonly SkinOption[]>([
    {
      value: 'auto',
      previewId: nativePreviewId,
      label: '跟随系统原生',
      checkboxStyle: 'round',
      isDark: 'auto'
    },
    {
      value: 'creamy-puppy',
      previewId: 'creamy-puppy',
      label: '奶油线条小狗',
      checkboxStyle: 'paw',
      isDark: false
    },
    {
      value: 'aurora-glass',
      previewId: 'aurora-glass',
      label: '液态极光玻璃',
      checkboxStyle: 'round',
      isDark: true
    },
    {
      value: 'craft-paper',
      previewId: 'craft-paper',
      label: '牛皮纸极简便签',
      checkboxStyle: 'ink',
      isDark: false
    }
  ]);

  const effectivePartner = $derived.by((): Exclude<PetId, 'auto'> => {
    if (settings.petId !== 'auto') {
      return settings.petId;
    }
    if (skinId === 'creamy-puppy') return 'puppy';
    if (skinId === 'cloud-cat') return 'cat';
    if (skinId === 'pixel-pet') return 'pixel';
    return 'none';
  });

  // Static mascot illustration on left of every step; fallback to creamy puppy when 'none'
  const mascotKind = $derived<'puppy' | 'cat' | 'pixel'>(
    effectivePartner === 'none' ? 'puppy' : effectivePartner
  );

  const mascotSvg = $derived.by(() => {
    if (mascotKind === 'cat') return CLOUD_CAT_SVG;
    if (mascotKind === 'pixel') return PIXEL_PET_SVG;
    return CREAMY_PUPPY_SVG;
  });

  function formatShortcutDisplay(rawShortcut: string, platform: PlatformKind): string {
    const raw = (rawShortcut || 'Alt+Space').trim();
    const tokens = raw
      .split('+')
      .map((t) => t.trim())
      .filter(Boolean);
    if (platform === 'macos') {
      return tokens
        .map((token) => {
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
        })
        .join(' + ');
    }
    return tokens.join(' + ');
  }

  const shortcutDisplay = $derived(
    formatShortcutDisplay(settings.globalShortcut, settings.resolvedPlatform)
  );

  const step2CardTop = $derived(Math.max(108, Math.min(320, spotlightBottom + 14)));

  function isSkinSelected(opt: SkinOption): boolean {
    if (opt.value === 'auto') {
      return settings.skinId === 'auto' || settings.skinId === nativePreviewId;
    }
    return settings.skinId === opt.value;
  }

  async function pickSkin(skinValue: string): Promise<void> {
    await onupdatesettings({ skinId: skinValue });
  }

  async function pickPartner(petId: Exclude<PetId, 'auto'>): Promise<void> {
    await onupdatesettings({ petId });
  }
</script>

<div
  class="onboarding-layer"
  class:is-step-1={step === 1}
  class:is-step-2={step === 2}
  class:is-step-3={step === 3}
  role="dialog"
  aria-label="新手指引"
>
  <div class="onboarding-scrim" aria-hidden="true"></div>

  <div
    class="onboarding-card"
    class:is-spotlight-card={step === 2}
    style={step === 2 ? `top:${step2CardTop}px` : undefined}
  >
    {#if step === 2}
      <div class="spotlight-pointer" aria-hidden="true"></div>
    {/if}

    <!-- Progress dots + Skip -->
    <div class="onboarding-topbar">
      <div class="progress-dots" aria-label={`第 ${step} 步，共 3 步`}>
        {#each [1, 2, 3] as idx (idx)}
          <span
            class="progress-dot"
            class:is-current={step === idx}
            class:is-passed={step > idx}
          ></span>
        {/each}
      </div>

      {#if !step3Completed}
        <button type="button" class="skip-btn" onclick={onskip}>跳过</button>
      {/if}
    </div>

    <!-- Static mascot + speech bubble -->
    <div class="mascot-dialogue">
      <div class="onboarding-mascot" class:is-pixel={mascotKind === 'pixel'} aria-hidden="true">
        {@html mascotSvg}
      </div>

      <div class="speech-bubble">
        {#if step === 1}
          你好呀，我来帮你记小事～ 先挑个喜欢的样子吧
        {:else if step === 2}
          在这里打字，回车就存好啦
        {:else if step3Completed}
          太棒了，开始使用吧
        {:else}
          我会躲到屏幕{dockSide === 'left' ? '左' : '右'}边上，鼠标碰一下边缘我就出来，也可以按
          <kbd class="shortcut-kbd">{shortcutDisplay}</kbd>
        {/if}
      </div>
    </div>

    {#if step === 1}
      <div class="section-block">
        <div class="section-label">选一款皮肤（实时生效）</div>
        <div class="skin-mini-grid">
          {#each skinOptions as opt (opt.value)}
            <button
              type="button"
              class="skin-mini-card"
              class:is-selected={isSkinSelected(opt)}
              onclick={() => void pickSkin(opt.value)}
            >
              {#if isSkinSelected(opt)}
                <span class="mini-check-badge" aria-hidden="true">
                  <svg viewBox="0 0 12 12" width="9" height="9" fill="none">
                    <path
                      d="M2.4 6.2 4.9 8.7 9.6 3.5"
                      stroke="currentColor"
                      stroke-width="2"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                    />
                  </svg>
                </span>
              {/if}

              <div
                class="preview-stage"
                class:is-auto-theme={opt.isDark === 'auto'}
                class:is-dark-skin={opt.isDark === true}
                data-skin-preview={opt.previewId}
                aria-hidden="true"
              >
                <div class="skin-surface skin-preview-surface">
                  <div class="drawer-header preview-header">
                    <div class="drawer-hero preview-hero">
                      <span class="hero-count preview-hero-count">3</span>
                      <span class="hero-label preview-hero-label">待办</span>
                    </div>
                    <div class="preview-header-dots">
                      <span class="preview-dot is-accent"></span>
                      <span class="preview-dot"></span>
                    </div>
                  </div>
                  <div class="todo-list preview-list">
                    <div class="todo-card skin-preview-row is-preview-active">
                      <span class="preview-check" data-shape={opt.checkboxStyle}></span>
                      <span class="todo-title-text preview-line">整理今日清单</span>
                    </div>
                    <div class="todo-card skin-preview-row is-done">
                      <span class="preview-check is-checked" data-shape={opt.checkboxStyle}></span>
                      <span class="todo-title-text is-done preview-line">喝杯温水</span>
                    </div>
                  </div>
                </div>
              </div>

              <span class="skin-mini-name">{opt.label}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="section-block">
        <div class="section-label">桌面伙伴</div>
        <div class="partner-row">
          {#each PARTNER_OPTIONS as partner (partner.id)}
            <button
              type="button"
              class="partner-chip"
              class:is-selected={effectivePartner === partner.id}
              onclick={() => void pickPartner(partner.id)}
            >
              <span class="partner-avatar" aria-hidden="true">
                {@html partner.avatar}
              </span>
              <span class="partner-label">{partner.label}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="card-footer">
        <button type="button" class="primary-btn" onclick={onnext}>下一步</button>
      </div>
    {:else if step === 2}
      <div class="step2-hint">
        在上方高亮输入框里随便记一条，按 <kbd class="shortcut-kbd">Enter</kbd> 存下后自动继续
      </div>
    {:else if step === 3 && !step3Completed}
      <div class="step3-edge-note">
        收起后会缩成贴边细条，鼠标移过去会鼓起小水珠提醒待办数量
      </div>
      <div class="card-footer">
        <button type="button" class="primary-btn" onclick={onpracticecollapse}>试试看</button>
      </div>
    {:else if step === 3 && step3Completed}
      <div class="step3-done-pill">
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" aria-hidden="true">
          <path
            d="M3.2 8.2 6.5 11.5 12.8 4.8"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        <span>引导完成，即将进入抽屉</span>
      </div>
    {/if}
  </div>
</div>

<style>
  .onboarding-layer {
    position: absolute;
    inset: 0;
    z-index: 30;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 12px;
    pointer-events: none;
  }

  .onboarding-layer.is-step-3 {
    justify-content: center;
  }

  .onboarding-scrim {
    position: absolute;
    inset: 0;
    background: rgba(15, 23, 42, 0.24);
    pointer-events: auto;
  }

  .onboarding-layer.is-step-2 .onboarding-scrim {
    background: rgba(15, 23, 42, 0.46);
  }

  .onboarding-layer.is-step-3 .onboarding-scrim {
    background: rgba(15, 23, 42, 0.34);
  }

  .onboarding-card {
    position: relative;
    z-index: 33;
    pointer-events: auto;
    border-radius: 14px;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(22px);
    backdrop-filter: blur(22px);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .onboarding-card.is-spotlight-card {
    position: absolute;
    left: 12px;
    right: 12px;
  }

  .spotlight-pointer {
    position: absolute;
    top: -6px;
    left: 34px;
    width: 11px;
    height: 11px;
    background: var(--bg-popover);
    border-left: 1px solid var(--border-subtle);
    border-top: 1px solid var(--border-subtle);
    transform: rotate(45deg);
  }

  .onboarding-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .progress-dots {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .progress-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--border-outer);
    opacity: 0.65;
    transition: width 160ms ease, background-color 160ms ease, opacity 160ms ease;
  }

  .progress-dot.is-passed {
    background: var(--accent);
    opacity: 0.55;
  }

  .progress-dot.is-current {
    width: 16px;
    background: var(--accent);
    opacity: 1;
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

  .mascot-dialogue {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .onboarding-mascot {
    width: 60px;
    height: 48px;
    border-radius: 12px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    overflow: hidden;
    padding: 3px;
  }

  .onboarding-mascot :global(svg) {
    max-width: 54px;
    max-height: 40px;
    width: auto;
    height: auto;
    display: block;
  }

  .onboarding-mascot.is-pixel :global(svg) {
    width: 34px;
    height: 34px;
    image-rendering: pixelated;
  }

  /* Guarantee 100% static mascot inside onboarding (override any global mascot animations) */
  .onboarding-mascot :global(.cloud-cat-zzz),
  .onboarding-mascot :global(.cloud-cat-zzz-sm),
  .onboarding-mascot :global(.puppy-tail),
  .onboarding-mascot :global(.puppy-ear-l),
  .onboarding-mascot :global(.puppy-ear-r),
  .onboarding-mascot :global(.puppy-heart) {
    animation: none !important;
  }

  .speech-bubble {
    position: relative;
    flex: 1;
    min-width: 0;
    padding: 8px 10px;
    border-radius: 11px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: 12px;
    line-height: 1.5;
  }

  .speech-bubble::before {
    content: '';
    position: absolute;
    left: -5px;
    top: 16px;
    width: 8px;
    height: 8px;
    background: var(--bg-card);
    border-left: 1px solid var(--border-subtle);
    border-bottom: 1px solid var(--border-subtle);
    transform: rotate(45deg);
  }

  .shortcut-kbd {
    display: inline-block;
    margin: 0 2px;
    padding: 1px 5px;
    border-radius: 5px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-primary);
    font-family: inherit;
    font-size: 11px;
    font-weight: 600;
    line-height: 1.35;
  }

  .section-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .section-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .skin-mini-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 7px;
  }

  .skin-mini-card {
    position: relative;
    padding: 5px 5px 6px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    display: flex;
    flex-direction: column;
    gap: 5px;
    text-align: left;
    cursor: pointer;
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }

  .skin-mini-card:hover {
    border-color: var(--border-outer);
  }

  .skin-mini-card.is-selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1.5px var(--accent);
  }

  .mini-check-badge {
    position: absolute;
    top: 7px;
    right: 7px;
    z-index: 4;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-contrast);
    border: 1.5px solid var(--bg-popover);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .skin-mini-card.is-selected .preview-header-dots {
    opacity: 0;
  }

  .preview-stage {
    width: 100%;
    height: 60px;
    border-radius: 7px;
    overflow: hidden;
    background: linear-gradient(135deg, #dfe9f5 0%, #eef2f7 52%, #e4e9f2 100%);
    flex-shrink: 0;
  }

  .preview-stage.is-dark-skin {
    background: linear-gradient(135deg, #0b1120 0%, #141d33 100%);
  }

  @media (prefers-color-scheme: dark) {
    .preview-stage.is-auto-theme {
      background: linear-gradient(135deg, #171a24 0%, #232836 55%, #191d28 100%);
    }
  }

  .preview-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 2px 1px;
    flex-shrink: 0;
  }

  .preview-hero {
    display: inline-flex;
    align-items: baseline;
    gap: 3px;
    line-height: 1;
  }

  .preview-hero-count {
    font-size: 10px;
    font-family: var(--font-display, var(--font-sans));
    font-weight: var(--hero-weight, 300);
    color: var(--hero-color, var(--text-primary));
    line-height: 1;
  }

  .preview-hero-label {
    font-size: 6px;
    color: var(--text-muted);
    line-height: 1;
  }

  .preview-header-dots {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }

  .preview-dot {
    width: 3.5px;
    height: 3.5px;
    border-radius: 50%;
    background: var(--text-muted);
    opacity: 0.45;
  }

  .preview-dot.is-accent {
    background: var(--accent);
    opacity: 0.9;
  }

  .preview-list {
    display: flex;
    flex-direction: column;
    gap: calc(var(--row-gap, 0px) * 0.4);
    flex: 1;
    min-height: 0;
    justify-content: center;
  }

  .preview-check {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    border: 1px solid var(--text-muted);
    flex-shrink: 0;
    display: inline-block;
  }

  .preview-check[data-shape='ink'] {
    border-radius: 1.5px;
  }

  .preview-check.is-checked {
    background: var(--accent);
    border-color: var(--accent);
  }

  .preview-line {
    font-size: 6.8px;
    line-height: 1.2;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .preview-line.is-done {
    color: var(--text-muted);
  }

  .skin-mini-name {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-primary);
    padding: 0 2px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .partner-row {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
  }

  .partner-chip {
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    background: var(--bg-card);
    color: var(--text-secondary);
    padding: 6px 4px 5px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    cursor: pointer;
    text-align: center;
    white-space: nowrap;
    transition: border-color 140ms ease, background-color 140ms ease, color 140ms ease;
  }

  .partner-avatar {
    width: 24px;
    height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .partner-label {
    font-size: 10.5px;
    line-height: 1.2;
  }

  .partner-chip:hover {
    color: var(--text-primary);
    border-color: var(--border-outer);
  }

  .partner-chip.is-selected {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  .step2-hint,
  .step3-edge-note {
    font-size: 11px;
    line-height: 1.5;
    color: var(--text-muted);
    padding: 0 2px;
  }

  .card-footer {
    display: flex;
    justify-content: flex-end;
    margin-top: 2px;
  }

  .primary-btn {
    width: 100%;
    border: 0;
    border-radius: 9px;
    background: var(--accent);
    color: var(--accent-contrast);
    font-size: 12.5px;
    font-weight: 600;
    padding: 8px 14px;
    cursor: pointer;
    transition: opacity 140ms ease;
  }

  .primary-btn:hover {
    opacity: 0.92;
  }

  .step3-done-pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 7px 10px;
    border-radius: 9px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    font-weight: 600;
  }

  @media (prefers-reduced-motion: reduce) {
    .progress-dot,
    .skip-btn,
    .skin-mini-card,
    .partner-chip,
    .primary-btn {
      transition-duration: 0ms;
    }
  }
</style>
