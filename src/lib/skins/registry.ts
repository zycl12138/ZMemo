import type { DockSide, ListDensity, PlatformKind } from '../ipc/types';
import type { ConcreteSkinId, SkinCategory, SkinManifest } from './types';

export interface SkinCategoryMeta {
  id: SkinCategory;
  label: string;
}

export const SKIN_CATEGORIES: readonly SkinCategoryMeta[] = [
  { id: 'native', label: '系统原生' },
  { id: 'cute', label: '可爱卡通' },
  { id: 'vibe', label: '炫酷氛围' }
];

export const CREAMY_PUPPY_QUOTES: readonly string[] = [
  '慢慢来，小狗陪你一条条划掉',
  '做完一件小事，也值得夸夸自己',
  '别忘了喝口温水，眨眨眼睛',
  '琐事交给小纸条，脑子留给好心情',
  '今天也很棒，一步一步来就好'
];

export const SKIN_MANIFESTS: readonly SkinManifest[] = [
  {
    id: 'macos-native',
    name: '苹果原生毛玻璃',
    subtitle: '通透毛玻璃，深浅自适应',
    category: 'native',
    isDark: 'auto',
    swatches: ['#F5F6FA', '#0A84FF', '#1E2028'],
    checkboxStyle: 'round',
    strikeStyle: 'clean'
  },
  {
    id: 'windows-native',
    name: '微软原生流光',
    subtitle: 'Fluent 云母与利落圆角',
    category: 'native',
    isDark: 'auto',
    swatches: ['#F3F5F9', '#0067C0', '#20222A'],
    checkboxStyle: 'round',
    strikeStyle: 'clean'
  },
  {
    id: 'creamy-puppy',
    name: '奶油线条小狗',
    subtitle: '手绘小狗与爪印治愈风',
    category: 'cute',
    isDark: false,
    swatches: ['#FDF8EE', '#EE8A9B', '#43362B'],
    checkboxStyle: 'paw',
    strikeStyle: 'clean',
    hasMascot: true,
    quotes: CREAMY_PUPPY_QUOTES
  },
  {
    id: 'strawberry-journal',
    name: '草莓奶昔手账',
    subtitle: '和纸胶带，粉嫩波浪划除',
    category: 'cute',
    isDark: false,
    swatches: ['#FFF5F8', '#F06A8E', '#C8A8E9'],
    checkboxStyle: 'strawberry',
    strikeStyle: 'wavy',
    hasWashiTape: true
  },
  {
    id: 'pixel-pet',
    name: '元气像素宠物机',
    subtitle: '像素掌机，打勾喂满爱心',
    category: 'cute',
    isDark: false,
    swatches: ['#EAFBF3', '#FF5D8F', '#4A5D57'],
    checkboxStyle: 'pixel',
    strikeStyle: 'clean',
    hasPixelProgress: true,
    hasMascot: true
  },
  {
    id: 'cloud-cat',
    name: '云朵奶猫绘本',
    subtitle: '柔蓝云朵，角落打盹小猫',
    category: 'cute',
    isDark: false,
    swatches: ['#EEF6FF', '#6DA7E8', '#FFB8C9'],
    checkboxStyle: 'cloud',
    strikeStyle: 'clean',
    hasMascot: true
  },
  {
    id: 'aurora-glass',
    name: '液态极光玻璃',
    subtitle: '流光极光，冰透玻璃胶囊',
    category: 'vibe',
    isDark: true,
    swatches: ['#10182E', '#2DD4BF', '#A78BFA'],
    checkboxStyle: 'round',
    strikeStyle: 'clean',
    hasSpotlight: true
  },
  {
    id: 'craft-paper',
    name: '牛皮纸极简便签',
    subtitle: '暖棕信纸格与钢笔划除',
    category: 'vibe',
    isDark: false,
    swatches: ['#E9D8BE', '#8C4A27', '#3D2E1E'],
    checkboxStyle: 'ink',
    strikeStyle: 'ink',
    hasFoldCorner: true
  },
  {
    id: 'cyber-neon',
    name: '赛博暗夜终端',
    subtitle: '暗夜终端，青粉激光划除',
    category: 'vibe',
    isDark: true,
    swatches: ['#090D16', '#1FF0FF', '#FF2A9D'],
    checkboxStyle: 'terminal',
    strikeStyle: 'laser'
  }
];

const MANIFEST_MAP = new Map<ConcreteSkinId, SkinManifest>(
  SKIN_MANIFESTS.map((skin) => [skin.id, skin])
);

export function resolveSkinId(skinId: string | null | undefined, platform: PlatformKind): ConcreteSkinId {
  if (!skinId || skinId === 'auto') {
    return platform === 'windows' ? 'windows-native' : 'macos-native';
  }
  if (MANIFEST_MAP.has(skinId as ConcreteSkinId)) {
    return skinId as ConcreteSkinId;
  }
  return platform === 'windows' ? 'windows-native' : 'macos-native';
}

export function getSkinManifest(skinId: ConcreteSkinId): SkinManifest {
  return MANIFEST_MAP.get(skinId) ?? SKIN_MANIFESTS[0];
}

export function getSkinsByCategory(category: SkinCategory): SkinManifest[] {
  return SKIN_MANIFESTS.filter((skin) => skin.category === category);
}

export function applySkinAttributes(
  root: HTMLElement,
  opts: {
    skinId: ConcreteSkinId;
    dockSide?: DockSide;
    sleeping: boolean;
    runtime?: 'tauri' | 'browser';
    platform?: PlatformKind;
  }
): void {
  root.setAttribute('data-skin', opts.skinId);
  if (opts.dockSide) {
    root.setAttribute('data-dock-side', opts.dockSide);
  }
  root.setAttribute('data-sleeping', opts.sleeping ? 'true' : 'false');
  if (opts.runtime) {
    root.setAttribute('data-runtime', opts.runtime);
  }
  if (opts.platform) {
    root.setAttribute('data-platform', opts.platform);
  }
}

export function applyAppearanceAttributes(opts: {
  fontSizePx?: number;
  listDensity?: ListDensity;
}): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const rawPx = opts.fontSizePx;
  const px =
    typeof rawPx === 'number' && Number.isFinite(rawPx)
      ? Math.min(20, Math.max(11, Math.round(rawPx)))
      : 13;
  root.style.setProperty('--zm-font-scale', (px / 13).toFixed(4));
  root.style.setProperty('--zm-font-base', `${px}px`);
  const density: ListDensity =
    opts.listDensity === 'compact' || opts.listDensity === 'spacious'
      ? opts.listDensity
      : 'comfortable';
  root.dataset.density = density;
}
