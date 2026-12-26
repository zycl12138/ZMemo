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

const RICH_FORMAT_TAGS = new Set([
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
  'mark',
  'span',
  'a',
  'img'
]);

const ALLOWED_TAGS = new Set([...RICH_FORMAT_TAGS, 'br', 'p', 'div']);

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

const SAFE_ATTACHMENT_FILENAME_RE = /^[A-Za-z0-9_-]{6,64}\.(?:webp|png|jpe?g)$/i;
const PLAIN_URL_RE = /https?:\/\/[^\s<>"'\u3000-\u303F\uFF00-\uFFEF\u4E00-\u9FFF]+/gi;

// Matches closing tags `</tag>`, bare/self-closing tags `<tag>` / `<tag/>`, or opening tags
// with valid `name=value` HTML attributes — never plain-text comparisons like `if (x<b && y>0)`.
const WHITELISTED_HTML_TAG_RE =
  /(?:<\/(?:b|strong|i|em|u|s|del|strike|code|blockquote|ul|ol|li|br|p|div|mark|span|font|a|img)\s*>|<(?:b|strong|i|em|u|s|del|strike|code|blockquote|ul|ol|li|br|p|div|mark|span|font|a|img)(?:\s+[a-zA-Z_:][a-zA-Z0-9_.:-]*\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))*\s*\/?>)/i;

const RICH_FORMAT_TAG_RE =
  /<\/?(?:b|strong|i|em|u|s|del|code|blockquote|ul|ol|li|mark|span|a|img)(?:\s[^>]*)?>/i;

export function sanitizeExternalHref(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 2048) return null;
  if (/[\u0000-\u001F\u007F]/.test(trimmed)) return null;
  if (!/^https?:\/\//i.test(trimmed)) return null;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null;
    if (!parsed.hostname) return null;
    return trimmed;
  } catch {
    return null;
  }
}

export function sanitizeAttachmentFilename(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  return SAFE_ATTACHMENT_FILENAME_RE.test(trimmed) ? trimmed : null;
}

function trimMatchedUrl(raw: string): string {
  let url = raw;
  while (url.length > 0) {
    const last = url[url.length - 1];
    if ('.,;:!?'.includes(last)) {
      url = url.slice(0, -1);
      continue;
    }
    if (last === ')') {
      const opens = (url.match(/\(/g) ?? []).length;
      const closes = (url.match(/\)/g) ?? []).length;
      if (closes > opens) {
        url = url.slice(0, -1);
        continue;
      }
    }
    if (last === ']') {
      const opens = (url.match(/\[/g) ?? []).length;
      const closes = (url.match(/\]/g) ?? []).length;
      if (closes > opens) {
        url = url.slice(0, -1);
        continue;
      }
    }
    if (last === '}') {
      const opens = (url.match(/\{/g) ?? []).length;
      const closes = (url.match(/\}/g) ?? []).length;
      if (closes > opens) {
        url = url.slice(0, -1);
        continue;
      }
    }
    break;
  }
  return url;
}

export interface TextLinkSegment {
  text: string;
  href: string | null;
}

/**
 * Splits plain text into plain segments and safe `http://`/`https://` URL segments.
 */
export function splitTextWithLinks(text: string): TextLinkSegment[] {
  if (!text) return [];
  const segments: TextLinkSegment[] = [];
  PLAIN_URL_RE.lastIndex = 0;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = PLAIN_URL_RE.exec(text)) !== null) {
    const rawMatched = match[0];
    const cleanUrl = trimMatchedUrl(rawMatched);
    const safeUrl = sanitizeExternalHref(cleanUrl);
    if (!safeUrl) continue;
    if (match.index > lastIndex) {
      segments.push({ text: text.slice(lastIndex, match.index), href: null });
    }
    segments.push({ text: cleanUrl, href: safeUrl });
    lastIndex = match.index + cleanUrl.length;
    if (cleanUrl.length < rawMatched.length) {
      PLAIN_URL_RE.lastIndex = lastIndex;
    }
  }
  if (lastIndex < text.length) {
    segments.push({ text: text.slice(lastIndex), href: null });
  }
  return segments;
}

export function extractFirstUrl(raw: string): string | null {
  if (!raw) return null;
  const plain = hasRichHtmlMarkup(raw) ? richHtmlToPlainText(raw) : raw;
  const segments = splitTextWithLinks(plain);
  for (const seg of segments) {
    if (seg.href) return seg.href;
  }
  return null;
}

/**
 * Like `escapePlainTextToHtml`, additionally wrapping valid `http://`/`https://` URLs
 * in safe external `<a>` anchors.
 */
export function linkifyPlainTextToHtml(text: string): string {
  if (!text) return '';
  const cleaned = text.replace(/\u200B/g, '').replace(/\r\n?/g, '\n');
  return cleaned
    .split('\n')
    .map((line) => {
      const normalizedSpaces = line.replace(/\u00A0/g, ' ');
      const segments = splitTextWithLinks(normalizedSpaces);
      if (segments.length === 0) return '';
      const rawJoined = segments
        .map((seg) => {
          if (seg.href) {
            const safeHref = escapeHtml(seg.href);
            const label = escapeHtml(seg.text);
            return `<a href="${safeHref}" target="_blank" rel="noopener noreferrer">${label}</a>`;
          }
          return escapeHtml(seg.text)
            .replace(/ {2,}/g, (m) => ` ${'&nbsp;'.repeat(m.length - 1)}`);
        })
        .join('');
      return rawJoined
        .replace(/^ +/, (m) => '&nbsp;'.repeat(m.length))
        .replace(/ +$/, (m) => '&nbsp;'.repeat(m.length));
    })
    .join('<br>');
}

/**
 * Extracts validated attachment filenames referenced via `<img data-zmemo-att="...">`.
 */
export function extractAttachmentsFromHtml(raw: string): string[] {
  if (!raw) return [];
  const found: string[] = [];
  const seen = new Set<string>();
  const re = /data-zmemo-att\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"'=<>`]+))/gi;
  let match: RegExpExecArray | null;
  while ((match = re.exec(raw)) !== null) {
    const candidate = match[1] ?? match[2] ?? match[3] ?? '';
    const safe = sanitizeAttachmentFilename(candidate);
    if (safe && !seen.has(safe)) {
      seen.add(safe);
      found.push(safe);
    }
  }
  return found;
}

/**
 * Strips `<img ...>` attachment tags from stored HTML so `contenteditable` only renders
 * clean text/formatting while screenshots live in the dedicated thumbnail strip.
 */
export function stripAttachmentTagsFromHtml(raw: string): string {
  if (!raw || !/<img\b/i.test(raw)) return raw;
  return raw.replace(/<img\b[^>]*\/?>/gi, '');
}

/**
 * Recombines canonical body HTML and validated attachment filenames into stored `notes.content`.
 */
export function combineNoteBodyAndAttachments(
  bodyCanonical: string,
  attachments: readonly string[]
): string {
  const validAtts: string[] = [];
  const seen = new Set<string>();
  for (const att of attachments) {
    const safe = sanitizeAttachmentFilename(att);
    if (safe && !seen.has(safe)) {
      seen.add(safe);
      validAtts.push(safe);
    }
  }
  const cleanBody = stripAttachmentTagsFromHtml(bodyCanonical).trim();
  if (validAtts.length === 0) {
    return stripAttachmentTagsFromHtml(bodyCanonical);
  }
  const imgTags = validAtts
    .map((att) => `<img data-zmemo-att="${att}" alt="截图">`)
    .join('');
  if (!cleanBody) {
    return imgTags;
  }
  if (hasRichHtmlMarkup(bodyCanonical)) {
    return `${stripAttachmentTagsFromHtml(bodyCanonical)}${imgTags}`;
  }
  return `${escapePlainTextToHtml(bodyCanonical)}${imgTags}`;
}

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

function decodeHtmlEntities(text: string): string {
  return text.replace(
    /&(?:nbsp|lt|gt|quot|apos|amp|#\d+|#x[0-9a-fA-F]+);/gi,
    (entity) => {
      const lower = entity.toLowerCase();
      if (lower === '&nbsp;') return ' ';
      if (lower === '&lt;') return '<';
      if (lower === '&gt;') return '>';
      if (lower === '&quot;') return '"';
      if (lower === '&apos;' || lower === '&#39;' || lower === '&#x27;') return "'";
      if (lower === '&amp;') return '&';
      if (lower.startsWith('&#x')) {
        const cp = Number.parseInt(lower.slice(3, -1), 16);
        return Number.isFinite(cp) && cp > 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : entity;
      }
      if (lower.startsWith('&#')) {
        const cp = Number.parseInt(lower.slice(2, -1), 10);
        return Number.isFinite(cp) && cp > 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : entity;
      }
      return entity;
    }
  );
}

/**
 * Escapes raw plain text into safe HTML suitable for `contenteditable` insertion or rendering,
 * preserving line breaks, leading/trailing spaces, and consecutive spaces without ever
 * interpreting HTML-like substrings as markup.
 */
export function escapePlainTextToHtml(text: string): string {
  if (!text) return '';
  const cleaned = text.replace(/\u200B/g, '').replace(/\r\n?/g, '\n');
  return cleaned
    .split('\n')
    .map((line) => {
      const normalizedSpaces = line.replace(/\u00A0/g, ' ');
      const escaped = escapeHtml(normalizedSpaces);
      return escaped
        .replace(/^ +/, (m) => '&nbsp;'.repeat(m.length))
        .replace(/ +$/, (m) => '&nbsp;'.repeat(m.length))
        .replace(/ {2,}/g, (m) => ` ${'&nbsp;'.repeat(m.length - 1)}`);
    })
    .join('<br>');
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

  if (tag === 'img') {
    const att = sanitizeAttachmentFilename(el.getAttribute('data-zmemo-att') ?? '');
    if (!att) return null;
    const imgEl = targetDoc.createElement('img');
    imgEl.setAttribute('data-zmemo-att', att);
    imgEl.setAttribute('alt', '截图');
    return imgEl;
  }

  if (tag === 'a') {
    const safeHref = sanitizeExternalHref(el.getAttribute('href') ?? '');
    if (!safeHref) {
      return childrenFrag.childNodes.length > 0 ? childrenFrag : null;
    }
    if (childrenFrag.childNodes.length === 0) {
      return null;
    }
    const anchorEl = targetDoc.createElement('a');
    anchorEl.setAttribute('href', safeHref);
    anchorEl.setAttribute('target', '_blank');
    anchorEl.setAttribute('rel', 'noopener noreferrer');
    anchorEl.appendChild(childrenFrag);
    return anchorEl;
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
  let strippedAnchorDepth = 0;
  return withoutDangerous.replace(/<\/?([a-zA-Z0-9-]+)([^>]*)>/g, (match, name: string, attrPart: string) => {
    const tag = name.toLowerCase();
    if (!ALLOWED_TAGS.has(tag)) return '';
    if (match.startsWith('</')) {
      if (tag === 'a' && strippedAnchorDepth > 0) {
        strippedAnchorDepth -= 1;
        return '';
      }
      if (tag === 'img') return '';
      return `</${tag}>`;
    }
    if (tag === 'br') return '<br>';
    if (tag === 'img') {
      const attMatch = /data-zmemo-att\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i.exec(attrPart);
      const safeAtt = sanitizeAttachmentFilename(attMatch?.[1] ?? attMatch?.[2] ?? attMatch?.[3] ?? '');
      return safeAtt ? `<img data-zmemo-att="${safeAtt}" alt="截图">` : '';
    }
    if (tag === 'a') {
      const hrefMatch = /href\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i.exec(attrPart);
      const rawHref = decodeHtmlEntities(hrefMatch?.[1] ?? hrefMatch?.[2] ?? hrefMatch?.[3] ?? '');
      const safeHref = sanitizeExternalHref(rawHref);
      if (!safeHref) {
        strippedAnchorDepth += 1;
        return '';
      }
      return `<a href="${escapeHtml(safeHref)}" target="_blank" rel="noopener noreferrer">`;
    }
    return `<${tag}>`;
  });
}

function hasRichFormattingElements(root: Element): boolean {
  for (let child = root.firstChild; child !== null; child = child.nextSibling) {
    if (child.nodeType !== 1 /* ELEMENT_NODE */) continue;
    const el = child as Element;
    if (RICH_FORMAT_TAGS.has(el.tagName.toLowerCase())) {
      return true;
    }
    if (hasRichFormattingElements(el)) {
      return true;
    }
  }
  return false;
}

function isEmptyPlaceholderBlock(el: Element): boolean {
  let brCount = 0;
  for (let child = el.firstChild; child !== null; child = child.nextSibling) {
    if (child.nodeType === 3 /* TEXT_NODE */) {
      if ((child.textContent ?? '').replace(/\u200B/g, '') !== '') {
        return false;
      }
    } else if (child.nodeType === 1 && (child as Element).tagName.toLowerCase() === 'br') {
      brCount += 1;
      if (brCount > 1) return false;
    } else {
      return false;
    }
  }
  return brCount === 1;
}

function isLastMeaningfulChild(parent: Element, target: Node): boolean {
  for (let sib = target.nextSibling; sib !== null; sib = sib.nextSibling) {
    if (sib.nodeType === 3 /* TEXT_NODE */) {
      if ((sib.textContent ?? '').replace(/\u200B/g, '') !== '') {
        return false;
      }
    } else if (sib.nodeType === 1 /* ELEMENT_NODE */) {
      return false;
    }
  }
  return parent.firstChild !== null;
}

function extractPlainTextFromDom(root: Element): string {
  const lines: string[] = [''];
  let afterBlock = false;
  let hasInlineOnCurrentLine = false;

  const pushNewLine = (): void => {
    lines.push('');
    hasInlineOnCurrentLine = false;
    afterBlock = false;
  };

  const walk = (node: Node, insideBlock: Element | null): void => {
    if (node.nodeType === 3 /* TEXT_NODE */) {
      const text = (node.textContent ?? '').replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
      if (!text) return;
      if (afterBlock) {
        pushNewLine();
      }
      lines[lines.length - 1] += text;
      hasInlineOnCurrentLine = true;
      return;
    }
    if (node.nodeType !== 1 /* ELEMENT_NODE */) return;

    const el = node as Element;
    const tag = el.tagName.toLowerCase();
    if (DROP_WITH_CONTENT_TAGS.has(tag)) return;

    if (tag === 'br') {
      // A single trailing <br> at the end of a non-empty block is a browser line-end sentinel
      if (insideBlock !== null && isLastMeaningfulChild(insideBlock, el)) {
        return;
      }
      pushNewLine();
      return;
    }

    if (tag === 'img') {
      const safeAtt = sanitizeAttachmentFilename(el.getAttribute('data-zmemo-att') ?? '');
      if (!safeAtt) return;
      if (afterBlock) {
        pushNewLine();
      }
      lines[lines.length - 1] += hasInlineOnCurrentLine ? ' [图片]' : '[图片]';
      hasInlineOnCurrentLine = true;
      return;
    }

    if (BLOCK_TAGS.has(tag)) {
      if (hasInlineOnCurrentLine || afterBlock) {
        pushNewLine();
      }
      if (isEmptyPlaceholderBlock(el)) {
        afterBlock = true;
        return;
      }
      for (let child = el.firstChild; child !== null; child = child.nextSibling) {
        walk(child, el);
      }
      afterBlock = true;
      return;
    }

    for (let child = el.firstChild; child !== null; child = child.nextSibling) {
      walk(child, insideBlock);
    }
  };

  for (let child = root.firstChild; child !== null; child = child.nextSibling) {
    walk(child, null);
  }

  return lines.join('\n');
}

function extractPlainTextFromFallbackHtml(raw: string): string {
  const withoutDangerous = raw
    .replace(/<(script|style|iframe|object|embed|svg|math|noscript|template)[^>]*>[\s\S]*?<\/\1>/gi, '')
    .replace(/<(script|style|iframe|object|embed|svg|math|noscript|template)[^>]*\/?>/gi, '');

  const normalized = withoutDangerous
    .replace(/<(div|p)(?:\s[^>]*)?><br\s*\/?><\/\1>/gi, '<zm-empty-block>')
    .replace(/<br\s*\/?>(?=<\/(?:div|p|li)>)/gi, '');

  const lines: string[] = [''];
  let afterBlock = false;
  let hasInlineOnCurrentLine = false;

  const pushNewLine = (): void => {
    lines.push('');
    hasInlineOnCurrentLine = false;
    afterBlock = false;
  };

  const tokens = normalized.split(/(<[^>]+>)/g);
  for (const token of tokens) {
    if (!token) continue;
    if (token.startsWith('<') && token.endsWith('>')) {
      const lower = token.toLowerCase();
      if (lower === '<zm-empty-block>') {
        if (hasInlineOnCurrentLine || afterBlock) {
          pushNewLine();
        }
        afterBlock = true;
        continue;
      }
      if (/^<br\b/.test(lower)) {
        pushNewLine();
        continue;
      }
      if (/^<img\b/.test(lower)) {
        const attMatch = /data-zmemo-att\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i.exec(token);
        const safeAtt = sanitizeAttachmentFilename(attMatch?.[1] ?? attMatch?.[2] ?? attMatch?.[3] ?? '');
        if (safeAtt) {
          if (afterBlock) {
            pushNewLine();
          }
          lines[lines.length - 1] += hasInlineOnCurrentLine ? ' [图片]' : '[图片]';
          hasInlineOnCurrentLine = true;
        }
        continue;
      }
      const openMatch = /^<([a-z0-9-]+)\b/.exec(lower);
      if (openMatch && BLOCK_TAGS.has(openMatch[1])) {
        if (hasInlineOnCurrentLine || afterBlock) {
          pushNewLine();
        }
        continue;
      }
      const closeMatch = /^<\/([a-z0-9-]+)\s*>$/.exec(lower);
      if (closeMatch && BLOCK_TAGS.has(closeMatch[1])) {
        afterBlock = true;
      }
      continue;
    }

    const decoded = decodeHtmlEntities(token).replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
    if (!decoded) continue;
    if (afterBlock) {
      pushNewLine();
    }
    lines[lines.length - 1] += decoded;
    hasInlineOnCurrentLine = true;
  }

  return lines.join('\n');
}

function sanitizeToDomContainer(
  raw: string,
  options?: SanitizeRichHtmlOptions
): Element {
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

  return container;
}

/**
 * Sanitizes rich HTML using a strict DOM-based whitelist (tags & inline styles).
 * Uses DOMParser so scripts and event handlers never execute during parsing.
 */
export function sanitizeRichHtml(raw: string, options?: SanitizeRichHtmlOptions): string {
  if (!raw) return '';

  if (typeof DOMParser !== 'undefined') {
    return sanitizeToDomContainer(raw, options).innerHTML;
  }

  return fallbackSanitizeRichHtml(raw);
}

/**
 * Serializes `contenteditable` DOM HTML (`editorEl.innerHTML`) into the canonical stored note format.
 * - Always sanitizes directly as HTML (NEVER misclassifies tag-free DOM HTML like `A &amp; B` as plain text).
 * - When the sanitized DOM has NO rich formatting elements (only plain text + `<br>`/`<div>`/`<p>`),
 *   serializes cleanly back to plain text (preserving spaces & line breaks) unless the decoded text
 *   itself looks like whitelisted HTML tags (in which case it stays HTML-encoded inside a whitelisted tag).
 * - Empty / whitespace-only DOM normalizes to `""`.
 */
export function serializeEditorHtml(editorInnerHtml: string): string {
  if (!editorInnerHtml) return '';

  if (typeof DOMParser !== 'undefined') {
    const container = sanitizeToDomContainer(editorInnerHtml);
    if (hasRichFormattingElements(container)) {
      if (extractPlainTextFromDom(container).trim() === '') {
        return '';
      }
      return container.innerHTML;
    }

    const plain = extractPlainTextFromDom(container);
    if (plain.trim() === '') {
      return '';
    }
    if (hasRichHtmlMarkup(plain)) {
      const sanitized = container.innerHTML;
      return hasRichHtmlMarkup(sanitized) ? sanitized : `<div>${sanitized}</div>`;
    }
    return plain;
  }

  const sanitized = fallbackSanitizeRichHtml(editorInnerHtml);
  if (RICH_FORMAT_TAG_RE.test(sanitized)) {
    if (extractPlainTextFromFallbackHtml(sanitized).trim() === '') {
      return '';
    }
    return sanitized;
  }

  const plain = extractPlainTextFromFallbackHtml(sanitized);
  if (plain.trim() === '') {
    return '';
  }
  if (hasRichHtmlMarkup(plain)) {
    return hasRichHtmlMarkup(sanitized) ? sanitized : `<div>${sanitized}</div>`;
  }
  return plain;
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
    return extractPlainTextFromDom(parsed.body)
      .replace(/[ \t]+\n/g, '\n')
      .replace(/\n{3,}/g, '\n\n')
      .trim();
  }

  return extractPlainTextFromFallbackHtml(raw)
    .replace(/[ \t]+\n/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

/**
 * Backwards-compatible note normalizer for rendering into `contenteditable`:
 * - Plain text (no whitelisted HTML tags) -> escapes HTML entities, preserves spaces, and converts `\n` to `<br>`.
 * - Rich HTML -> runs through `sanitizeRichHtml`.
 * - Empty / whitespace-only content (`""`, `"   "`, `<br>`, `<div><br></div>`, `<p></p>`) -> normalizes to `""`.
 */
export function normalizeNoteHtml(raw: string): string {
  if (!raw) return '';

  if (!hasRichHtmlMarkup(raw)) {
    const cleaned = raw.replace(/\u200B/g, '').replace(/\r\n?/g, '\n');
    if (cleaned.replace(/\u00A0/g, ' ').trim() === '') {
      return '';
    }
    return escapePlainTextToHtml(cleaned);
  }

  const sanitized = sanitizeRichHtml(raw);
  if (richHtmlToPlainText(sanitized).trim() === '') {
    return '';
  }
  return sanitized;
}
