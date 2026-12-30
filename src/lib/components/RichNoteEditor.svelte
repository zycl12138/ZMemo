<script lang="ts">
  import { ICONS } from './icons';
  import {
    detectInitialPlatform,
    openExternalUrl,
    resolveAttachmentUrl,
    saveNoteAttachment
  } from '../ipc';
  import {
    RICH_FONT_SIZES,
    RICH_HIGHLIGHT_COLORS,
    RICH_TEXT_COLORS,
    combineNoteBodyAndAttachments,
    extractAttachmentsFromHtml,
    linkifyPlainTextToHtml,
    normalizeNoteHtml,
    sanitizeExternalHref,
    sanitizeHighlightColor,
    sanitizeRichHtml,
    sanitizeTextColor,
    serializeEditorHtml,
    stripAttachmentTagsFromHtml,
    type RichFontSize
  } from '../utils/richtext';
  import { detectInlineCalc, type InlineCalcMatch } from '../utils/inlineCalc';

  interface Props {
    value: string;
    placeholder?: string;
    compact?: boolean;
    autoHideToolbar?: boolean;
    onchange: (html: string) => void;
    onfocuschange?: (focused: boolean) => void;
    ontyping?: () => void;
  }

  let {
    value,
    placeholder = '输入备注内容…',
    compact = false,
    autoHideToolbar = false,
    onchange,
    onfocuschange,
    ontyping
  }: Props = $props();

  const SENTINEL_COLOR_HEX = '#010203';
  const SENTINEL_BG_RGB = 'rgb(1, 2, 4)';
  const MAX_ATTACHMENT_EDGE_PX = 1600;
  const MAX_ATTACHMENTS_PER_NOTE = 12;
  const linkShortcutLabel = detectInitialPlatform() === 'windows' ? 'Ctrl' : '⌘';

  let rootEl = $state<HTMLDivElement | null>(null);
  let editorEl = $state<HTMLDivElement | null>(null);
  let imageInputEl = $state<HTMLInputElement | null>(null);
  let lightboxEl = $state<HTMLDivElement | null>(null);
  let focused = $state(false);
  let isEmpty = $state(true);
  let openPopover = $state<'none' | 'color' | 'highlight'>('none');
  let attachments = $state<string[]>([]);
  let uploadingAttachment = $state(false);
  let attachmentError = $state<string | null>(null);
  let isDraggingImage = $state(false);
  let lightboxAtt = $state<string | null>(null);
  let lightboxCopyState = $state<'idle' | 'copied' | 'error'>('idle');
  let activeLinkHref = $state<string | null>(null);
  let activeInlineCalc = $state<InlineCalcMatch | null>(null);
  let lightboxCopyTimer: ReturnType<typeof setTimeout> | null = null;

  // Active formatting states for toolbar button feedback
  let activeBold = $state(false);
  let activeItalic = $state(false);
  let activeUnderline = $state(false);
  let activeStrike = $state(false);
  let activeCode = $state(false);
  let activeUl = $state(false);
  let activeOl = $state(false);
  let activeQuote = $state(false);
  let activeFontSize = $state<RichFontSize>('12.5px');
  let activeColor = $state<string | null>(null);
  let activeHighlight = $state<string | null>(null);

  let initialized = false;
  let lastExternalRaw = '';
  let lastEmittedValue = '';
  let isComposing = false;
  let blurRaf: number | null = null;

  const toolbarVisible = $derived(!autoHideToolbar || focused || openPopover !== 'none');

  // Sync external `value` into contenteditable without cursor-jumping while editing
  $effect(() => {
    const el = editorEl;
    const incomingRaw = value;
    if (!el) return;

    if (initialized && incomingRaw === lastExternalRaw) {
      return;
    }

    const incomingAttachments = extractAttachmentsFromHtml(incomingRaw);
    const incomingBodyRaw = stripAttachmentTagsFromHtml(incomingRaw);
    const incomingDom = normalizeNoteHtml(incomingBodyRaw);
    const incomingBodyCanonical = serializeEditorHtml(incomingDom);
    const incomingCanonical = combineNoteBodyAndAttachments(
      incomingBodyCanonical,
      incomingAttachments
    );

    if (!initialized) {
      el.innerHTML = incomingDom;
      attachments = incomingAttachments;
      lastExternalRaw = incomingRaw;
      lastEmittedValue = incomingCanonical;
      isEmpty = incomingBodyCanonical === '';
      initialized = true;
      return;
    }

    if (incomingCanonical === lastEmittedValue) {
      lastExternalRaw = incomingRaw;
      return;
    }

    const currentBodyCanonical = serializeEditorHtml(el.innerHTML);
    const currentCanonical = combineNoteBodyAndAttachments(currentBodyCanonical, attachments);
    if (focused && incomingCanonical === currentCanonical) {
      lastExternalRaw = incomingRaw;
      lastEmittedValue = incomingCanonical;
      return;
    }

    el.innerHTML = incomingDom;
    attachments = incomingAttachments;
    lastExternalRaw = incomingRaw;
    lastEmittedValue = incomingCanonical;
    isEmpty = incomingBodyCanonical === '';
  });

  // Esc closes lightbox before anything else
  $effect(() => {
    if (!lightboxAtt || typeof window === 'undefined') return;
    const onKey = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        event.stopImmediatePropagation();
        closeLightbox();
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
    };
  });

  function portalToBody(node: HTMLElement): { destroy: () => void } {
    if (typeof document !== 'undefined' && document.body) {
      document.body.appendChild(node);
    }
    return {
      destroy() {
        node.remove();
      }
    };
  }

  // Track selection changes ONLY while focused (0% idle CPU when unfocused)
  $effect(() => {
    if (!focused || typeof document === 'undefined') return;
    const handleSelectionChange = (): void => {
      updateToolbarState();
    };
    document.addEventListener('selectionchange', handleSelectionChange);
    return () => {
      document.removeEventListener('selectionchange', handleSelectionChange);
    };
  });

  $effect(() => {
    return () => {
      if (blurRaf !== null) {
        cancelAnimationFrame(blurRaf);
        blurRaf = null;
      }
      if (lightboxCopyTimer) {
        clearTimeout(lightboxCopyTimer);
        lightboxCopyTimer = null;
      }
    };
  });

  function isSelectionInsideEditor(): boolean {
    if (!editorEl || typeof window === 'undefined') return false;
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0) return false;
    const anchor = sel.anchorNode;
    return anchor !== null && editorEl.contains(anchor);
  }

  function findClosestTag(node: Node | null, tagNames: string[]): HTMLElement | null {
    if (!editorEl) return null;
    const set = new Set(tagNames.map((t) => t.toLowerCase()));
    let cur: Node | null = node;
    while (cur && cur !== editorEl) {
      if (cur.nodeType === 1) {
        const el = cur as HTMLElement;
        if (set.has(el.tagName.toLowerCase())) {
          return el;
        }
      }
      cur = cur.parentNode;
    }
    return null;
  }

  function findClosestStyledSpan(
    node: Node | null,
    prop: 'color' | 'fontSize' | 'backgroundColor'
  ): HTMLElement | null {
    if (!editorEl) return null;
    let cur: Node | null = node;
    while (cur && cur !== editorEl) {
      if (cur.nodeType === 1) {
        const el = cur as HTMLElement;
        const tag = el.tagName.toLowerCase();
        if ((tag === 'span' || tag === 'mark') && el.style[prop]) {
          return el;
        }
      }
      cur = cur.parentNode;
    }
    return null;
  }

  function normalizeColorString(raw: string): string {
    return raw.trim().toLowerCase().replace(/\s+/g, '');
  }

  function colorToCanonicalHex(raw: string | null): string | null {
    if (!raw) return null;
    const trimmed = raw.trim();
    if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) return trimmed.toUpperCase();
    if (/^#[0-9a-fA-F]{3}$/.test(trimmed)) {
      const r = trimmed[1];
      const g = trimmed[2];
      const b = trimmed[3];
      return `#${r}${r}${g}${g}${b}${b}`.toUpperCase();
    }
    const rgb = /^rgb\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*\)$/i.exec(trimmed);
    if (rgb) {
      const toHex = (v: string): string => Number(v).toString(16).padStart(2, '0').toUpperCase();
      return `#${toHex(rgb[1])}${toHex(rgb[2])}${toHex(rgb[3])}`;
    }
    return trimmed.toUpperCase();
  }

  function colorsMatch(a: string | null, b: string | null): boolean {
    if (!a || !b) return a === b;
    return colorToCanonicalHex(a) === colorToCanonicalHex(b);
  }

  function isSentinelColor(raw: string | null | undefined): boolean {
    if (!raw) return false;
    const norm = normalizeColorString(raw);
    return norm === SENTINEL_COLOR_HEX || norm === 'rgb(1,2,3)';
  }

  function isSentinelBg(raw: string | null | undefined): boolean {
    if (!raw) return false;
    const norm = normalizeColorString(raw);
    return norm === '#010204' || norm === 'rgb(1,2,4)' || norm === 'rgba(1,2,4,1)';
  }

  function unwrapElement(el: Element): Node[] {
    const parent = el.parentNode;
    if (!parent) return [];
    const moved: Node[] = [];
    while (el.firstChild) {
      const child = el.firstChild;
      parent.insertBefore(child, el);
      moved.push(child);
    }
    parent.removeChild(el);
    return moved;
  }

  function unwrapStylelessSpan(el: HTMLElement): void {
    if (el.tagName.toLowerCase() !== 'span') return;
    if (!el.getAttribute('style')?.trim()) {
      unwrapElement(el);
    }
  }

  function selectNodes(nodes: Node[]): void {
    if (nodes.length === 0 || typeof window === 'undefined') return;
    const sel = window.getSelection();
    if (!sel) return;
    const range = document.createRange();
    try {
      range.setStartBefore(nodes[0]);
      range.setEndAfter(nodes[nodes.length - 1]);
      sel.removeAllRanges();
      sel.addRange(range);
    } catch {
      // Ignore detached node range errors
    }
  }

  function placeCaretInside(el: HTMLElement): void {
    if (typeof window === 'undefined') return;
    const sel = window.getSelection();
    if (!sel) return;
    const range = document.createRange();
    if (el.firstChild && el.firstChild.nodeType === 3) {
      const len = (el.firstChild.textContent ?? '').length;
      range.setStart(el.firstChild, len);
      range.setEnd(el.firstChild, len);
    } else {
      range.selectNodeContents(el);
      range.collapse(false);
    }
    sel.removeAllRanges();
    sel.addRange(range);
  }

  function ensureEditorSelection(): Selection | null {
    if (!editorEl || typeof window === 'undefined') return null;
    if (document.activeElement !== editorEl) {
      editorEl.focus();
    }
    const sel = window.getSelection();
    if (!sel) return null;
    if (sel.rangeCount === 0 || !editorEl.contains(sel.anchorNode)) {
      const range = document.createRange();
      range.selectNodeContents(editorEl);
      range.collapse(false);
      sel.removeAllRanges();
      sel.addRange(range);
    }
    return sel;
  }

  function queryCmdState(cmd: string): boolean {
    try {
      return document.queryCommandState(cmd);
    } catch {
      return false;
    }
  }

  const BLOCK_BOUNDARY_TAGS = new Set(['DIV', 'P', 'LI', 'BLOCKQUOTE', 'UL', 'OL']);

  function getCaretLineRange(): Range | null {
    if (!editorEl || typeof window === 'undefined' || !isSelectionInsideEditor()) {
      return null;
    }
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || !sel.isCollapsed) return null;

    const caretRange = sel.getRangeAt(0);
    if (findClosestTag(caretRange.startContainer, ['code', 'a'])) {
      return null;
    }

    let blockEl: HTMLElement = editorEl;
    let cur: Node | null = caretRange.startContainer;
    while (cur && cur !== editorEl) {
      if (cur.nodeType === 1) {
        const tag = (cur as HTMLElement).tagName;
        if (tag === 'DIV' || tag === 'P' || tag === 'LI' || tag === 'BLOCKQUOTE') {
          blockEl = cur as HTMLElement;
          break;
        }
      }
      cur = cur.parentNode;
    }

    const lineRange = document.createRange();
    lineRange.selectNodeContents(blockEl);

    let skippedNestedBlock: HTMLElement | null = null;
    const walker = document.createTreeWalker(blockEl, NodeFilter.SHOW_ELEMENT);
    let node = walker.nextNode();
    while (node) {
      const el = node as HTMLElement;
      if (skippedNestedBlock && skippedNestedBlock.contains(el)) {
        node = walker.nextNode();
        continue;
      }
      const tag = el.tagName;
      if (tag === 'BR' || BLOCK_BOUNDARY_TAGS.has(tag)) {
        const markerRange = document.createRange();
        markerRange.selectNode(el);
        // Range.START_TO_END compares markerRange.end against caretRange.start
        if (markerRange.compareBoundaryPoints(Range.START_TO_END, caretRange) <= 0) {
          lineRange.setStartAfter(el);
          if (BLOCK_BOUNDARY_TAGS.has(tag)) {
            skippedNestedBlock = el;
          }
        } else {
          lineRange.setEndBefore(el);
          break;
        }
      }
      node = walker.nextNode();
    }

    return lineRange;
  }

  function updateInlineCalcState(): void {
    if (!focused || isComposing) {
      activeInlineCalc = null;
      return;
    }
    const lineRange = getCaretLineRange();
    if (!lineRange) {
      activeInlineCalc = null;
      return;
    }
    const lineText = lineRange
      .toString()
      .replace(/\u200B/g, '')
      .replace(/\u00A0/g, ' ');
    activeInlineCalc = detectInlineCalc(lineText);
  }

  function applyEditorInlineCalc(): void {
    if (!editorEl || typeof window === 'undefined') return;
    const lineRange = getCaretLineRange();
    if (!lineRange) {
      activeInlineCalc = null;
      return;
    }
    const rawLine = lineRange
      .toString()
      .replace(/\u200B/g, '')
      .replace(/\u00A0/g, ' ');
    const match = detectInlineCalc(rawLine);
    if (!match) {
      activeInlineCalc = null;
      return;
    }

    const sel = window.getSelection();
    if (!sel) return;

    let textToInsert = '';
    if (match.mode === 'suffix') {
      const insertRange = lineRange.cloneRange();
      insertRange.collapse(false);
      sel.removeAllRanges();
      sel.addRange(insertRange);
      textToInsert = /\s$/.test(rawLine) ? match.formatted : ` ${match.formatted}`;
    } else {
      const leadingWs = /^[\t ]*/.exec(rawLine)?.[0] ?? '';
      textToInsert = `${leadingWs}${match.equationText}`;
      sel.removeAllRanges();
      sel.addRange(lineRange);
    }

    let inserted = false;
    try {
      inserted = document.execCommand('insertText', false, textToInsert);
    } catch {
      inserted = false;
    }
    if (!inserted && sel.rangeCount > 0) {
      const range = sel.getRangeAt(0);
      range.deleteContents();
      const textNode = document.createTextNode(textToInsert);
      range.insertNode(textNode);
      const after = document.createRange();
      after.setStartAfter(textNode);
      after.collapse(true);
      sel.removeAllRanges();
      sel.addRange(after);
    }

    activeInlineCalc = null;
    emitCurrentHtml();
    updateToolbarState();
  }

  function updateToolbarState(): void {
    if (!editorEl || !isSelectionInsideEditor()) {
      activeInlineCalc = null;
      return;
    }
    const sel = window.getSelection();
    const anchor = sel?.anchorNode ?? null;

    activeBold = queryCmdState('bold');
    activeItalic = queryCmdState('italic');
    activeUnderline = queryCmdState('underline');
    activeStrike = queryCmdState('strikeThrough') || findClosestTag(anchor, ['s', 'del', 'strike']) !== null;
    activeCode = findClosestTag(anchor, ['code']) !== null;
    activeUl = queryCmdState('insertUnorderedList');
    activeOl = queryCmdState('insertOrderedList');
    activeQuote = findClosestTag(anchor, ['blockquote']) !== null;

    const sizeEl = findClosestStyledSpan(anchor, 'fontSize');
    const rawSize = sizeEl?.style.fontSize ?? '';
    activeFontSize =
      rawSize === '11px' || rawSize === '12.5px' || rawSize === '15px' ? rawSize : '12.5px';

    const colorEl = findClosestStyledSpan(anchor, 'color');
    activeColor = colorEl?.style.color ? sanitizeTextColor(colorEl.style.color) : null;

    const markEl = findClosestTag(anchor, ['mark']) ?? findClosestStyledSpan(anchor, 'backgroundColor');
    activeHighlight = markEl?.style.backgroundColor
      ? sanitizeHighlightColor(markEl.style.backgroundColor)
      : null;

    updateInlineCalcState();
  }

  function emitCurrentHtml(): void {
    if (!editorEl) return;
    const bodyCanonical = serializeEditorHtml(editorEl.innerHTML);
    isEmpty = bodyCanonical === '';
    const combined = combineNoteBodyAndAttachments(bodyCanonical, attachments);
    if (combined !== lastEmittedValue) {
      lastEmittedValue = combined;
      lastExternalRaw = combined;
      onchange(combined);
    }
  }

  function closeLightbox(): void {
    lightboxAtt = null;
    lightboxCopyState = 'idle';
  }

  async function compressImageFileToDataUrl(file: File): Promise<string> {
    if (typeof window === 'undefined' || typeof document === 'undefined') {
      throw new Error('当前环境不支持图片处理');
    }
    const objectUrl = URL.createObjectURL(file);
    try {
      const img = await new Promise<HTMLImageElement>((resolve, reject) => {
        const el = new Image();
        el.onload = () => resolve(el);
        el.onerror = () => reject(new Error('无法读取该图片文件'));
        el.src = objectUrl;
      });
      const srcW = Math.max(1, img.naturalWidth || img.width);
      const srcH = Math.max(1, img.naturalHeight || img.height);
      const scale = Math.min(1, MAX_ATTACHMENT_EDGE_PX / Math.max(srcW, srcH));
      const dstW = Math.max(1, Math.round(srcW * scale));
      const dstH = Math.max(1, Math.round(srcH * scale));
      const canvas = document.createElement('canvas');
      canvas.width = dstW;
      canvas.height = dstH;
      const ctx = canvas.getContext('2d');
      if (!ctx) {
        throw new Error('无法初始化图片画布');
      }
      ctx.drawImage(img, 0, 0, dstW, dstH);

      let dataUrl = canvas.toDataURL('image/webp', 0.86);
      if (!dataUrl.startsWith('data:image/webp')) {
        // Older WebKit fallback: PNG for small screenshots, JPEG for large photos
        dataUrl = canvas.toDataURL('image/png');
        if (dataUrl.length > 4_800_000) {
          dataUrl = canvas.toDataURL('image/jpeg', 0.85);
        }
      } else if (dataUrl.length > 4_800_000) {
        dataUrl = canvas.toDataURL('image/jpeg', 0.82);
      }
      return dataUrl;
    } finally {
      URL.revokeObjectURL(objectUrl);
    }
  }

  async function ingestImageFiles(files: File[]): Promise<void> {
    const imageFiles = files.filter((f) => f.type.startsWith('image/'));
    if (imageFiles.length === 0) return;

    attachmentError = null;
    uploadingAttachment = true;
    try {
      let nextAttachments = [...attachments];
      for (const file of imageFiles) {
        if (nextAttachments.length >= MAX_ATTACHMENTS_PER_NOTE) {
          attachmentError = `单条备忘最多支持 ${MAX_ATTACHMENTS_PER_NOTE} 张截图`;
          break;
        }
        const dataUrl = await compressImageFileToDataUrl(file);
        const saved = await saveNoteAttachment(dataUrl);
        if (!nextAttachments.includes(saved.filename)) {
          nextAttachments = [...nextAttachments, saved.filename];
        }
      }
      attachments = nextAttachments;
      emitCurrentHtml();
    } catch (err) {
      attachmentError =
        err instanceof Error && err.message.trim()
          ? err.message.trim()
          : '保存截图失败，请重试';
    } finally {
      uploadingAttachment = false;
    }
  }

  function removeAttachment(filename: string): void {
    attachments = attachments.filter((item) => item !== filename);
    if (lightboxAtt === filename) {
      closeLightbox();
    }
    attachmentError = null;
    emitCurrentHtml();
  }

  async function handleCopyLightboxImage(): Promise<void> {
    if (!lightboxAtt || typeof window === 'undefined') return;
    try {
      const url = resolveAttachmentUrl(lightboxAtt);
      const res = await fetch(url);
      if (!res.ok) throw new Error('load failed');
      const blob = await res.blob();
      const pngBlob =
        blob.type === 'image/png'
          ? blob
          : await new Promise<Blob>((resolve, reject) => {
              const objUrl = URL.createObjectURL(blob);
              const img = new Image();
              img.onload = () => {
                URL.revokeObjectURL(objUrl);
                const canvas = document.createElement('canvas');
                canvas.width = img.naturalWidth || img.width;
                canvas.height = img.naturalHeight || img.height;
                const ctx = canvas.getContext('2d');
                if (!ctx) {
                  reject(new Error('canvas unavailable'));
                  return;
                }
                ctx.drawImage(img, 0, 0);
                canvas.toBlob((out) => {
                  if (out) resolve(out);
                  else reject(new Error('toBlob failed'));
                }, 'image/png');
              };
              img.onerror = () => {
                URL.revokeObjectURL(objUrl);
                reject(new Error('image decode failed'));
              };
              img.src = objUrl;
            });
      if (navigator.clipboard && typeof ClipboardItem !== 'undefined') {
        await navigator.clipboard.write([new ClipboardItem({ 'image/png': pngBlob })]);
        lightboxCopyState = 'copied';
      } else {
        throw new Error('clipboard image write unsupported');
      }
    } catch {
      lightboxCopyState = 'error';
    }
    if (lightboxCopyTimer) clearTimeout(lightboxCopyTimer);
    lightboxCopyTimer = setTimeout(() => {
      lightboxCopyTimer = null;
      lightboxCopyState = 'idle';
    }, 1600);
  }

  function handleImagePickerChange(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const files = input.files ? Array.from(input.files) : [];
    input.value = '';
    if (files.length > 0) {
      void ingestImageFiles(files);
    }
  }

  function extractClipboardImageFiles(dt: DataTransfer | null): File[] {
    if (!dt) return [];
    const files: File[] = [];
    if (dt.items && dt.items.length > 0) {
      for (const item of Array.from(dt.items)) {
        if (item.kind === 'file' && item.type.startsWith('image/')) {
          const f = item.getAsFile();
          if (f) files.push(f);
        }
      }
    }
    if (files.length === 0 && dt.files && dt.files.length > 0) {
      for (const f of Array.from(dt.files)) {
        if (f.type.startsWith('image/')) files.push(f);
      }
    }
    return files;
  }

  function handleEditorDragOver(event: DragEvent): void {
    const types = event.dataTransfer?.types;
    if (!types || !types.includes('Files')) return;
    event.preventDefault();
    event.stopPropagation();
    isDraggingImage = true;
  }

  function handleEditorDragLeave(event: DragEvent): void {
    if (event.currentTarget === event.target) {
      isDraggingImage = false;
    }
  }

  function handleEditorDrop(event: DragEvent): void {
    const files = event.dataTransfer?.files ? Array.from(event.dataTransfer.files) : [];
    const imageFiles = files.filter((f) => f.type.startsWith('image/'));
    isDraggingImage = false;
    if (imageFiles.length === 0) return;
    event.preventDefault();
    event.stopPropagation();
    void ingestImageFiles(imageFiles);
  }

  function autoLinkifyWordBeforeCaret(): void {
    if (!editorEl || typeof window === 'undefined') return;
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0 || !sel.isCollapsed) return;
    const range = sel.getRangeAt(0);
    if (range.startContainer.nodeType !== 3) return;
    if (findClosestTag(range.startContainer, ['a', 'code'])) return;

    const textNode = range.startContainer as Text;
    const offset = range.startOffset;
    const before = textNode.data.slice(0, offset);
    const match = /(https?:\/\/[^\s<>"'\u3000-\u303F\uFF00-\uFFEF\u4E00-\u9FFF]+)$/i.exec(before);
    if (!match) return;

    const rawUrl = match[1].replace(/[.,;:!?]+$/, '');
    const safeHref = sanitizeExternalHref(rawUrl);
    if (!safeHref) return;

    const urlStart = offset - match[1].length;
    const urlEnd = urlStart + rawUrl.length;
    const beforeUrl = textNode.data.slice(0, urlStart);
    const afterUrl = textNode.data.slice(urlEnd);

    const parent = textNode.parentNode;
    if (!parent) return;

    const anchor = document.createElement('a');
    anchor.setAttribute('href', safeHref);
    anchor.setAttribute('target', '_blank');
    anchor.setAttribute('rel', 'noopener noreferrer');
    anchor.textContent = rawUrl;

    if (beforeUrl) {
      parent.insertBefore(document.createTextNode(beforeUrl), textNode);
    }
    parent.insertBefore(anchor, textNode);
    const afterNode = document.createTextNode(afterUrl);
    parent.insertBefore(afterNode, textNode);
    parent.removeChild(textNode);

    const nextRange = document.createRange();
    nextRange.setStart(afterNode, 0);
    nextRange.collapse(true);
    sel.removeAllRanges();
    sel.addRange(nextRange);
  }

  function handleEditorClick(event: MouseEvent): void {
    const target = event.target as HTMLElement | null;
    const anchor = target?.closest('a[href]') as HTMLAnchorElement | null;
    if (!anchor) {
      activeLinkHref = null;
      return;
    }
    const safeHref = sanitizeExternalHref(anchor.getAttribute('href') ?? '');
    event.preventDefault();
    if (!safeHref) {
      activeLinkHref = null;
      return;
    }
    if (event.metaKey || event.ctrlKey) {
      event.stopPropagation();
      activeLinkHref = null;
      void openExternalUrl(safeHref).catch(() => {});
    } else {
      activeLinkHref = safeHref;
    }
  }

  function execSimple(cmd: string): void {
    const sel = ensureEditorSelection();
    if (!sel) return;
    openPopover = 'none';
    try {
      document.execCommand(cmd, false);
    } catch {
      // Ignore unsupported execCommand failures
    }
    // Normalize any <strike> created by WebKit strikeThrough into clean <s>
    if (cmd === 'strikeThrough' && editorEl) {
      const strikes = Array.from(editorEl.querySelectorAll('strike'));
      for (const strikeEl of strikes) {
        const sEl = document.createElement('s');
        while (strikeEl.firstChild) {
          sEl.appendChild(strikeEl.firstChild);
        }
        strikeEl.parentNode?.replaceChild(sEl, strikeEl);
      }
    }
    emitCurrentHtml();
    updateToolbarState();
  }

  function toggleInlineCode(): void {
    const sel = ensureEditorSelection();
    if (!sel || !editorEl || sel.rangeCount === 0) return;
    openPopover = 'none';

    const range = sel.getRangeAt(0);
    const existingCode = findClosestTag(range.commonAncestorContainer, ['code']);

    if (existingCode) {
      const moved = unwrapElement(existingCode);
      if (moved.length > 0) {
        selectNodes(moved);
      }
      emitCurrentHtml();
      updateToolbarState();
      return;
    }

    if (range.collapsed) {
      const codeEl = document.createElement('code');
      codeEl.textContent = '\u200B';
      range.insertNode(codeEl);
      placeCaretInside(codeEl);
      isEmpty = false;
      updateToolbarState();
      return;
    }

    const fragment = range.extractContents();
    // Flatten any nested <code> inside selection
    const nestedCodes = Array.from(fragment.querySelectorAll('code'));
    for (const nc of nestedCodes) {
      unwrapElement(nc);
    }

    const hasBlocks = fragment.querySelector('div, p, li, blockquote, ul, ol') !== null;
    if (hasBlocks) {
      const walker = document.createTreeWalker(fragment, NodeFilter.SHOW_TEXT);
      const textNodes: Text[] = [];
      let current = walker.nextNode();
      while (current) {
        if ((current.textContent ?? '').trim().length > 0) {
          textNodes.push(current as Text);
        }
        current = walker.nextNode();
      }
      for (const tn of textNodes) {
        const codeEl = document.createElement('code');
        tn.parentNode?.insertBefore(codeEl, tn);
        codeEl.appendChild(tn);
      }
      const inserted = Array.from(fragment.childNodes);
      range.insertNode(fragment);
      selectNodes(inserted);
    } else {
      const codeEl = document.createElement('code');
      codeEl.appendChild(fragment);
      range.insertNode(codeEl);
      selectNodes([codeEl]);
    }

    emitCurrentHtml();
    updateToolbarState();
  }

  function applyFontSize(size: RichFontSize): void {
    const sel = ensureEditorSelection();
    if (!sel || !editorEl || sel.rangeCount === 0) return;
    openPopover = 'none';

    const range = sel.getRangeAt(0);
    if (range.collapsed) {
      const existing = findClosestStyledSpan(range.startContainer, 'fontSize');
      if (existing) {
        if (size === '12.5px') {
          existing.style.removeProperty('font-size');
          unwrapStylelessSpan(existing);
        } else {
          existing.style.fontSize = size;
        }
        emitCurrentHtml();
        updateToolbarState();
        return;
      }

      if (size !== '12.5px') {
        const span = document.createElement('span');
        span.style.fontSize = size;
        span.textContent = '\u200B';
        range.insertNode(span);
        placeCaretInside(span);
        isEmpty = false;
        updateToolbarState();
      }
      return;
    }

    try {
      document.execCommand('fontSize', false, '7');
    } catch {
      return;
    }

    const markerFonts = Array.from(editorEl.querySelectorAll('font[size="7"]'));
    const createdNodes: Node[] = [];

    for (const fontEl of markerFonts) {
      // Strip nested font-size styles inside this selection slice
      const nestedSpans = Array.from(fontEl.querySelectorAll('span'));
      for (const ns of nestedSpans) {
        ns.style.removeProperty('font-size');
        unwrapStylelessSpan(ns);
      }

      if (size === '12.5px') {
        const moved = unwrapElement(fontEl);
        createdNodes.push(...moved);
      } else {
        const span = document.createElement('span');
        span.style.fontSize = size;
        while (fontEl.firstChild) {
          span.appendChild(fontEl.firstChild);
        }
        fontEl.parentNode?.replaceChild(span, fontEl);
        createdNodes.push(span);
      }
    }

    // If resetting to normal size while entirely inside an outer font-size span, also clear outer span
    if (size === '12.5px' && createdNodes.length > 0) {
      const outer = findClosestStyledSpan(createdNodes[0].parentNode, 'fontSize');
      if (outer && (outer.textContent ?? '').trim() === createdNodes.map((n) => n.textContent ?? '').join('').trim()) {
        outer.style.removeProperty('font-size');
        unwrapStylelessSpan(outer);
      }
    }

    selectNodes(createdNodes);
    emitCurrentHtml();
    updateToolbarState();
  }

  function applyTextColor(color: string | null): void {
    const sel = ensureEditorSelection();
    if (!sel || !editorEl || sel.rangeCount === 0) return;
    openPopover = 'none';

    const range = sel.getRangeAt(0);
    if (range.collapsed) {
      const existing = findClosestStyledSpan(range.startContainer, 'color');
      if (existing) {
        if (color === null) {
          existing.style.removeProperty('color');
          unwrapStylelessSpan(existing);
        } else {
          existing.style.color = color;
        }
        emitCurrentHtml();
        updateToolbarState();
        return;
      }
      if (color !== null) {
        const span = document.createElement('span');
        span.style.color = color;
        span.textContent = '\u200B';
        range.insertNode(span);
        placeCaretInside(span);
        isEmpty = false;
        updateToolbarState();
      }
      return;
    }

    try {
      document.execCommand('foreColor', false, SENTINEL_COLOR_HEX);
    } catch {
      return;
    }

    const candidates = Array.from(editorEl.querySelectorAll('font, span'));
    const targets = candidates.filter((el) => {
      const htmlEl = el as HTMLElement;
      return isSentinelColor(htmlEl.getAttribute('color')) || isSentinelColor(htmlEl.style.color);
    });

    const createdNodes: Node[] = [];
    for (const target of targets) {
      const nested = Array.from(target.querySelectorAll('span, font'));
      for (const n of nested) {
        const nh = n as HTMLElement;
        nh.removeAttribute('color');
        nh.style.removeProperty('color');
        if (nh.tagName.toLowerCase() === 'font') {
          unwrapElement(nh);
        } else {
          unwrapStylelessSpan(nh);
        }
      }

      if (color === null) {
        const htmlEl = target as HTMLElement;
        htmlEl.removeAttribute('color');
        htmlEl.style.removeProperty('color');
        if (htmlEl.tagName.toLowerCase() === 'font' || !htmlEl.getAttribute('style')?.trim()) {
          createdNodes.push(...unwrapElement(htmlEl));
        } else {
          createdNodes.push(htmlEl);
        }
      } else {
        const span = document.createElement('span');
        const htmlEl = target as HTMLElement;
        if (htmlEl.style.fontSize) {
          span.style.fontSize = htmlEl.style.fontSize;
        }
        if (htmlEl.style.backgroundColor) {
          span.style.backgroundColor = htmlEl.style.backgroundColor;
        }
        span.style.color = color;
        while (target.firstChild) {
          span.appendChild(target.firstChild);
        }
        target.parentNode?.replaceChild(span, target);
        createdNodes.push(span);
      }
    }

    selectNodes(createdNodes);
    emitCurrentHtml();
    updateToolbarState();
  }

  function applyHighlightColor(bg: string | null): void {
    const sel = ensureEditorSelection();
    if (!sel || !editorEl || sel.rangeCount === 0) return;
    openPopover = 'none';

    const range = sel.getRangeAt(0);
    if (range.collapsed) {
      const existingMark = findClosestTag(range.startContainer, ['mark']);
      if (existingMark) {
        if (bg === null) {
          const moved = unwrapElement(existingMark);
          if (moved.length > 0) selectNodes(moved);
        } else {
          existingMark.style.backgroundColor = bg;
        }
        emitCurrentHtml();
        updateToolbarState();
        return;
      }

      const existingSpan = findClosestStyledSpan(range.startContainer, 'backgroundColor');
      if (existingSpan) {
        if (bg === null) {
          existingSpan.style.removeProperty('background-color');
          unwrapStylelessSpan(existingSpan);
        } else {
          existingSpan.style.backgroundColor = bg;
        }
        emitCurrentHtml();
        updateToolbarState();
        return;
      }

      if (bg !== null) {
        const mark = document.createElement('mark');
        mark.style.backgroundColor = bg;
        mark.textContent = '\u200B';
        range.insertNode(mark);
        placeCaretInside(mark);
        isEmpty = false;
        updateToolbarState();
      }
      return;
    }

    let ok = false;
    try {
      ok = document.execCommand('hiliteColor', false, SENTINEL_BG_RGB);
    } catch {
      ok = false;
    }
    if (!ok) {
      try {
        document.execCommand('backColor', false, SENTINEL_BG_RGB);
      } catch {
        return;
      }
    }

    const candidates = Array.from(editorEl.querySelectorAll('span, mark, font'));
    const targets = candidates.filter((el) => isSentinelBg((el as HTMLElement).style.backgroundColor));
    const createdNodes: Node[] = [];

    for (const target of targets) {
      const htmlEl = target as HTMLElement;
      const nestedMarks = Array.from(htmlEl.querySelectorAll('mark'));
      for (const nm of nestedMarks) {
        unwrapElement(nm);
      }
      const nestedSpans = Array.from(htmlEl.querySelectorAll('span'));
      for (const ns of nestedSpans) {
        ns.style.removeProperty('background-color');
        unwrapStylelessSpan(ns);
      }

      if (bg === null) {
        htmlEl.style.removeProperty('background-color');
        if (htmlEl.tagName.toLowerCase() === 'mark' || !htmlEl.getAttribute('style')?.trim()) {
          createdNodes.push(...unwrapElement(htmlEl));
        } else {
          createdNodes.push(htmlEl);
        }
      } else {
        const mark = document.createElement('mark');
        mark.style.backgroundColor = bg;

        const preservedColor = htmlEl.style.color;
        const preservedSize = htmlEl.style.fontSize;
        if (preservedColor || preservedSize) {
          const innerSpan = document.createElement('span');
          if (preservedColor) innerSpan.style.color = preservedColor;
          if (preservedSize) innerSpan.style.fontSize = preservedSize;
          while (htmlEl.firstChild) {
            innerSpan.appendChild(htmlEl.firstChild);
          }
          mark.appendChild(innerSpan);
        } else {
          while (htmlEl.firstChild) {
            mark.appendChild(htmlEl.firstChild);
          }
        }
        htmlEl.parentNode?.replaceChild(mark, htmlEl);
        createdNodes.push(mark);
      }
    }

    // If clearing highlight while still nested inside an outer <mark>, unwrap the outer mark
    if (bg === null && createdNodes.length > 0) {
      const outerMark = findClosestTag(createdNodes[0].parentNode, ['mark']);
      if (outerMark) {
        unwrapElement(outerMark);
      }
    }

    selectNodes(createdNodes);
    emitCurrentHtml();
    updateToolbarState();
  }

  function toggleBlockquote(): void {
    const sel = ensureEditorSelection();
    if (!sel || !editorEl || sel.rangeCount === 0) return;
    openPopover = 'none';

    const existingQuote = findClosestTag(sel.anchorNode, ['blockquote']);
    if (existingQuote) {
      const moved = unwrapElement(existingQuote);
      if (moved.length > 0) {
        selectNodes(moved);
      }
      emitCurrentHtml();
      updateToolbarState();
      return;
    }

    let executed = false;
    try {
      executed = document.execCommand('formatBlock', false, 'blockquote');
    } catch {
      executed = false;
    }

    if (!executed || !findClosestTag(sel.anchorNode, ['blockquote'])) {
      const range = sel.getRangeAt(0);
      const quote = document.createElement('blockquote');
      if (range.collapsed) {
        quote.appendChild(document.createElement('br'));
        range.insertNode(quote);
        placeCaretInside(quote);
      } else {
        quote.appendChild(range.extractContents());
        range.insertNode(quote);
        selectNodes([quote]);
      }
    }

    emitCurrentHtml();
    updateToolbarState();
  }

  function clearFormatting(): void {
    const sel = ensureEditorSelection();
    if (!sel || !editorEl || sel.rangeCount === 0) return;
    openPopover = 'none';

    try {
      document.execCommand('removeFormat', false);
    } catch {
      // Ignore
    }

    const range = sel.getRangeAt(0);
    // Unwrap enclosing inline/quote tags around selection
    for (const tag of ['code', 'mark', 's', 'del', 'strike', 'blockquote']) {
      const ancestor = findClosestTag(range.commonAncestorContainer, [tag]);
      if (ancestor) {
        unwrapElement(ancestor);
      }
    }

    // Strip inline styles/tags inside selected range
    if (!range.collapsed) {
      const plain = (range.cloneContents().textContent ?? '')
        .replace(/\u200B/g, '')
        .replace(/\u00A0/g, ' ');
      const frag = range.extractContents();
      const targets = Array.from(
        frag.querySelectorAll('b, strong, i, em, u, s, del, strike, code, mark, span, font')
      );
      for (const el of targets) {
        unwrapElement(el);
      }
      if (frag.childNodes.length > 0) {
        const inserted = Array.from(frag.childNodes);
        range.insertNode(frag);
        selectNodes(inserted);
      } else if (plain) {
        const tn = document.createTextNode(plain);
        range.insertNode(tn);
        selectNodes([tn]);
      }
    } else {
      const styledSpan =
        findClosestStyledSpan(range.startContainer, 'color') ??
        findClosestStyledSpan(range.startContainer, 'fontSize') ??
        findClosestStyledSpan(range.startContainer, 'backgroundColor');
      if (styledSpan) {
        unwrapElement(styledSpan);
      }
    }

    emitCurrentHtml();
    updateToolbarState();
  }

  function handlePaste(event: ClipboardEvent): void {
    if (!editorEl) return;
    openPopover = 'none';

    const imageFiles = extractClipboardImageFiles(event.clipboardData);
    if (imageFiles.length > 0) {
      event.preventDefault();
      void ingestImageFiles(imageFiles);
      return;
    }

    event.preventDefault();
    const htmlData = event.clipboardData?.getData('text/html') ?? '';
    const textData = event.clipboardData?.getData('text/plain') ?? '';

    let cleanHtml = '';
    const trimmedPlain = textData.trim();
    const plainIsSingleUrl = Boolean(trimmedPlain && sanitizeExternalHref(trimmedPlain));
    if (htmlData.trim() && !(plainIsSingleUrl && !/<a\b/i.test(htmlData))) {
      cleanHtml = sanitizeRichHtml(htmlData, { fromPaste: true });
    }
    if (!cleanHtml && textData) {
      cleanHtml = linkifyPlainTextToHtml(textData);
    } else if (cleanHtml && !/<a\b/i.test(cleanHtml) && /https?:\/\//i.test(textData) && !/<(?:b|strong|i|em|u|s|del|code|blockquote|ul|ol|li|mark|span)\b/i.test(cleanHtml)) {
      cleanHtml = linkifyPlainTextToHtml(textData);
    }
    if (!cleanHtml) return;

    let inserted = false;
    try {
      inserted = document.execCommand('insertHTML', false, cleanHtml);
    } catch {
      inserted = false;
    }

    if (!inserted) {
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0) {
        const range = sel.getRangeAt(0);
        range.deleteContents();
        const temp = document.createElement('div');
        temp.innerHTML = cleanHtml;
        const frag = document.createDocumentFragment();
        let lastNode: Node | null = null;
        while (temp.firstChild) {
          lastNode = temp.firstChild;
          frag.appendChild(lastNode);
        }
        range.insertNode(frag);
        if (lastNode) {
          const after = document.createRange();
          after.setStartAfter(lastNode);
          after.collapse(true);
          sel.removeAllRanges();
          sel.addRange(after);
        }
      }
    }

    emitCurrentHtml();
    updateToolbarState();
  }

  function handleEditorInput(): void {
    ontyping?.();
    if (!editorEl) return;
    if (isComposing) {
      isEmpty = (editorEl.textContent ?? '').replace(/\u200B/g, '').trim() === '';
      activeInlineCalc = null;
      return;
    }
    emitCurrentHtml();
    updateInlineCalcState();
  }

  function handleEditorKeydown(event: KeyboardEvent): void {
    if (isComposing || event.isComposing) return;

    if (
      event.key === 'Tab' &&
      !event.shiftKey &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.altKey &&
      activeInlineCalc
    ) {
      event.preventDefault();
      applyEditorInlineCalc();
      return;
    }

    if (event.key === ' ' || event.key === 'Enter') {
      autoLinkifyWordBeforeCaret();
    }

    if (event.key === 'Escape' && openPopover !== 'none') {
      event.preventDefault();
      event.stopPropagation();
      openPopover = 'none';
      return;
    }

    if (event.metaKey || event.ctrlKey) {
      const key = event.key.toLowerCase();
      if (key === 'b') {
        event.preventDefault();
        execSimple('bold');
      } else if (key === 'i') {
        event.preventDefault();
        execSimple('italic');
      } else if (key === 'u') {
        event.preventDefault();
        execSimple('underline');
      } else if (key === 'e') {
        event.preventDefault();
        toggleInlineCode();
      } else if (event.shiftKey && key === 'x') {
        event.preventDefault();
        execSimple('strikeThrough');
      }
    }
  }

  function handleRootFocusIn(): void {
    if (blurRaf !== null) {
      cancelAnimationFrame(blurRaf);
      blurRaf = null;
    }
    if (!focused) {
      focused = true;
      onfocuschange?.(true);
    }
    updateToolbarState();
  }

  function handleRootFocusOut(event: FocusEvent): void {
    if (lightboxAtt) return;
    const next = event.relatedTarget as Node | null;
    if (next && (rootEl?.contains(next) || lightboxEl?.contains(next))) {
      return;
    }
    if (blurRaf !== null) cancelAnimationFrame(blurRaf);
    blurRaf = requestAnimationFrame(() => {
      blurRaf = null;
      if (lightboxAtt) return;
      const activeEl = typeof document !== 'undefined' ? document.activeElement : null;
      if (!activeEl || (!rootEl?.contains(activeEl) && !lightboxEl?.contains(activeEl))) {
        focused = false;
        openPopover = 'none';
        activeLinkHref = null;
        activeInlineCalc = null;
        emitCurrentHtml();
        onfocuschange?.(false);
      }
    });
  }

  function preventToolbarFocusLoss(event: MouseEvent): void {
    event.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={rootEl}
  class="rich-editor"
  class:is-compact={compact}
  class:is-auto-hide={autoHideToolbar}
  class:is-focused={focused}
  onfocusin={handleRootFocusIn}
  onfocusout={handleRootFocusOut}
>
  <div
    class="rich-toolbar-wrap"
    class:is-hidden={!toolbarVisible}
  >
    <div class="rich-toolbar" role="toolbar" aria-label="富文本格式工具栏">
      <!-- Text formatting group -->
      <button
        type="button"
        class="rt-btn is-typo"
        class:is-active={activeBold}
        title="加粗 (⌘/Ctrl+B)"
        aria-label="加粗"
        aria-pressed={activeBold}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => execSimple('bold')}
      >
        <strong>B</strong>
      </button>

      <button
        type="button"
        class="rt-btn is-typo"
        class:is-active={activeItalic}
        title="斜体 (⌘/Ctrl+I)"
        aria-label="斜体"
        aria-pressed={activeItalic}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => execSimple('italic')}
      >
        <em>I</em>
      </button>

      <button
        type="button"
        class="rt-btn is-typo"
        class:is-active={activeUnderline}
        title="下划线 (⌘/Ctrl+U)"
        aria-label="下划线"
        aria-pressed={activeUnderline}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => execSimple('underline')}
      >
        <span class="rt-underline">U</span>
      </button>

      <button
        type="button"
        class="rt-btn is-typo"
        class:is-active={activeStrike}
        title="删除线"
        aria-label="删除线"
        aria-pressed={activeStrike}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => execSimple('strikeThrough')}
      >
        <span class="rt-strike">S</span>
      </button>

      <button
        type="button"
        class="rt-btn"
        class:is-active={activeCode}
        title="行内代码 (⌘/Ctrl+E)"
        aria-label="行内代码"
        aria-pressed={activeCode}
        onmousedown={preventToolbarFocusLoss}
        onclick={toggleInlineCode}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d={ICONS.inlineCode} />
        </svg>
      </button>

      <span class="rt-sep" aria-hidden="true"></span>

      <!-- 3-Level Font Size Toggle -->
      <div class="rt-size-group" role="group" aria-label="字号">
        {#each RICH_FONT_SIZES as item (item.id)}
          <button
            type="button"
            class="rt-size-btn"
            class:is-active={activeFontSize === item.size}
            title={`字号：${item.label} (${item.size})`}
            aria-label={`字号 ${item.label}`}
            aria-pressed={activeFontSize === item.size}
            onmousedown={preventToolbarFocusLoss}
            onclick={() => applyFontSize(item.size)}
          >
            {item.label}
          </button>
        {/each}
      </div>

      <span class="rt-sep" aria-hidden="true"></span>

      <!-- Text Color Popover Trigger -->
      <button
        type="button"
        class="rt-btn is-color-trigger"
        class:is-active={openPopover === 'color' || activeColor !== null}
        title="文字颜色"
        aria-label="文字颜色"
        aria-expanded={openPopover === 'color'}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => {
          openPopover = openPopover === 'color' ? 'none' : 'color';
        }}
      >
        <span class="rt-color-letter">A</span>
        <span
          class="rt-color-bar"
          style={activeColor ? `background:${activeColor}` : undefined}
        ></span>
      </button>

      <!-- Highlight Marker Popover Trigger -->
      <button
        type="button"
        class="rt-btn is-color-trigger"
        class:is-active={openPopover === 'highlight' || activeHighlight !== null}
        title="荧光高亮"
        aria-label="荧光高亮"
        aria-expanded={openPopover === 'highlight'}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => {
          openPopover = openPopover === 'highlight' ? 'none' : 'highlight';
        }}
      >
        <svg viewBox="0 0 16 16" width="11.5" height="11.5" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d={ICONS.highlight} />
        </svg>
        <span
          class="rt-color-bar is-highlight-bar"
          style={activeHighlight ? `background:${activeHighlight}` : undefined}
        ></span>
      </button>

      <span class="rt-sep" aria-hidden="true"></span>

      <!-- Block & List Formatting -->
      <button
        type="button"
        class="rt-btn"
        class:is-active={activeUl}
        title="无序列表"
        aria-label="无序列表"
        aria-pressed={activeUl}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => execSimple('insertUnorderedList')}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d={ICONS.bulletList} />
        </svg>
      </button>

      <button
        type="button"
        class="rt-btn"
        class:is-active={activeOl}
        title="有序列表"
        aria-label="有序列表"
        aria-pressed={activeOl}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => execSimple('insertOrderedList')}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d={ICONS.orderedList} />
        </svg>
      </button>

      <button
        type="button"
        class="rt-btn"
        class:is-active={activeQuote}
        title="引用块"
        aria-label="引用块"
        aria-pressed={activeQuote}
        onmousedown={preventToolbarFocusLoss}
        onclick={toggleBlockquote}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d={ICONS.quote} />
        </svg>
      </button>

      <button
        type="button"
        class="rt-btn"
        title="插入图片（也支持直接粘贴或拖入截图）"
        aria-label="插入图片"
        disabled={uploadingAttachment}
        onmousedown={preventToolbarFocusLoss}
        onclick={() => imageInputEl?.click()}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d={ICONS.image} />
        </svg>
      </button>

      <button
        type="button"
        class="rt-btn"
        title="清除格式"
        aria-label="清除格式"
        onmousedown={preventToolbarFocusLoss}
        onclick={clearFormatting}
      >
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d={ICONS.clearFormat} />
        </svg>
      </button>

      <input
        bind:this={imageInputEl}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        multiple
        class="rt-hidden-file"
        onchange={handleImagePickerChange}
      />

      <!-- Floating Text Color Popover -->
      {#if openPopover === 'color'}
        <div class="rt-popover" role="menu" aria-label="选择文字颜色">
          <button
            type="button"
            class="rt-popover-reset"
            class:is-selected={activeColor === null}
            onmousedown={preventToolbarFocusLoss}
            onclick={() => applyTextColor(null)}
          >
            默认
          </button>
          {#each RICH_TEXT_COLORS as swatch (swatch.value)}
            <button
              type="button"
              class="rt-swatch-btn"
              class:is-selected={colorsMatch(activeColor, swatch.value)}
              title={swatch.label}
              aria-label={`文字颜色 ${swatch.label}`}
              onmousedown={preventToolbarFocusLoss}
              onclick={() => applyTextColor(swatch.value)}
            >
              <span class="rt-swatch-dot" style={`background:${swatch.value}`}></span>
            </button>
          {/each}
        </div>
      {/if}

      <!-- Floating Highlight Marker Popover -->
      {#if openPopover === 'highlight'}
        <div class="rt-popover" role="menu" aria-label="选择高亮颜色">
          <button
            type="button"
            class="rt-popover-reset"
            class:is-selected={activeHighlight === null}
            onmousedown={preventToolbarFocusLoss}
            onclick={() => applyHighlightColor(null)}
          >
            无高亮
          </button>
          {#each RICH_HIGHLIGHT_COLORS as marker (marker.value)}
            <button
              type="button"
              class="rt-swatch-btn"
              class:is-selected={activeHighlight === marker.value}
              title={marker.label}
              aria-label={`高亮 ${marker.label}`}
              onmousedown={preventToolbarFocusLoss}
              onclick={() => applyHighlightColor(marker.value)}
            >
              <span class="rt-swatch-pill" style={`background:${marker.value}`}></span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  {#if activeLinkHref}
    <div class="rt-link-bar" role="status">
      <span class="rt-link-url" title={activeLinkHref}>{activeLinkHref}</span>
      <button
        type="button"
        class="rt-link-open-btn"
        onmousedown={preventToolbarFocusLoss}
        onclick={() => {
          const targetUrl = activeLinkHref;
          activeLinkHref = null;
          if (targetUrl) void openExternalUrl(targetUrl).catch(() => {});
        }}
      >
        打开 ↗
      </button>
      <span class="rt-link-hint">({linkShortcutLabel}+点击直达)</span>
    </div>
  {/if}

  <!-- Native ContentEditable Rich Body -->
  <div
    bind:this={editorEl}
    class="rich-editor-body zm-scroll"
    class:is-empty={isEmpty}
    class:is-drop-image={isDraggingImage}
    contenteditable="true"
    role="textbox"
    tabindex="0"
    aria-multiline="true"
    aria-label={placeholder}
    data-placeholder={placeholder}
    spellcheck="false"
    onmousedown={() => {
      if (openPopover !== 'none') {
        openPopover = 'none';
      }
    }}
    onclick={handleEditorClick}
    ondragover={handleEditorDragOver}
    ondragleave={handleEditorDragLeave}
    ondrop={handleEditorDrop}
    oncompositionstart={() => {
      isComposing = true;
    }}
    oncompositionend={() => {
      isComposing = false;
      emitCurrentHtml();
      updateInlineCalcState();
    }}
    oninput={handleEditorInput}
    onpaste={handlePaste}
    onkeydown={handleEditorKeydown}
    onkeyup={updateToolbarState}
    onmouseup={updateToolbarState}
  ></div>

  {#if focused && activeInlineCalc}
    <div class="rt-calc-bar" role="status" aria-live="polite">
      <button
        type="button"
        class="rt-calc-chip"
        title={`点击或按 Tab 填入：${activeInlineCalc.equationText}`}
        onmousedown={preventToolbarFocusLoss}
        onclick={applyEditorInlineCalc}
      >
        <span class="rt-calc-value">= {activeInlineCalc.formatted}</span>
        <span class="rt-calc-hint">· 点击/Tab填入</span>
      </button>
    </div>
  {/if}

  {#if uploadingAttachment || attachmentError}
    <div class="att-status-row" class:is-error={Boolean(attachmentError)}>
      <span>{attachmentError ?? '正在保存截图…'}</span>
      {#if attachmentError}
        <button
          type="button"
          class="att-status-close"
          aria-label="关闭提示"
          onclick={() => {
            attachmentError = null;
          }}
        >
          ×
        </button>
      {/if}
    </div>
  {/if}

  {#if attachments.length > 0}
    <div class="att-strip" aria-label="已附加的截图">
      {#each attachments as att (att)}
        <div class="att-thumb">
          <button
            type="button"
            class="att-thumb-open"
            title="点击查看大图"
            onmousedown={preventToolbarFocusLoss}
            onclick={() => {
              lightboxAtt = att;
              lightboxCopyState = 'idle';
            }}
          >
            <img
              src={resolveAttachmentUrl(att)}
              alt="便签截图"
              loading="lazy"
              draggable="false"
            />
          </button>
          <button
            type="button"
            class="att-thumb-remove"
            title="移除截图"
            aria-label="移除截图"
            onmousedown={preventToolbarFocusLoss}
            onclick={(e) => {
              e.stopPropagation();
              removeAttachment(att);
            }}
          >
            ×
          </button>
        </div>
      {/each}
    </div>
  {/if}

  {#if lightboxAtt}
    <div
      bind:this={lightboxEl}
      use:portalToBody
      class="att-lightbox-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="截图大图预览"
      tabindex="-1"
      onclick={(e) => {
        if (e.target === e.currentTarget) {
          closeLightbox();
        }
      }}
      onkeydown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          closeLightbox();
        }
      }}
    >
      <div class="att-lightbox-bar">
        <button
          type="button"
          class="att-lightbox-btn"
          onclick={() => void handleCopyLightboxImage()}
        >
          {lightboxCopyState === 'copied'
            ? '已复制 ✓'
            : lightboxCopyState === 'error'
              ? '复制失败'
              : '复制图片'}
        </button>
        <button
          type="button"
          class="att-lightbox-btn is-close"
          onclick={closeLightbox}
        >
          关闭 (Esc)
        </button>
      </div>
      <img
        class="att-lightbox-img"
        src={resolveAttachmentUrl(lightboxAtt)}
        alt="截图大图"
        draggable="false"
      />
    </div>
  {/if}
</div>

<style>
  .rich-editor {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    width: 100%;
    position: relative;
  }

  .rich-editor.is-compact {
    flex: 0 0 auto;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: var(--bg-input);
    transition: border-color 150ms cubic-bezier(0.22, 1, 0.36, 1),
      box-shadow 150ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .rich-editor.is-compact.is-focused {
    border-color: var(--border-subtle);
    box-shadow: var(--focus-ring, 0 0 0 3px var(--accent-soft));
  }

  .rich-toolbar-wrap {
    position: relative;
    z-index: 8;
    flex-shrink: 0;
    max-height: 76px;
    opacity: 1;
    overflow: visible;
    transition: max-height 160ms ease, opacity 150ms ease, margin-bottom 160ms ease;
  }

  .rich-toolbar-wrap.is-hidden {
    max-height: 0;
    opacity: 0;
    overflow: hidden;
    pointer-events: none;
    margin-bottom: 0;
  }

  .rich-toolbar {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    padding: 3px 4px;
    border-radius: 7px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    margin-bottom: 5px;
  }

  .rich-editor.is-compact .rich-toolbar {
    margin-bottom: 0;
    border: 0;
    border-bottom: 1px solid var(--border-subtle);
    border-radius: 6px 6px 0 0;
    background: transparent;
    padding: 4px 5px;
  }

  .rt-btn {
    width: 21px;
    height: 21px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text-secondary);
    font-size: 11px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color 120ms ease, color 120ms ease;
  }

  .rt-btn:hover {
    background: var(--bg-card-hover, var(--bg-chip));
    color: var(--text-primary);
  }

  .rt-btn.is-active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .rt-btn.is-typo {
    font-family: Georgia, 'Times New Roman', serif;
    font-size: 11.5px;
  }

  .rt-underline {
    text-decoration: underline;
    text-underline-offset: 1px;
  }

  .rt-strike {
    text-decoration: line-through;
  }

  .rt-btn.is-color-trigger {
    flex-direction: column;
    gap: 1px;
    padding-top: 1px;
  }

  .rt-color-letter {
    font-size: 10.5px;
    font-weight: 700;
    line-height: 1;
  }

  .rt-color-bar {
    width: 11px;
    height: 2.5px;
    border-radius: 999px;
    background: var(--text-secondary);
  }

  .rt-color-bar.is-highlight-bar {
    background: rgba(255, 224, 102, 0.85);
    border: 1px solid var(--border-subtle);
  }

  .rt-sep {
    width: 1px;
    height: 12px;
    background: var(--border-subtle);
    margin: 0 2px;
    flex-shrink: 0;
  }

  .rt-size-group {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    padding: 1px;
    border-radius: 5px;
    background: var(--bg-card);
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .rt-size-btn {
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-muted);
    font-size: 10px;
    line-height: 1;
    padding: 3px 4px;
    cursor: pointer;
    transition: background-color 120ms ease, color 120ms ease;
  }

  .rt-size-btn:hover {
    color: var(--text-primary);
  }

  .rt-size-btn.is-active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .rt-popover {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 24;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    padding: 5px 7px;
    max-width: 100%;
    border-radius: 9px;
    background: var(--bg-popover);
    -webkit-backdrop-filter: blur(22px);
    backdrop-filter: blur(22px);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-popover);
  }

  .rt-popover-reset {
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: var(--bg-chip);
    color: var(--text-secondary);
    font-size: 10.5px;
    line-height: 1.2;
    padding: 3px 6px;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 120ms ease, color 120ms ease, background-color 120ms ease;
  }

  .rt-popover-reset:hover {
    color: var(--text-primary);
    border-color: var(--accent);
  }

  .rt-popover-reset.is-selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .rt-swatch-btn {
    width: 20px;
    height: 20px;
    padding: 0;
    border: 1.5px solid transparent;
    border-radius: 50%;
    background: transparent;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: transform 120ms ease, border-color 120ms ease;
  }

  .rt-swatch-btn:hover {
    transform: scale(1.12);
  }

  .rt-swatch-btn.is-selected {
    border-color: var(--accent);
  }

  .rt-swatch-dot {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    border: 1px solid rgba(0, 0, 0, 0.14);
  }

  .rt-swatch-pill {
    width: 14px;
    height: 12px;
    border-radius: 4px;
    border: 1px solid rgba(0, 0, 0, 0.14);
  }

  /* Editable Rich Body */
  .rich-editor-body {
    position: relative;
    flex: 1;
    min-height: 0;
    width: 100%;
    padding: 2px 1px;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--zm-font-body, 12px);
    line-height: 1.55;
    outline: none;
    word-break: break-word;
    overflow-wrap: break-word;
    user-select: text;
    -webkit-user-select: text;
    cursor: text;
  }

  .rich-editor.is-compact .rich-editor-body {
    flex: 0 0 auto;
    min-height: 62px;
    max-height: 168px;
    padding: 6px 8px;
    color: var(--text-primary);
    font-size: var(--zm-font-body, 12px);
    line-height: 1.48;
  }

  .rich-editor-body.is-empty::before {
    content: attr(data-placeholder);
    position: absolute;
    top: 2px;
    left: 1px;
    right: 1px;
    color: var(--text-muted);
    pointer-events: none;
    white-space: pre-wrap;
  }

  .rich-editor.is-compact .rich-editor-body.is-empty::before {
    top: 6px;
    left: 8px;
    right: 8px;
  }

  /* Rich Element Styling (Safari 15 compliant, no nesting) */
  .rich-editor-body :global(*) {
    user-select: text;
    -webkit-user-select: text;
  }

  .rich-editor-body :global(b),
  .rich-editor-body :global(strong) {
    font-weight: 650;
    color: var(--text-primary);
  }

  .rich-editor-body :global(s),
  .rich-editor-body :global(del),
  .rich-editor-body :global(strike) {
    text-decoration: line-through;
    opacity: 0.78;
  }

  .rich-editor-body :global(code) {
    font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
    font-size: 0.9em;
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
  }

  .rich-editor-body :global(blockquote) {
    margin: 4px 0;
    padding: 2px 0 2px 9px;
    border-left: 2.5px solid var(--accent);
    color: var(--text-muted);
  }

  .rich-editor-body :global(ul),
  .rich-editor-body :global(ol) {
    margin: 3px 0;
    padding-left: 18px;
  }

  .rich-editor-body :global(li) {
    margin: calc(var(--zm-row-gap, 4px) * 0.5) 0;
  }

  .rich-editor-body :global(mark) {
    padding: 0 3px;
    border-radius: 3px;
    color: inherit;
  }

  .rich-editor-body :global(p) {
    margin: 0 0 var(--zm-row-gap, 4px);
  }

  .rich-editor-body :global(p:last-child) {
    margin-bottom: 0;
  }

  .rich-editor-body :global(a) {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
    word-break: break-all;
  }

  .rich-editor-body.is-drop-image {
    outline: 1.5px dashed var(--accent);
    outline-offset: -2px;
    border-radius: 6px;
    background: var(--accent-soft);
  }

  .rt-hidden-file {
    display: none;
  }

  .rt-link-bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 7px;
    margin: 2px 4px 2px;
    border-radius: 6px;
    background: var(--bg-chip);
    border: 1px solid var(--border-subtle);
    font-size: 10.5px;
    color: var(--text-secondary);
  }

  .rt-link-url {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-primary);
  }

  .rt-link-open-btn {
    border: 0;
    border-radius: 5px;
    background: var(--accent);
    color: var(--accent-contrast, #ffffff);
    font-size: 10px;
    font-weight: 600;
    padding: 2px 7px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .rt-link-hint {
    font-size: 9.5px;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .rt-calc-bar {
    display: flex;
    align-items: center;
    padding: 3px 4px 2px;
    flex-shrink: 0;
  }

  .rich-editor.is-compact .rt-calc-bar {
    padding: 3px 6px 4px;
    border-top: 1px solid var(--border-subtle);
  }

  .rt-calc-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    color: var(--text-primary);
    font-size: 10.5px;
    line-height: 1.4;
    font-family: inherit;
    cursor: pointer;
    transition: border-color 120ms ease, background-color 120ms ease, color 120ms ease;
  }

  .rt-calc-chip:hover {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .rt-calc-value {
    color: var(--accent);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .rt-calc-hint {
    color: var(--text-muted);
    font-size: 10px;
  }

  .att-status-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 3px 8px;
    font-size: 10.5px;
    color: var(--text-muted);
  }

  .att-status-row.is-error {
    color: var(--danger, #e5484d);
  }

  .att-status-close {
    border: 0;
    background: transparent;
    color: inherit;
    font-size: 13px;
    cursor: pointer;
    padding: 0 2px;
  }

  .att-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 5px 6px 4px;
    border-top: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .att-thumb {
    position: relative;
    height: 72px;
    min-width: 54px;
    max-width: 118px;
    border-radius: 7px;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    background: var(--bg-chip);
    flex-shrink: 0;
  }

  .att-thumb-open {
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: zoom-in;
  }

  .att-thumb-open img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .att-thumb-remove {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgba(15, 23, 42, 0.72);
    color: #ffffff;
    font-size: 12px;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0;
    transition: opacity 120ms ease, background-color 120ms ease;
  }

  .att-thumb:hover .att-thumb-remove,
  .att-thumb-remove:focus-visible {
    opacity: 1;
  }

  .att-thumb-remove:hover {
    background: var(--danger, #e5484d);
  }

  .att-lightbox-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9999;
    background: rgba(10, 14, 24, 0.84);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 12px;
  }

  .att-lightbox-bar {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .att-lightbox-btn {
    border: 1px solid rgba(255, 255, 255, 0.22);
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
    font-size: 11.5px;
    padding: 4px 11px;
    cursor: pointer;
    transition: background-color 120ms ease;
  }

  .att-lightbox-btn:hover {
    background: rgba(255, 255, 255, 0.24);
  }

  .att-lightbox-img {
    max-width: calc(100vw - 24px);
    max-height: calc(100vh - 64px);
    object-fit: contain;
    border-radius: 8px;
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.45);
  }

  @media (prefers-reduced-motion: reduce) {
    .rich-editor.is-compact,
    .rich-toolbar-wrap,
    .rt-btn,
    .rt-size-btn,
    .rt-popover-reset,
    .rt-swatch-btn,
    .rt-calc-chip {
      transition-duration: 0ms;
    }
  }
</style>
