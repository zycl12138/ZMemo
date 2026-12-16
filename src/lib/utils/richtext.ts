/**
 * Lightweight client-side rich-text sanitizer & plain-text utilities for ZMemo notes.
 * Zero dependencies; backwards-compatible with plain-text notes stored in `notes.content`.
 */

export const RICH_FONT_SIZES = [
  { id: 'sm', label: '小', size: '11px' },
  { id: 'md', label: '正', size: '12.5px' },
  { id: 'lg', label: '大', size: '15px' }
] as const;

export type RichFontSize = (typeof RICH_FONT_SIZES)[number]['size'];

export const RICH_TEXT_COLORS = [
  { label: '红', value: '#E5484D' },
  { label: '橙', value: '#F76B15' },
  { label: '绿', value: '#2E9E5B' },
  { label: '蓝', value: '#0A84FF' },
  { label: '紫', value: '#8E5CF6' },
  { label: '粉', value: '#D6409F' }
] as const;

export const RICH_HIGHLIGHT_COLORS = [
  { label: '淡黄', value: 'rgba(255, 224, 102, 0.42)', rgb: '255,224,102' },
  { label: '淡粉', value: 'rgba(255, 168, 198, 0.38)', rgb: '255,168,198' },
  { label: '淡绿', value: 'rgba(134, 239, 172, 0.36)', rgb: '134,239,172' },
  { label: '淡蓝', value: 'rgba(147, 197, 253, 0.38)', rgb: '147,197,253' }
] as const;

const ALLOWED_TAGS = new Set([
  'b',
  'strong',
  'i',
  'em',
  'u',
  's',
  'del',
  'code',
  'blockquote',
  'ul',
  'ol',
  'li',
  'br',
  'p',
  'div',
  'mark',
  'span'
]);

const DROP_WITH_CONTENT_TAGS = new Set([
  'script',
  'style',
  'iframe',
  'object',
  'embed',
  'applet',
  'noscript',
  'template',
  'head',
  'title',
  'meta',
  'link',
  'svg',
  'math',
  'canvas',
  'audio',
  'video',
  'form',
  'input',
  'button',
  'textarea',
  'select',
  'option'
]);

const BLOCK_TAGS = new Set([
  'p',
  'div',
  'li',
  'blockquote',
  'ul',
  'ol',
  'h1',
  'h2',
  'h3',
  'h4',
  'h5',
  'h6',
  'pre',
  'section',
  'article',
  'header',
  'footer',
  'tr'
]);

const ALLOWED_FONT_SIZES = new Set<string>(['11px', '12.5px', '15px']);

const SAFE_HEX_RE = /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/;
const SAFE_RGB_RE =
  /^rgb\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*\)$/i;
const SAFE_RGBA_RE =
  /^rgba\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(0(?:\.\d+)?|1(?:\.0+)?|\.\d+)\s*\)$/i;

const WHITELISTED_HTML_TAG_RE =
  /<\/?(?:b|strong|i|em|u|s|del|strike|code|blockquote|ul|ol|li|br|p|div|mark|span|font)(?:\s+[^>]*)?\s*\/?>/i;

export interface SanitizeRichHtmlOptions {
  /** When true (e.g. external clipboard paste), drops opaque neutral page backgrounds. */
  fromPaste?: boolean;
}

function isValidChannel(n: number): boolean {
  return Number.isInteger(n) && n >= 0 && n <= 255;
}

export function sanitizeTextColor(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (SAFE_HEX_RE.test(trimmed)) {
    return trimmed.toUpperCase();
  }
  const rgb = SAFE_RGB_RE.exec(trimmed);
  if (rgb) {
    const r = Number(rgb[1]);
    const g = Number(rgb[2]);
    const b = Number(rgb[3]);
    if (isValidChannel(r) && isValidChannel(g) && isValidChannel(b)) {
      return `rgb(${r}, ${g}, ${b})`;
    }
  }
  return null;
}

export function sanitizeFontSize(raw: string): RichFontSize | null {
  const normalized = raw.trim().toLowerCase().replace(/\s+/g, '');
  if (ALLOWED_FONT_SIZES.has(normalized)) {
    return normalized as RichFontSize;
  }
  return null;
}

export function sanitizeHighlightColor(
  raw: string,
  options?: SanitizeRichHtmlOptions
): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  const rgba = SAFE_RGBA_RE.exec(trimmed);
  if (rgba) {
    const r = Number(rgba[1]);
    const g = Number(rgba[2]);
    const b = Number(rgba[3]);
    const a = Number(rgba[4]);
    if (!isValidChannel(r) || !isValidChannel(g) || !isValidChannel(b) || !Number.isFinite(a)) {
      return null;
    }
    if (a <= 0 || a > 1) return null;
    const key = `${r},${g},${b}`;
    const preset = RICH_HIGHLIGHT_COLORS.find((item) => item.rgb === key);
    if (preset) {
      return preset.value;
    }
    if (options?.fromPaste && a > 0.65) {
      return null;
    }
    const clampedAlpha = Number(a.toFixed(2));
    return `rgba(${r}, ${g}, ${b}, ${clampedAlpha})`;
  }

  if (!options?.fromPaste && SAFE_HEX_RE.test(trimmed)) {
    return trimmed.toUpperCase();
  }

  return null;
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function parseInlineStyle(styleAttr: string): Map<string, string> {
  const result = new Map<string, string>();
  const declarations = styleAttr.split(';');
  for (const decl of declarations) {
    const colonIdx = decl.indexOf(':');
    if (colonIdx <= 0) continue;
    const prop = decl.slice(0, colonIdx).trim().toLowerCase();
    const val = decl
      .slice(colonIdx + 1)
      .replace(/!important/gi, '')
      .trim();
    if (prop && val) {
      result.set(prop, val);
    }
  }
  return result;
}

function mapLegacyFontSize(sizeAttr: string): RichFontSize | null {
  const n = Number.parseInt(sizeAttr.trim(), 10);
  if (!Number.isFinite(n)) return null;
  if (n <= 2) return '11px';
  if (n === 3) return '12.5px';
  return '15px';
}

function sanitizeNode(
  node: Node,
  targetDoc: Document,
  options?: SanitizeRichHtmlOptions
): Node | DocumentFragment | null {
  if (node.nodeType === 3 /* TEXT_NODE */) {
    const text = (node.textContent ?? '').replace(/\u200B/g, '');
    if (!text) return null;
    return targetDoc.createTextNode(text);
  }

  if (node.nodeType !== 1 /* ELEMENT_NODE */) {
    return null;
  }

  const el = node as Element;
  const rawTag = el.tagName.toLowerCase();

  if (DROP_WITH_CONTENT_TAGS.has(rawTag)) {
    return null;
  }

  // Convert legacy WebKit execCommand tags to contract-whitelisted semantic tags
  let tag = rawTag;
  const styleMap = parseInlineStyle(el.getAttribute('style') ?? '');

  if (rawTag === 'strike') {
    tag = 's';
  } else if (rawTag === 'font') {
    tag = 'span';
    const colorAttr = el.getAttribute('color');
    if (colorAttr && !styleMap.has('color')) {
      styleMap.set('color', colorAttr);
    }
    const sizeAttr = el.getAttribute('size');
    if (sizeAttr && !styleMap.has('font-size')) {
      const mapped = mapLegacyFontSize(sizeAttr);
      if (mapped) styleMap.set('font-size', mapped);
    }
  }

  const childrenFrag = targetDoc.createDocumentFragment();
  for (let child = el.firstChild; child !== null; child = child.nextSibling) {
    const cleanChild = sanitizeNode(child, targetDoc, options);
    if (cleanChild) {
      childrenFrag.appendChild(cleanChild);
    }
  }

  if (!ALLOWED_TAGS.has(tag)) {
    // Preserve block line breaks when unwrapping pasted unknown block tags (e.g. <h1>, <section>)
    if (BLOCK_TAGS.has(rawTag) && childrenFrag.childNodes.length > 0) {
      const wrapper = targetDoc.createElement('div');
      wrapper.appendChild(childrenFrag);
      return wrapper;
    }
    return childrenFrag.childNodes.length > 0 ? childrenFrag : null;
  }

  if (tag === 'br') {
    return targetDoc.createElement('br');
  }

  const cleanEl = targetDoc.createElement(tag);

  if (tag === 'span' || tag === 'mark') {
    const allowedDecls: string[] = [];

    if (tag === 'span') {
      const colorVal = styleMap.get('color');
      if (colorVal) {
        const safeColor = sanitizeTextColor(colorVal);
        if (safeColor) {
          allowedDecls.push(`color: ${safeColor}`);
        }
      }

      const fontSizeVal = styleMap.get('font-size');
      if (fontSizeVal) {
        const safeSize = sanitizeFontSize(fontSizeVal);
        if (safeSize) {
          allowedDecls.push(`font-size: ${safeSize}`);
        }
      }
    }

    const bgVal = styleMap.get('background-color');
    if (bgVal) {
      const safeBg = sanitizeHighlightColor(bgVal, options);
      if (safeBg) {
        allowedDecls.push(`background-color: ${safeBg}`);
      }
    }

    if (allowedDecls.length > 0) {
      cleanEl.setAttribute('style', allowedDecls.join('; '));
    } else if (tag === 'span') {
      // Unwrap empty/styleless spans to prevent nested span bloat
      return childrenFrag.childNodes.length > 0 ? childrenFrag : null;
    }
  }

  cleanEl.appendChild(childrenFrag);

  // Drop empty inline wrappers produced by deleted selections
  if (
    (tag === 'b' ||
      tag === 'strong' ||
      tag === 'i' ||
      tag === 'em' ||
      tag === 'u' ||
      tag === 's' ||
      tag === 'del' ||
      tag === 'code' ||
      tag === 'mark' ||
      tag === 'span') &&
    cleanEl.childNodes.length === 0
  ) {
    return null;
  }

  return cleanEl;
}

function fallbackSanitizeRichHtml(raw: string): string {
  const withoutDangerous = raw
    .replace(/<(script|style|iframe|object|embed|svg|math|noscript|template)[^>]*>[\s\S]*?<\/\1>/gi, '')
    .replace(/<(script|style|iframe|object|embed|svg|math|noscript|template)[^>]*\/?>/gi, '');
  return withoutDangerous.replace(/<\/?([a-zA-Z0-9-]+)(?:\s[^>]*)?>/g, (match, name: string) => {
    const tag = name.toLowerCase();
    if (!ALLOWED_TAGS.has(tag)) return '';
    if (match.startsWith('</')) return `</${tag}>`;
    return tag === 'br' ? '<br>' : `<${tag}>`;
  });
}

/**
 * Sanitizes rich HTML using a strict DOM-based whitelist (tags & inline styles).
 * Uses DOMParser so scripts and event handlers never execute during parsing.
 */
export function sanitizeRichHtml(raw: string, options?: SanitizeRichHtmlOptions): string {
  if (!raw) return '';

  if (typeof DOMParser !== 'undefined') {
    const parser = new DOMParser();
    const parsed = parser.parseFromString(raw, 'text/html');
    const outDoc = parser.parseFromString('', 'text/html');
    const container = outDoc.createElement('div');

    for (let child = parsed.body.firstChild; child !== null; child = child.nextSibling) {
      const clean = sanitizeNode(child, outDoc, options);
      if (clean) {
        container.appendChild(clean);
      }
    }

    return container.innerHTML;
  }

  return fallbackSanitizeRichHtml(raw);
}

/**
 * Detects whether a note string already contains whitelisted rich-text HTML markup.
 */
export function hasRichHtmlMarkup(raw: string): boolean {
  return WHITELISTED_HTML_TAG_RE.test(raw);
}

/**
 * Extracts clean plain text from rich HTML (or returns plain text unchanged)
 * for collapsed previews and empty-state checks.
 */
export function richHtmlToPlainText(raw: string): string {
  if (!raw) return '';

  if (!hasRichHtmlMarkup(raw)) {
    return raw.replace(/\u200B/g, '').replace(/\u00A0/g, ' ').replace(/\r\n?/g, '\n');
  }

  if (typeof DOMParser !== 'undefined') {
    const parser = new DOMParser();
    const parsed = parser.parseFromString(raw, 'text/html');
    const parts: string[] = [];

    const walk = (node: Node): void => {
      if (node.nodeType === 3 /* TEXT_NODE */) {
        const text = (node.textContent ?? '').replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
        if (text) parts.push(text);
        return;
      }
      if (node.nodeType !== 1 /* ELEMENT_NODE */) return;

      const el = node as Element;
      const tag = el.tagName.toLowerCase();
      if (DROP_WITH_CONTENT_TAGS.has(tag)) return;

      if (tag === 'br') {
        parts.push('\n');
        return;
      }

      const isBlock = BLOCK_TAGS.has(tag);
      if (isBlock && parts.length > 0 && !parts[parts.length - 1].endsWith('\n')) {
        parts.push('\n');
      }

      for (let child = el.firstChild; child !== null; child = child.nextSibling) {
        walk(child);
      }

      if (isBlock && parts.length > 0 && !parts[parts.length - 1].endsWith('\n')) {
        parts.push('\n');
      }
    };

    walk(parsed.body);

    return parts
      .join('')
      .replace(/[ \t]+\n/g, '\n')
      .replace(/\n{3,}/g, '\n\n')
      .trim();
  }

  return raw
    .replace(/<(script|style|iframe)[^>]*>[\s\S]*?<\/\1>/gi, '')
    .replace(/<br\s*\/?>/gi, '\n')
    .replace(/<\/(?:p|div|li|blockquote)>/gi, '\n')
    .replace(/<[^>]+>/g, '')
    .replace(/&nbsp;/gi, ' ')
    .replace(/&amp;/gi, '&')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&quot;/gi, '"')
    .replace(/&#39;/gi, "'")
    .replace(/\u200B/g, '')
    .trim();
}

/**
 * Backwards-compatible note normalizer:
 * - Plain text (no whitelisted HTML tags) -> escapes HTML entities and converts `\n` to `<br>`.
 * - Rich HTML -> runs through `sanitizeRichHtml`.
 * - Empty / whitespace-only HTML (`<br>`, `<div><br></div>`, `<p></p>`) -> normalizes to `""`.
 */
export function normalizeNoteHtml(raw: string): string {
  if (!raw) return '';

  if (!hasRichHtmlMarkup(raw)) {
    const cleaned = raw.replace(/\u200B/g, '').replace(/\r\n?/g, '\n');
    if (cleaned.replace(/\u00A0/g, ' ').trim() === '') {
      return '';
    }
    return escapeHtml(cleaned).replace(/\n/g, '<br>');
  }

  const sanitized = sanitizeRichHtml(raw);
  if (richHtmlToPlainText(sanitized).trim() === '') {
    return '';
  }
  return sanitized;
}
