import type { GroupDto, NoteDto } from '../ipc/types';
import { SKIN_MANIFESTS } from '../skins/registry';
import type { ConcreteSkinId } from '../skins/types';
import { formatPaletteNoteDisplay, isNotePrivate, PRIVACY_MASK_TITLE } from './privacyMask';
import { richHtmlToPlainText } from './richtext';

export type CommandPaletteActionId =
  | 'new-note'
  | 'clipboard-capture'
  | 'open-compose-sticky'
  | 'open-archive'
  | 'open-trash'
  | 'open-settings-shortcuts'
  | 'open-settings'
  | 'toggle-click-through'
  | 'restore-click-through'
  | 'toggle-pet-visibility'
  | 'open-pet-hub'
  | 'switch-skin'
  | 'export-backup';

export interface CommandPaletteActionItem {
  kind: 'action';
  id: string;
  actionId: CommandPaletteActionId;
  payload?: string;
  title: string;
  subtitle?: string;
  shortcutHint?: string;
  keywords: readonly string[];
  section: 'actions' | 'skins';
  badge?: string;
}

export interface CommandPaletteNoteItem {
  kind: 'note';
  id: string;
  noteId: string;
  title: string;
  snippet: string;
  groupName: string | null;
  groupColor: string | null;
  isPinned: boolean;
  isDone: boolean;
  isOverdue: boolean;
  isPrivate: boolean;
}

export type CommandPaletteItem = CommandPaletteActionItem | CommandPaletteNoteItem;

export interface BuildDefaultPaletteActionsOptions {
  isMac: boolean;
  currentSkinId: ConcreteSkinId;
  petVisible: boolean;
  clickThroughCount: number;
  clipboardShortcut?: string;
  clickThroughShortcut?: string;
}

export interface CommandPaletteFilterResult {
  actions: CommandPaletteActionItem[];
  notes: CommandPaletteNoteItem[];
  skins: CommandPaletteActionItem[];
  flat: CommandPaletteItem[];
  totalMatchedNotes: number;
}

const EMPTY_QUERY_MAX_ACTIONS = 6;
const EMPTY_QUERY_MAX_NOTES = 6;
const SEARCH_MAX_ACTIONS = 8;
const SEARCH_MAX_SKINS = 5;
const SEARCH_MAX_NOTES = 12;
const SEARCH_MAX_TOTAL_ROWS = 20;
const SNIPPET_MAX_CHARS = 84;
const MAX_RICH_PLAIN_CACHE = 2000;

const richPlainTextCache = new Map<string, string>();

const SKIN_EXTRA_KEYWORDS: Record<ConcreteSkinId, readonly string[]> = {
  'macos-native': ['苹果', '原生', '毛玻璃', 'mac', 'macos', 'apple', 'glass'],
  'windows-native': ['微软', '原生', '流光', '云母', 'win', 'windows', 'fluent', 'mica'],
  'creamy-puppy': ['奶油', '小狗', '治愈', '可爱', '手绘', 'puppy', 'dog', 'cream'],
  'strawberry-journal': ['草莓', '奶昔', '手账', '粉色', '和纸', 'strawberry', 'pink', 'journal'],
  'pixel-pet': ['像素', '宠物机', '掌机', '元气', '复古', 'pixel', 'retro'],
  'cloud-cat': ['云朵', '奶猫', '绘本', '小猫', '柔蓝', 'cloud', 'cat'],
  'aurora-glass': ['极光', '液态', '深色', '暗黑', '玻璃', 'aurora', 'dark', 'jiguang'],
  'craft-paper': ['牛皮纸', '信纸', '极简', '手写', '暖棕', 'craft', 'paper', 'kraft'],
  'cyber-neon': ['赛博', '暗夜', '终端', '霓虹', '深色', '激光', 'cyber', 'neon', 'dark', 'terminal']
};

function formatShortcutHint(raw: string | undefined, isMac: boolean): string | undefined {
  const trimmed = raw?.trim();
  if (!trimmed) return undefined;
  const parts = trimmed
    .split('+')
    .map((p) => p.trim())
    .filter(Boolean);
  if (parts.length === 0) return undefined;

  if (isMac) {
    return parts
      .map((part) => {
        const lower = part.toLowerCase();
        if (lower === 'commandorcontrol' || lower === 'cmdorctrl' || lower === 'cmd' || lower === 'command' || lower === 'meta' || lower === 'super') {
          return '⌘';
        }
        if (lower === 'alt' || lower === 'option') return '⌥';
        if (lower === 'shift') return '⇧';
        if (lower === 'control' || lower === 'ctrl') return '⌃';
        return part.length === 1 ? part.toUpperCase() : part;
      })
      .join('');
  }

  return parts
    .map((part) => {
      const lower = part.toLowerCase();
      if (lower === 'commandorcontrol' || lower === 'cmdorctrl' || lower === 'control' || lower === 'ctrl') {
        return 'Ctrl';
      }
      if (lower === 'alt' || lower === 'option') return 'Alt';
      if (lower === 'shift') return 'Shift';
      if (lower === 'meta' || lower === 'super' || lower === 'cmd' || lower === 'command') {
        return 'Win';
      }
      return part.length === 1 ? part.toUpperCase() : part;
    })
    .join('+');
}

function getFastPlainText(raw: string): string {
  if (!raw) return '';
  // Fast path: plain text without HTML tags avoids DOMParser completely
  if (raw.indexOf('<') === -1) {
    return raw.replace(/\u200B/g, '').replace(/\u00A0/g, ' ');
  }
  const cached = richPlainTextCache.get(raw);
  if (cached !== undefined) {
    return cached;
  }
  const plain = richHtmlToPlainText(raw);
  if (richPlainTextCache.size >= MAX_RICH_PLAIN_CACHE) {
    richPlainTextCache.clear();
  }
  richPlainTextCache.set(raw, plain);
  return plain;
}

function formatSnippet(plain: string, title: string): string {
  if (!plain) return '';
  const collapsed = plain.replace(/\s+/g, ' ').trim();
  if (!collapsed || collapsed === title) return '';
  if (collapsed.length <= SNIPPET_MAX_CHARS) return collapsed;
  return `${collapsed.slice(0, SNIPPET_MAX_CHARS - 1).trimEnd()}…`;
}

function toNoteItem(
  note: NoteDto,
  plainText: string,
  group: GroupDto | null,
  nowMs: number
): CommandPaletteNoteItem {
  const rawTitle = note.title.trim();
  const resolvedTitle =
    rawTitle ||
    plainText
      .split('\n')
      .map((line) => line.trim())
      .find(Boolean)
      ?.slice(0, 48) ||
    '无标题便签';

  const plainSnippet = formatSnippet(plainText, resolvedTitle);
  const display = formatPaletteNoteDisplay(
    { title: resolvedTitle, isPrivate: note.isPrivate },
    plainSnippet
  );

  return {
    kind: 'note',
    id: `note:${note.id}`,
    noteId: note.id,
    title: display.title,
    snippet: display.snippet,
    groupName: group ? group.name : null,
    groupColor: group ? group.color : null,
    isPinned: note.isPinned,
    isDone: note.isDone,
    isOverdue: note.remindAt !== null && !note.isDone && note.remindAt < nowMs,
    isPrivate: display.masked
  };
}

export function buildDefaultPaletteActions(
  opts: BuildDefaultPaletteActionsOptions
): CommandPaletteActionItem[] {
  const clipboardHint = formatShortcutHint(opts.clipboardShortcut, opts.isMac);
  const clickThroughHint = formatShortcutHint(opts.clickThroughShortcut, opts.isMac);

  const primaryActions: CommandPaletteActionItem[] = [
    {
      kind: 'action',
      id: 'action:new-note',
      actionId: 'new-note',
      title: '新建便签',
      subtitle: '聚焦输入框快速记一条',
      shortcutHint: opts.isMac ? '⌘N' : 'Ctrl+N',
      keywords: [
        '新建',
        '添加',
        '创建',
        '便签',
        '待办',
        '记一条',
        'new',
        'add',
        'create',
        'note',
        'todo',
        'xinjian'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:clipboard-capture',
      actionId: 'clipboard-capture',
      title: '从剪贴板收录',
      subtitle: '将当前剪贴板内容存为便签',
      shortcutHint: clipboardHint,
      keywords: [
        '剪贴板',
        '剪切板',
        '粘贴',
        '收录',
        '抓取',
        '复制',
        'clipboard',
        'paste',
        'capture',
        'jiantieban'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:open-compose-sticky',
      actionId: 'open-compose-sticky',
      title: '打开桌面速记胶囊',
      subtitle: '呼出置顶无框悬浮速记窗',
      keywords: [
        '速记',
        '胶囊',
        '悬浮',
        '撕出',
        '便利贴',
        'compose',
        'sticky',
        'quick',
        'suji',
        'jiaonang'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:open-archive',
      actionId: 'open-archive',
      title: '历史与复盘',
      subtitle: '查看已完成与归档便签记录',
      keywords: [
        '历史',
        '复盘',
        '归档',
        '已完成',
        '记录',
        'archive',
        'history',
        'review',
        'lishi',
        'fupan',
        'guidang'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:open-settings-shortcuts',
      actionId: 'open-settings-shortcuts',
      title: '快捷键设置',
      subtitle: '配置全局唤起、穿透与速记热键',
      keywords: [
        '快捷键',
        '热键',
        '键位',
        '设置',
        'shortcut',
        'shortcuts',
        'hotkey',
        'keybind',
        'kuaijiejian'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:toggle-pet-visibility',
      actionId: 'toggle-pet-visibility',
      title: opts.petVisible ? '隐藏桌宠' : '显示桌宠',
      subtitle: opts.petVisible ? '暂时收起桌面陪伴宠物' : '唤出桌面小满 / 陪伴宠物',
      keywords: [
        '小满',
        '宠物',
        '桌宠',
        '隐藏',
        '显示',
        '陪伴',
        'pet',
        'xiaoman',
        'hide',
        'show',
        'chongwu',
        'zhuochong'
      ],
      section: 'actions',
      badge: opts.petVisible ? '显示中' : '已隐藏'
    },
    {
      kind: 'action',
      id: 'action:toggle-click-through',
      actionId: 'toggle-click-through',
      title: '切换悬浮便签穿透',
      subtitle: '让置顶便签忽略鼠标点击不挡操作',
      shortcutHint: clickThroughHint,
      keywords: [
        '穿透',
        '鼠标穿透',
        '点击穿透',
        '悬浮',
        'click-through',
        'clickthrough',
        'passthrough',
        'chuantou'
      ],
      section: 'actions',
      badge: opts.clickThroughCount > 0 ? `${opts.clickThroughCount} 个穿透中` : undefined
    },
    {
      kind: 'action',
      id: 'action:restore-click-through',
      actionId: 'restore-click-through',
      title: '恢复全部穿透便签',
      subtitle:
        opts.clickThroughCount > 0
          ? `立即恢复 ${opts.clickThroughCount} 个穿透中的悬浮便签`
          : '取消所有悬浮窗的点击穿透状态',
      shortcutHint: clickThroughHint,
      keywords: [
        '恢复穿透',
        '取消穿透',
        '穿透',
        '恢复',
        '解锁',
        'restore',
        'click-through',
        'clickthrough',
        'huifu',
        'chuantou'
      ],
      section: 'actions',
      badge: opts.clickThroughCount > 0 ? `${opts.clickThroughCount}` : undefined
    },
    {
      kind: 'action',
      id: 'action:open-pet-hub',
      actionId: 'open-pet-hub',
      title: '打开桌宠空间',
      subtitle: '查看小满养成、番茄钟、远行与道具',
      keywords: [
        '小满',
        '宠物',
        '桌宠',
        '空间',
        '养成',
        '番茄钟',
        '盲盒',
        'pet',
        'hub',
        'xiaoman',
        'pomodoro'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:open-trash',
      actionId: 'open-trash',
      title: '打开回收站',
      subtitle: '找回或彻底清理最近删除的便签',
      keywords: [
        '回收站',
        '垃圾桶',
        '已删除',
        '恢复',
        'trash',
        'bin',
        'deleted',
        'recycle',
        'huishouzhan'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:open-settings',
      actionId: 'open-settings',
      title: '打开应用设置',
      subtitle: '外观、磁吸停靠、提醒与更新偏好',
      shortcutHint: opts.isMac ? '⌘,' : 'Ctrl+,',
      keywords: [
        '设置',
        '偏好',
        '选项',
        '配置',
        'settings',
        'preferences',
        'config',
        'shezhi'
      ],
      section: 'actions'
    },
    {
      kind: 'action',
      id: 'action:export-backup',
      actionId: 'export-backup',
      title: '导出数据备份',
      subtitle: '将全部分组与便签导出为本地备份',
      keywords: [
        '备份',
        '导出',
        '迁移',
        'json',
        'markdown',
        'backup',
        'export',
        'beifen',
        'daochu'
      ],
      section: 'actions'
    }
  ];

  // If there are currently click-through stickies, promote restore-click-through into top 6
  if (opts.clickThroughCount > 0) {
    const restoreIdx = primaryActions.findIndex((item) => item.actionId === 'restore-click-through');
    if (restoreIdx > 5) {
      const [restoreAction] = primaryActions.splice(restoreIdx, 1);
      primaryActions.splice(2, 0, restoreAction);
    }
  }

  const skinActions: CommandPaletteActionItem[] = SKIN_MANIFESTS.map((skin) => ({
    kind: 'action',
    id: `skin:${skin.id}`,
    actionId: 'switch-skin',
    payload: skin.id,
    title: `切换皮肤：${skin.name}`,
    subtitle: skin.subtitle,
    keywords: [
      '皮肤',
      '主题',
      '外观',
      '换肤',
      'skin',
      'theme',
      'pifu',
      'zhuti',
      skin.id,
      skin.name,
      skin.subtitle,
      skin.category,
      ...SKIN_EXTRA_KEYWORDS[skin.id]
    ],
    section: 'skins',
    badge: skin.id === opts.currentSkinId ? '当前' : undefined
  }));

  return [...primaryActions, ...skinActions];
}

function scoreActionItem(
  item: CommandPaletteActionItem,
  tokens: readonly string[],
  normalizedQuery: string
): number {
  const titleLower = item.title.toLowerCase();
  const subtitleLower = (item.subtitle ?? '').toLowerCase();
  const keywordsLower = item.keywords.map((kw) => kw.toLowerCase());

  let score = 0;

  for (let i = 0; i < tokens.length; i += 1) {
    const tok = tokens[i];
    let tokenScore = 0;

    if (titleLower.startsWith(tok)) {
      tokenScore = 45;
    } else if (titleLower.includes(tok)) {
      tokenScore = 32;
    } else {
      for (let k = 0; k < keywordsLower.length; k += 1) {
        const kw = keywordsLower[k];
        if (kw === tok) {
          tokenScore = Math.max(tokenScore, 28);
          break;
        }
        if (kw.startsWith(tok)) {
          tokenScore = Math.max(tokenScore, 22);
        } else if (kw.includes(tok)) {
          tokenScore = Math.max(tokenScore, 15);
        }
      }
      if (tokenScore === 0 && subtitleLower.includes(tok)) {
        tokenScore = 10;
      }
    }

    if (tokenScore === 0) {
      return -1;
    }
    score += tokenScore;
  }

  if (titleLower === normalizedQuery) {
    score += 200;
  } else if (titleLower.startsWith(normalizedQuery)) {
    score += 130;
  } else if (titleLower.includes(normalizedQuery)) {
    score += 80;
  }

  return score;
}

function capCombinedBuckets(
  actions: CommandPaletteActionItem[],
  notes: CommandPaletteNoteItem[],
  skins: CommandPaletteActionItem[]
): {
  actions: CommandPaletteActionItem[];
  notes: CommandPaletteNoteItem[];
  skins: CommandPaletteActionItem[];
} {
  let outActions = actions.slice(0, SEARCH_MAX_ACTIONS);
  let outNotes = notes.slice(0, SEARCH_MAX_NOTES);
  let outSkins = skins.slice(0, SEARCH_MAX_SKINS);

  const total = outActions.length + outNotes.length + outSkins.length;
  if (total <= SEARCH_MAX_TOTAL_ROWS) {
    return { actions: outActions, notes: outNotes, skins: outSkins };
  }

  // Trim overflow cleanly when all three buckets match simultaneously so rendered rows stay <= 20
  let excess = total - SEARCH_MAX_TOTAL_ROWS;
  if (excess > 0 && outSkins.length > 4) {
    const cut = Math.min(excess, outSkins.length - 4);
    outSkins = outSkins.slice(0, outSkins.length - cut);
    excess -= cut;
  }
  if (excess > 0 && outActions.length > 6) {
    const cut = Math.min(excess, outActions.length - 6);
    outActions = outActions.slice(0, outActions.length - cut);
    excess -= cut;
  }
  if (excess > 0 && outNotes.length > 10) {
    const cut = Math.min(excess, outNotes.length - 10);
    outNotes = outNotes.slice(0, outNotes.length - cut);
  }

  return { actions: outActions, notes: outNotes, skins: outSkins };
}

export function filterCommandPalette(
  query: string,
  actions: readonly CommandPaletteActionItem[],
  notes: readonly NoteDto[],
  groups: readonly GroupDto[],
  nowMs: number = Date.now()
): CommandPaletteFilterResult {
  const groupMap = new Map<string, GroupDto>();
  for (let i = 0; i < groups.length; i += 1) {
    groupMap.set(groups[i].id, groups[i]);
  }

  const trimmed = query.trim();

  // Empty query: compact primary actions + recent/pinned active notes; hide skin rows
  if (!trimmed) {
    const defaultActions: CommandPaletteActionItem[] = [];
    for (let i = 0; i < actions.length; i += 1) {
      if (actions[i].section === 'actions') {
        defaultActions.push(actions[i]);
        if (defaultActions.length >= EMPTY_QUERY_MAX_ACTIONS) break;
      }
    }

    const activeEligible: NoteDto[] = [];
    for (let i = 0; i < notes.length; i += 1) {
      const n = notes[i];
      if (n.deletedAt != null || n.isArchived) continue;
      activeEligible.push(n);
    }

    activeEligible.sort((a, b) => {
      if (a.isDone !== b.isDone) return a.isDone ? 1 : -1;
      if (a.isPinned !== b.isPinned) return a.isPinned ? -1 : 1;
      if (a.updatedAt !== b.updatedAt) return b.updatedAt - a.updatedAt;
      return b.createdAt - a.createdAt;
    });

    const topNotes = activeEligible.slice(0, EMPTY_QUERY_MAX_NOTES).map((note) => {
      const plain = isNotePrivate(note) ? '' : getFastPlainText(note.content);
      const group = note.groupId ? groupMap.get(note.groupId) ?? null : null;
      return toNoteItem(note, plain, group, nowMs);
    });

    return {
      actions: defaultActions,
      notes: topNotes,
      skins: [],
      flat: [...defaultActions, ...topNotes],
      totalMatchedNotes: activeEligible.length
    };
  }

  const tokens = trimmed.toLowerCase().split(/\s+/).filter(Boolean);
  const normalizedQuery = tokens.join(' ');
  const tokenCount = tokens.length;

  // 1. Score actions and skins
  const scoredActions: { item: CommandPaletteActionItem; score: number; index: number }[] = [];
  const scoredSkins: { item: CommandPaletteActionItem; score: number; index: number }[] = [];

  for (let i = 0; i < actions.length; i += 1) {
    const item = actions[i];
    const score = scoreActionItem(item, tokens, normalizedQuery);
    if (score < 0) continue;
    if (item.section === 'skins') {
      scoredSkins.push({ item, score, index: i });
    } else {
      scoredActions.push({ item, score, index: i });
    }
  }

  scoredActions.sort((a, b) => b.score - a.score || a.index - b.index);
  scoredSkins.sort((a, b) => b.score - a.score || a.index - b.index);

  // 2. Score notes (avoid formatting snippets for non-top items)
  interface ScoredNoteEntry {
    note: NoteDto;
    group: GroupDto | null;
    plain: string | null;
    score: number;
  }
  const scoredNotes: ScoredNoteEntry[] = [];

  for (let i = 0; i < notes.length; i += 1) {
    const note = notes[i];
    if (note.deletedAt != null) continue;

    const notePrivate = isNotePrivate(note);
    const titleLower = note.title.toLowerCase();
    const group = note.groupId ? groupMap.get(note.groupId) ?? null : null;
    const groupLower = group ? group.name.toLowerCase() : '';
    const privacyLabelLower = PRIVACY_MASK_TITLE.toLowerCase();

    let plain: string | null = null;
    let plainLower: string | null = null;
    let matchedAll = true;
    let titleMatchCount = 0;
    let titlePrefixCount = 0;
    let groupMatchCount = 0;
    let contentMatchCount = 0;

    for (let t = 0; t < tokenCount; t += 1) {
      const tok = tokens[t];
      const inTitle = titleLower.includes(tok);
      const inGroup = groupLower.length > 0 && groupLower.includes(tok);

      if (inTitle) {
        titleMatchCount += 1;
        if (titleLower.startsWith(tok)) {
          titlePrefixCount += 1;
        }
        continue;
      }

      if (inGroup) {
        groupMatchCount += 1;
        continue;
      }

      if (notePrivate) {
        if (privacyLabelLower.includes(tok)) {
          groupMatchCount += 1;
          continue;
        }
        matchedAll = false;
        break;
      }

      if (note.content) {
        if (plainLower === null) {
          plain = getFastPlainText(note.content);
          plainLower = plain.toLowerCase();
        }
        if (plainLower.includes(tok)) {
          contentMatchCount += 1;
          continue;
        }
      }

      matchedAll = false;
      break;
    }

    if (!matchedAll) continue;

    let score = 0;
    if (titleLower === normalizedQuery) {
      score += 400;
    } else if (titleLower.startsWith(normalizedQuery)) {
      score += 300;
    } else if (titleLower.includes(normalizedQuery)) {
      score += 220;
    } else if (titleMatchCount === tokenCount) {
      score += 180 + titlePrefixCount * 16;
    } else if (titleMatchCount > 0) {
      score += 110 + titlePrefixCount * 14 + titleMatchCount * 12;
    } else if (groupMatchCount > 0) {
      score += 60 + groupMatchCount * 10;
    } else {
      score += 30 + contentMatchCount * 6;
    }

    // Active & pinned notes always rank above done/archived peers within the same match tier
    if (!note.isDone) score += 50;
    if (!note.isArchived) score += 30;
    if (note.isPinned && !note.isDone) score += 25;
    else if (note.isPinned) score += 10;

    scoredNotes.push({ note, group, plain, score });
  }

  scoredNotes.sort((a, b) => {
    if (a.score !== b.score) return b.score - a.score;
    if (a.note.isDone !== b.note.isDone) return a.note.isDone ? 1 : -1;
    if (a.note.isPinned !== b.note.isPinned) return a.note.isPinned ? -1 : 1;
    if (a.note.updatedAt !== b.note.updatedAt) return b.note.updatedAt - a.note.updatedAt;
    return b.note.createdAt - a.note.createdAt;
  });

  const totalMatchedNotes = scoredNotes.length;
  const topScoredNotes = scoredNotes.slice(0, SEARCH_MAX_NOTES);
  const noteItems = topScoredNotes.map((entry) => {
    const plainText = isNotePrivate(entry.note)
      ? ''
      : entry.plain !== null
        ? entry.plain
        : getFastPlainText(entry.note.content);
    return toNoteItem(entry.note, plainText, entry.group, nowMs);
  });

  const capped = capCombinedBuckets(
    scoredActions.map((e) => e.item),
    noteItems,
    scoredSkins.map((e) => e.item)
  );

  return {
    actions: capped.actions,
    notes: capped.notes,
    skins: capped.skins,
    flat: [...capped.actions, ...capped.notes, ...capped.skins],
    totalMatchedNotes
  };
}
