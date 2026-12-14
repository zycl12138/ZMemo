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
    <span class="auto-skin-name">跟随系统自动适配</span>
    <span class="auto-skin-hint">
      当前：{settings.resolvedPlatform === 'windows' ? '微软原生流光' : '苹果原生毛玻璃'}
    </span>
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
            <div class="swatch-row" aria-hidden="true">
              {#each skin.swatches as hex, idx (idx)}
                <span class="swatch-dot" style={`background:${hex}`}></span>
              {/each}
            </div>
            <div class="skin-name">{skin.name}</div>
            <div class="skin-sub">{skin.subtitle}</div>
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
    border-radius: 9px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    text-align: left;
  }

  .auto-skin-btn.is-selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .auto-skin-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .auto-skin-hint {
    font-size: 11px;
    color: var(--text-muted);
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
    gap: 7px;
  }

  .skin-card {
    padding: 8px;
    border-radius: 10px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-card);
    text-align: left;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: border-color 120ms ease, transform 120ms ease;
  }

  .skin-card:hover {
    border-color: var(--accent);
  }

  .skin-card.is-selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
    background: var(--accent-soft);
  }

  .swatch-row {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 2px;
  }

  .swatch-dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 1px solid rgba(0, 0, 0, 0.14);
  }

  .skin-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    line-height: 1.25;
  }

  .skin-sub {
    font-size: 10px;
    color: var(--text-muted);
    line-height: 1.35;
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
