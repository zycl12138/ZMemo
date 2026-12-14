<script lang="ts">
  import { ICONS } from '../../../lib/components/icons';
  import type { AppSettingsDto } from '../../../lib/ipc/types';
  import {
    SKIN_CATEGORIES,
    compressStickerFile,
    getSkinsByCategory
  } from '../../../lib/skins';

  interface Props {
    settings: AppSettingsDto;
    onupdatesettings: (patch: Partial<AppSettingsDto>) => Promise<void>;
    onclose: () => void;
  }

  let { settings, onupdatesettings, onclose }: Props = $props();

  let stickerLabel = $state('');
  let stickerError = $state('');
  let uploading = $state(false);
  let dragOver = $state(false);
  let fileInputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    stickerLabel = settings.customStickerLabel ?? '';
  });

  async function selectSkin(skinId: string): Promise<void> {
    await onupdatesettings({ skinId });
  }

  async function handleFile(file: File): Promise<void> {
    stickerError = '';
    uploading = true;
    try {
      const dataUrl = await compressStickerFile(file);
      const label = stickerLabel.trim() || file.name.replace(/\.[^.]+$/, '').slice(0, 14) || '我的贴纸';
      stickerLabel = label;
      await onupdatesettings({
        customStickerDataUrl: dataUrl,
        customStickerLabel: label
      });
    } catch (err) {
      stickerError = err instanceof Error ? err.message : '贴纸处理失败';
    } finally {
      uploading = false;
    }
  }

  function handleFileChange(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) {
      void handleFile(file);
    }
    input.value = '';
  }

  function handleDrop(event: DragEvent): void {
    event.preventDefault();
    dragOver = false;
    const file = event.dataTransfer?.files?.[0];
    if (file) {
      void handleFile(file);
    }
  }

  async function saveStickerLabel(): Promise<void> {
    if (!settings.customStickerDataUrl) return;
    await onupdatesettings({
      customStickerLabel: stickerLabel.trim() || null
    });
  }

  async function clearSticker(): Promise<void> {
    stickerLabel = '';
    stickerError = '';
    await onupdatesettings({
      customStickerDataUrl: null,
      customStickerLabel: null
    });
  }
</script>

<div class="popover-panel zm-scroll" role="dialog" aria-label="皮肤与贴纸工坊">
  <div class="popover-head">
    <span class="popover-title">皮肤与贴纸</span>
    <button type="button" class="icon-close" onclick={onclose} aria-label="关闭">
      <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
        <path d={ICONS.close} />
      </svg>
    </button>
  </div>

  <!-- Auto Platform Skin -->
  <button
    type="button"
    class="auto-skin-btn"
    class:is-selected={settings.skinId === 'auto'}
    onclick={() => void selectSkin('auto')}
  >
    <span class="auto-skin-copy">
      <span class="auto-skin-name">跟随系统自动适配</span>
      <span class="auto-skin-hint">
        当前：{settings.resolvedPlatform === 'windows' ? '微软原生流光' : '苹果原生毛玻璃'}
      </span>
    </span>
    {#if settings.skinId === 'auto'}
      <span class="auto-check-badge" aria-hidden="true">
        <svg viewBox="0 0 12 12" width="10" height="10" fill="none">
          <path d="M2.4 6.2 4.9 8.7 9.6 3.5" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </span>
    {/if}
  </button>

  <!-- Grouped 9 Built-in Skins -->
  {#each SKIN_CATEGORIES as category (category.id)}
    <div class="skin-group">
      <div class="skin-group-label">{category.label}</div>
      <div class="skin-grid">
        {#each getSkinsByCategory(category.id) as skin (skin.id)}
          <button
            type="button"
            class="skin-card"
            class:is-selected={settings.skinId === skin.id}
            onclick={() => void selectSkin(skin.id)}
          >
            {#if settings.skinId === skin.id}
              <span class="selected-badge" aria-hidden="true">
                <svg viewBox="0 0 12 12" width="10" height="10" fill="none">
                  <path d="M2.4 6.2 4.9 8.7 9.6 3.5" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </span>
            {/if}

            <div
              class="preview-stage"
              class:is-auto-theme={skin.isDark === 'auto'}
              class:is-dark-skin={skin.isDark === true}
              data-skin-preview={skin.id}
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
                    <span class="preview-check" data-shape={skin.checkboxStyle}></span>
                    <span class="todo-title-text preview-line">整理发版清单</span>
                  </div>
                  <div class="todo-card skin-preview-row">
                    <span class="preview-check" data-shape={skin.checkboxStyle}></span>
                    <span class="todo-title-text preview-line">买向日葵和牛奶</span>
                  </div>
                  <div class="todo-card skin-preview-row is-done">
                    <span class="preview-check is-checked" data-shape={skin.checkboxStyle}></span>
                    <span class="todo-title-text is-done preview-line">核对接口字段</span>
                  </div>
                </div>
              </div>
            </div>

            <div class="skin-meta">
              <div class="skin-name">{skin.name}</div>
              <div class="skin-sub" title={skin.subtitle}>{skin.subtitle}</div>
            </div>
          </button>
        {/each}
      </div>
    </div>
  {/each}

  <!-- Custom Corner Sticker Uploader -->
  <div class="sticker-section">
    <div class="skin-group-label">自定义角落萌物贴纸</div>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="sticker-dropzone"
      class:is-dragover={dragOver}
      ondragover={(e) => {
        e.preventDefault();
        dragOver = true;
      }}
      ondragleave={() => {
        dragOver = false;
      }}
      ondrop={handleDrop}
    >
      <input
        bind:this={fileInputEl}
        type="file"
        accept="image/*"
        class="hidden-file-input"
        onchange={handleFileChange}
      />

      {#if settings.customStickerDataUrl}
        <div class="sticker-preview-row">
          <img
            src={settings.customStickerDataUrl}
            alt={settings.customStickerLabel || '贴纸预览'}
            class="sticker-thumb"
          />
          <div class="sticker-controls">
            <input
              type="text"
              class="sticker-label-input"
              maxlength="16"
              placeholder="贴纸小名字（可选）"
              bind:value={stickerLabel}
              onblur={() => void saveStickerLabel()}
            />
            <div class="sticker-btn-row">
              <button
                type="button"
                class="mini-btn"
                disabled={uploading}
                onclick={() => fileInputEl?.click()}
              >
                更换图片
              </button>
              <button
                type="button"
                class="mini-btn is-danger"
                onclick={() => void clearSticker()}
              >
                清除
              </button>
            </div>
          </div>
        </div>
      {:else}
        <button
          type="button"
          class="upload-trigger"
          disabled={uploading}
          onclick={() => fileInputEl?.click()}
        >
          <svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <path d={ICONS.upload} />
          </svg>
          <span>{uploading ? '正在压缩至 128px…' : '选择或拖入 PNG / 贴纸图片'}</span>
        </button>
        <div class="sticker-tip">自动无损缩放到 128×128 以内并仅存本地</div>
      {/if}

      {#if stickerError}
        <div class="sticker-error">{stickerError}</div>
      {/if}
    </div>
  </div>
</div>

<style>
  .popover-panel {
    position: absolute;
    top: 44px;
    left: 10px;
    right: 10px;
    bottom: 10px;
    z-index: 30;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(24px);
    backdrop-filter: blur(24px);
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    box-shadow: var(--shadow-popover);
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .popover-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .popover-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .icon-close {
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .icon-close:hover {
    background: var(--bg-chip);
    color: var(--text-primary);
  }

  .auto-skin-btn {
    width: 100%;
    padding: 8px 10px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: pointer;
    text-align: left;
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }

  .auto-skin-btn:hover {
    border-color: var(--border-outer);
  }

  .auto-skin-btn.is-selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1.5px var(--accent);
    background: var(--bg-card);
  }

  .auto-skin-copy {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex: 1;
    min-width: 0;
    gap: 6px;
  }

  .auto-skin-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    white-space: nowrap;
  }

  .auto-skin-hint {
    font-size: 10.5px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .auto-check-badge {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-contrast);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .skin-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .skin-group-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    letter-spacing: 0.02em;
  }

  .skin-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .skin-card {
    position: relative;
    padding: 6px 6px 7px;
    border-radius: 11px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    text-align: left;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 6px;
    transition: border-color 140ms ease, box-shadow 140ms ease, transform 140ms ease;
  }

  .skin-card:hover {
    border-color: var(--border-outer);
    transform: translateY(-1px);
  }

  .skin-card.is-selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1.5px var(--accent), 0 4px 12px var(--accent-soft);
    background: var(--bg-card);
  }

  .selected-badge {
    position: absolute;
    top: 9px;
    right: 9px;
    z-index: 4;
    width: 17px;
    height: 17px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-contrast);
    border: 1.5px solid var(--bg-popover);
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.22);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .skin-card.is-selected .preview-header-dots {
    opacity: 0;
  }

  /* Miniature live skin preview stage (~132x74 inside 2-column grid) */
  .preview-stage {
    width: 100%;
    height: 74px;
    border-radius: 8px;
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
    padding: 0 2px 2px;
    flex-shrink: 0;
  }

  .preview-hero {
    display: inline-flex;
    align-items: baseline;
    gap: 3px;
    line-height: 1;
  }

  .preview-hero-count {
    font-size: 11px;
    font-family: var(--font-display, var(--font-sans));
    font-weight: var(--hero-weight, 300);
    color: var(--hero-color, var(--text-primary));
    line-height: 1;
  }

  .preview-hero-label {
    font-size: 6.5px;
    color: var(--text-muted);
    line-height: 1;
  }

  .preview-header-dots {
    display: inline-flex;
    align-items: center;
    gap: 2.5px;
  }

  .preview-dot {
    width: 4px;
    height: 4px;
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
    gap: calc(var(--row-gap, 0px) * 0.45);
    flex: 1;
    min-height: 0;
    justify-content: center;
  }

  .preview-check {
    width: 6.5px;
    height: 6.5px;
    border-radius: 50%;
    border: 1px solid var(--text-muted);
    flex-shrink: 0;
    display: inline-block;
  }

  .preview-check[data-shape="strawberry"] {
    border-radius: 2px;
  }

  .preview-check[data-shape="pixel"],
  .preview-check[data-shape="terminal"],
  .preview-check[data-shape="ink"] {
    border-radius: 1.5px;
  }

  .preview-check.is-checked {
    background: var(--accent);
    border-color: var(--accent);
  }

  .preview-line {
    font-size: 7.2px;
    line-height: 1.25;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .preview-line.is-done {
    color: var(--text-muted);
  }

  .skin-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0 2px;
    min-width: 0;
  }

  .skin-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    line-height: 1.25;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .skin-sub {
    font-size: 10px;
    color: var(--text-muted);
    line-height: 1.35;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  @media (prefers-reduced-motion: reduce) {
    .auto-skin-btn,
    .skin-card {
      transition: none;
    }

    .skin-card:hover {
      transform: none;
    }
  }

  .sticker-section {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 4px;
    border-top: 1px solid var(--border-subtle);
  }

  .sticker-dropzone {
    border: 1.5px dashed var(--border-subtle);
    border-radius: 10px;
    padding: 10px;
    background: var(--bg-card);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sticker-dropzone.is-dragover {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .hidden-file-input {
    display: none;
  }

  .upload-trigger {
    border: 0;
    background: transparent;
    color: var(--text-primary);
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font-size: 12px;
    cursor: pointer;
    padding: 4px;
  }

  .sticker-tip {
    font-size: 10px;
    color: var(--text-muted);
    text-align: center;
  }

  .sticker-preview-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .sticker-thumb {
    width: 48px;
    height: 48px;
    border-radius: 8px;
    object-fit: contain;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .sticker-controls {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sticker-label-input {
    width: 100%;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-input);
    color: var(--text-primary);
    font-size: 11px;
    padding: 4px 7px;
    outline: none;
  }

  .sticker-btn-row {
    display: flex;
    gap: 6px;
  }

  .mini-btn {
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-secondary);
    border-radius: 6px;
    font-size: 11px;
    padding: 3px 8px;
    cursor: pointer;
  }

  .mini-btn.is-danger {
    color: var(--danger);
  }

  .sticker-error {
    font-size: 11px;
    color: var(--danger);
    text-align: center;
  }
</style>
