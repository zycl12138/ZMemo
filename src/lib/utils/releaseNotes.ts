/**
 * Lightweight, zero-dependency release notes parser and post-update trigger helper.
 * Converts user-facing Markdown release notes into structured, XSS-safe UI sections
 * (no raw `###`/`-`/`**`/`backticks` exposed to end users, and zero `innerHTML`).
 */

export interface BundledReleaseNote {
  version: string;
  date: string | null;
  body: string;
}

export type ReleaseNoteInlineSpan =
  | { kind: 'text'; text: string }
  | { kind: 'bold'; text: string }
  | { kind: 'code'; text: string };

export interface ReleaseNoteSection {
  icon: string | null;
  title: string;
  bullets: ReleaseNoteInlineSpan[][];
  paragraphs: ReleaseNoteInlineSpan[][];
}

export function normalizeReleaseVersion(raw: string | null | undefined): string {
  if (!raw) return '';
  return raw.trim().replace(/^v/i, '');
}

/**
 * Split a leading emoji / pictograph icon from a section title like "⚡ 极致低耗性能优化".
 * Keeps plain text titles untouched.
 */
export function splitLeadingIcon(rawTitle: string): { icon: string | null; title: string } {
  const trimmed = rawTitle.trim();
  if (!trimmed) return { icon: null, title: '' };
  const match = /^([\p{Extended_Pictographic}\u2600-\u27BF][\uFE0F\u200D\p{Extended_Pictographic}]*)\s+(.+)$/u.exec(
    trimmed
  );
  if (match) {
    return {
      icon: match[1].trim(),
      title: match[2].trim()
    };
  }
  return { icon: null, title: trimmed };
}

/**
 * Parse inline `**bold**` and `` `code/shortcut` `` spans into plain structured tokens.
 * Unmatched markers degrade cleanly to plain text; HTML tags stay literal text (never injected).
 */
export function parseInlineSpans(raw: string): ReleaseNoteInlineSpan[] {
  const text = raw.trim();
  if (!text) return [];

  const spans: ReleaseNoteInlineSpan[] = [];
  const tokenRe = /`([^`\n]+)`|\*\*([^*\n]+)\*\*/g;
  let cursor = 0;
  let match: RegExpExecArray | null;

  const pushText = (chunk: string): void => {
    if (!chunk) return;
    const prev = spans[spans.length - 1];
    if (prev && prev.kind === 'text') {
      prev.text += chunk;
    } else {
      spans.push({ kind: 'text', text: chunk });
    }
  };

  while ((match = tokenRe.exec(text)) !== null) {
    if (match.index > cursor) {
      pushText(text.slice(cursor, match.index));
    }
    if (match[1] !== undefined) {
      const code = match[1].trim();
      if (code) {
        spans.push({ kind: 'code', text: code });
      }
    } else if (match[2] !== undefined) {
      const bold = match[2].trim();
      if (bold) {
        spans.push({ kind: 'bold', text: bold });
      }
    }
    cursor = match.index + match[0].length;
  }

  if (cursor < text.length) {
    pushText(text.slice(cursor));
  }

  return spans;
}

function isTopBannerHeading(title: string): boolean {
  return /^ZMemo\s+v?\d+\.\d+/i.test(title) && /更新内容|Release|Changelog/i.test(title);
}

/**
 * Parse Markdown release notes into clean, readable cards.
 * - Drops redundant top banner lines like `## ZMemo v0.4.2 更新内容`
 * - Groups bullets and paragraphs under `##` / `###` headings
 * - Merges indented bullet continuation lines naturally
 */
export function parseReleaseNotesMarkdown(raw: string | null | undefined): ReleaseNoteSection[] {
  if (!raw || !raw.trim()) return [];
  const lines = raw.replace(/\r\n?/g, '\n').split('\n');

  const sections: ReleaseNoteSection[] = [];
  let current: ReleaseNoteSection | null = null;
  let lastBulletRaw: string | null = null;

  const flushBullet = (): void => {
    if (lastBulletRaw === null) return;
    if (!current) {
      current = { icon: '✨', title: '本次更新亮点', bullets: [], paragraphs: [] };
      sections.push(current);
    }
    const parsed = parseInlineSpans(lastBulletRaw);
    if (parsed.length > 0) {
      current.bullets.push(parsed);
    }
    lastBulletRaw = null;
  };

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (!trimmed) {
      flushBullet();
      continue;
    }

    const headingMatch = /^(#{1,4})\s+(.+)$/.exec(trimmed);
    if (headingMatch) {
      flushBullet();
      const level = headingMatch[1].length;
      const headingText = headingMatch[2].trim();
      if (level <= 2 && isTopBannerHeading(headingText)) {
        continue;
      }
      const { icon, title } = splitLeadingIcon(headingText);
      if (!title) continue;
      current = { icon, title, bullets: [], paragraphs: [] };
      sections.push(current);
      continue;
    }

    const bulletMatch = /^[-*•]\s+(.+)$/.exec(trimmed);
    if (bulletMatch) {
      flushBullet();
      lastBulletRaw = bulletMatch[1].trim();
      continue;
    }

    if (lastBulletRaw !== null && /^\s{2,}/.test(rawLine)) {
      lastBulletRaw = `${lastBulletRaw} ${trimmed}`;
      continue;
    }

    flushBullet();
    if (!current) {
      current = { icon: '✨', title: '本次更新亮点', bullets: [], paragraphs: [] };
      sections.push(current);
    }
    const spans = parseInlineSpans(trimmed);
    if (spans.length > 0) {
      current.paragraphs.push(spans);
    }
  }

  flushBullet();
  return sections.filter((s) => s.bullets.length > 0 || s.paragraphs.length > 0);
}

export function findReleaseNoteForVersion(
  bundledNotes: readonly BundledReleaseNote[],
  version: string | null | undefined
): BundledReleaseNote | null {
  const target = normalizeReleaseVersion(version);
  if (!target) return null;
  for (const note of bundledNotes) {
    if (normalizeReleaseVersion(note.version) === target) {
      return note;
    }
  }
  return null;
}

export interface WhatsNewCheckParams {
  currentVersion: string | null | undefined;
  lastSeenVersion: string | null | undefined;
  onboardingDone: boolean;
  collapsed: boolean;
  bundledNotes: readonly BundledReleaseNote[];
}

/**
 * Determine whether the post-update "What's New" modal should appear right now.
 * - Never interrupts fresh-install onboarding
 * - Never pops up while drawer is collapsed/autostart-hidden
 * - Appears at most once per version (until `lastSeenVersion` matches `currentVersion`)
 * - Requires actual structured release content for `currentVersion`
 */
export function resolveWhatsNewToShow(params: WhatsNewCheckParams): BundledReleaseNote | null {
  if (!params.onboardingDone || params.collapsed) return null;
  const current = normalizeReleaseVersion(params.currentVersion);
  if (!current) return null;
  const seen = normalizeReleaseVersion(params.lastSeenVersion);
  if (seen === current) return null;
  const entry = findReleaseNoteForVersion(params.bundledNotes, current);
  if (!entry) return null;
  if (parseReleaseNotesMarkdown(entry.body).length === 0) return null;
  return entry;
}
