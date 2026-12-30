import type { NoteDto, UpdateNoteInput } from '../ipc/types';

export const PRIVACY_MASK_TITLE = '隐私备忘';
export const PRIVACY_MASK_HINT = '隐私内容 · 悬停或点击查看';
export const PRIVACY_MASK_COMPACT_HINT = '隐私内容 · 点击查看';

export const PRIVACY_PALETTE_TITLE = `🔒 ${PRIVACY_MASK_TITLE}`;
export const PRIVACY_PALETTE_SNIPPET = '已开启隐私遮罩 · 打开后可临时查看';

export interface PaletteNoteDisplay {
  title: string;
  snippet: string;
  masked: boolean;
}

export function isNotePrivate(
  note: Pick<NoteDto, 'isPrivate'> | null | undefined
): boolean {
  return Boolean(note?.isPrivate);
}

export function shouldMaskNoteContent(
  isPrivate: boolean,
  revealed: boolean,
  editing: boolean
): boolean {
  return Boolean(isPrivate) && !revealed && !editing;
}

export function formatPaletteNoteDisplay(
  note: Pick<NoteDto, 'title' | 'isPrivate'>,
  plainSnippet: string
): PaletteNoteDisplay {
  if (isNotePrivate(note)) {
    return {
      title: PRIVACY_PALETTE_TITLE,
      snippet: PRIVACY_PALETTE_SNIPPET,
      masked: true
    };
  }
  return {
    title: note.title,
    snippet: plainSnippet,
    masked: false
  };
}

export function buildNotePrivacyPatch(
  note: Pick<NoteDto, 'id' | 'version' | 'isPrivate'>,
  nextPrivate: boolean
): UpdateNoteInput {
  return {
    id: note.id,
    isPrivate: nextPrivate,
    expectedVersion: note.version,
    baseIsPrivate: isNotePrivate(note)
  };
}
