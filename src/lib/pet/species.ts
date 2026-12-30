import type {
  BuiltinPetId,
  CustomPetId,
  DesktopPetPose,
  PetFocusMode,
  PetId,
  PetPackHabitProfile,
  PetSize
} from '../ipc/types';
import type { ConcreteSkinId } from '../skins/types';

export type { BuiltinPetId, CustomPetId, PetId, PetSize };
export const CUSTOM_PET_ID_PREFIX = 'custom:' as const;
export const BUILTIN_PET_IDS: readonly BuiltinPetId[] = [
  'auto',
  'none',
  'puppy',
  'cat',
  'pixel',
  'xiaoman'
];
const PET_PACK_ID_RE = /^[a-z0-9][a-z0-9_-]{0,47}$/;

export function isValidPetPackId(packId: string | null | undefined): boolean {
  if (!packId) return false;
  if (!PET_PACK_ID_RE.test(packId)) return false;
  return !(BUILTIN_PET_IDS as readonly string[]).includes(packId);
}

export function parseCustomPetPackId(petId: string | null | undefined): string | null {
  if (!petId) return null;
  const trimmed = petId.trim();
  if (!trimmed.startsWith(CUSTOM_PET_ID_PREFIX)) return null;
  const packId = trimmed.slice(CUSTOM_PET_ID_PREFIX.length);
  return isValidPetPackId(packId) ? packId : null;
}

export function isCustomPetId(petId: string | null | undefined): petId is CustomPetId {
  return parseCustomPetPackId(petId) !== null;
}
export type PetSpecies = 'puppy' | 'cat' | 'pixel' | 'xiaoman';
export type HabitProfile = 'cat' | 'puppy' | 'pixel';
export type PetContext = 'drawer' | 'sticky' | 'compose' | 'empty' | 'desktop';
export type PetPose = DesktopPetPose;
export type PetAnim =
  | 'none'
  | 'walk'
  | 'run'
  | 'hop'
  | 'celebrate'
  | 'wag'
  | 'tilt'
  | 'shy'
  | 'perk'
  | 'pat'
  | 'yawn'
  | 'worried-shake'
  | 'nod'
  | 'land'
  | 'type'
  | 'petted'
  | 'dangle'
  | 'climb'
  | 'eat'
  | 'pout'
  | 'roll'
  | 'wave'
  | 'mantle'
  | 'pickup'
  | 'alert'
  | 'scratch'
  | 'lick-paw'
  | 'stretch'
  | 'knead'
  | 'loaf'
  | 'pounce'
  | 'bat-edge'
  | 'push-ball'
  | 'snub'
  | 'chase-tail'
  | 'dig'
  | 'wait-lie'
  | 'greet'
  | 'fetch-ball'
  | 'pixel-beep'
  | 'pixel-scan'
  | 'pixel-charge';

export interface PetOptionMeta {
  id: BuiltinPetId;
  label: string;
  title: string;
}

export const PET_OPTIONS: readonly PetOptionMeta[] = [
  { id: 'auto', label: '跟随皮肤', title: '根据当前皮肤自动匹配宠物形象' },
  { id: 'puppy', label: '小狗', title: '奶油线条小狗' },
  { id: 'cat', label: '奶猫', title: '云朵绘本奶猫' },
  { id: 'pixel', label: '像素', title: '元气像素宠物' },
  { id: 'xiaoman', label: '小满', title: '小满本猫，真实照片做的长毛金渐层' },
  { id: 'none', label: '不要宠物', title: '隐藏桌面宠物，保留皮肤原有装饰' }
];

export interface PetSizeOptionMeta {
  id: PetSize;
  label: string;
  title: string;
}

export const PET_SIZE_OPTIONS: readonly PetSizeOptionMeta[] = [
  { id: 'auto', label: '自动', title: '按宠物形象匹配默认大小' },
  { id: 'small', label: '小', title: '68px 精致小巧' },
  { id: 'medium', label: '中', title: '100px 适中尺寸' },
  { id: 'large', label: '大', title: '140px 清晰大号' },
  { id: 'xlarge', label: '超大', title: '180px 醒目超大' }
];

export function normalizePetSize(petSize: string | null | undefined): PetSize {
  const normalized = petSize?.trim().toLowerCase();
  if (
    normalized === 'auto' ||
    normalized === 'small' ||
    normalized === 'medium' ||
    normalized === 'large' ||
    normalized === 'xlarge'
  ) {
    return normalized;
  }
  return 'auto';
}

/**
 * Default logical sprite width (px) when `petSize === 'auto'`, resolved by pet ID.
 * Preserves 68px for the SVG pets; the photo pet `xiaoman` needs 140px; custom packs default to 100px
 * (or their manifest's clamped `defaultWidth` when provided).
 */
export function autoPetWidthForId(
  petId: string | null | undefined,
  customDefaultWidth?: number | null
): number {
  const trimmed = petId?.trim() ?? '';
  if (isCustomPetId(trimmed)) {
    if (typeof customDefaultWidth === 'number' && Number.isFinite(customDefaultWidth)) {
      return Math.max(68, Math.min(180, Math.round(customDefaultWidth)));
    }
    return 100;
  }
  const normalized = trimmed.toLowerCase();
  if (normalized === 'xiaoman') return 140;
  return 68;
}

export function resolvePetSpriteWidth(
  petSize: string | null | undefined,
  petId: string | null | undefined,
  customDefaultWidth?: number | null
): number {
  switch (normalizePetSize(petSize)) {
    case 'small':
      return 68;
    case 'medium':
      return 100;
    case 'large':
      return 140;
    case 'xlarge':
      return 180;
    default:
      return autoPetWidthForId(petId, customDefaultWidth);
  }
}

export function resolvePetWindowSize(spriteWidth: number): number {
  const clamped = Math.max(68, Math.min(220, spriteWidth));
  return Math.max(180, Math.round(clamped + 104));
}

/**
 * Resolve in-window sprite width proportionally so small/auto keep the exact legacy 52px/42px
 * dimensions while medium/large/xlarge stay comfortably inside drawer/sticky/compose bounds.
 */
export function resolveInWindowPetWidth(
  context: PetContext,
  petSize: string | null | undefined,
  petId: string | null | undefined,
  customDefaultWidth?: number | null
): number {
  const desktopWidth = resolvePetSpriteWidth(petSize, petId, customDefaultWidth);
  if (context === 'drawer') {
    if (desktopWidth <= 68) return 52;
    if (desktopWidth <= 100) return 64;
    if (desktopWidth <= 140) return 78;
    return 92;
  }
  if (context === 'compose') {
    if (desktopWidth <= 68) return 42;
    if (desktopWidth <= 100) return 48;
    if (desktopWidth <= 140) return 54;
    return 60;
  }
  // sticky
  if (desktopWidth <= 68) return 42;
  if (desktopWidth <= 100) return 50;
  if (desktopWidth <= 140) return 60;
  return 70;
}

export function normalizePetId(petId: string | null | undefined): PetId {
  const trimmed = petId?.trim() ?? '';
  if (
    trimmed === 'auto' ||
    trimmed === 'none' ||
    trimmed === 'puppy' ||
    trimmed === 'cat' ||
    trimmed === 'pixel' ||
    trimmed === 'xiaoman'
  ) {
    return trimmed;
  }
  if (isCustomPetId(trimmed)) {
    return trimmed;
  }
  return 'auto';
}

export function resolvePetSpecies(
  petId: string | null | undefined,
  skinId: ConcreteSkinId,
  customHabitProfile?: PetPackHabitProfile | null
): PetSpecies | null {
  const normalized = normalizePetId(petId);
  if (normalized === 'none') return null;
  if (isCustomPetId(normalized)) {
    if (customHabitProfile === 'puppy' || customHabitProfile === 'pixel') {
      return customHabitProfile;
    }
    return 'cat';
  }
  if (
    normalized === 'puppy' ||
    normalized === 'cat' ||
    normalized === 'pixel' ||
    normalized === 'xiaoman'
  ) {
    return normalized;
  }
  switch (skinId) {
    case 'creamy-puppy':
      return 'puppy';
    case 'cloud-cat':
    case 'strawberry-journal':
      return 'cat';
    case 'pixel-pet':
    case 'cyber-neon':
      return 'pixel';
    default:
      return 'puppy';
  }
}

/**
 * Map any `petId` + `skinId` to a species habit table.
 * The real-photo pet `xiaoman` shares the `cat` habit table; custom packs use their configured profile.
 */
export function resolveHabitProfile(
  petId: string | null | undefined,
  skinId: ConcreteSkinId,
  customHabitProfile?: PetPackHabitProfile | null
): HabitProfile {
  const trimmed = petId?.trim() ?? '';
  if (isCustomPetId(trimmed)) {
    if (customHabitProfile === 'puppy' || customHabitProfile === 'pixel') {
      return customHabitProfile;
    }
    return 'cat';
  }
  const normalized = trimmed.toLowerCase();
  if (normalized === 'cat' || normalized === 'xiaoman') return 'cat';
  if (normalized === 'puppy') return 'puppy';
  if (normalized === 'pixel') return 'pixel';
  const species = resolvePetSpecies(petId, skinId);
  return species === 'xiaoman' ? 'cat' : species ?? 'puppy';
}

export function normalizePetAnim(raw: string | null | undefined): PetAnim {
  switch (raw) {
    case 'munch':
      return 'eat';
    case 'walk':
    case 'run':
    case 'hop':
    case 'celebrate':
    case 'wag':
    case 'tilt':
    case 'shy':
    case 'perk':
    case 'pat':
    case 'yawn':
    case 'worried-shake':
    case 'nod':
    case 'land':
    case 'type':
    case 'petted':
    case 'dangle':
    case 'climb':
    case 'eat':
    case 'pout':
    case 'roll':
    case 'wave':
    case 'mantle':
    case 'pickup':
    case 'alert':
    case 'scratch':
    case 'lick-paw':
    case 'stretch':
    case 'knead':
    case 'loaf':
    case 'pounce':
    case 'bat-edge':
    case 'push-ball':
    case 'snub':
    case 'chase-tail':
    case 'dig':
    case 'wait-lie':
    case 'greet':
    case 'fetch-ball':
    case 'pixel-beep':
    case 'pixel-scan':
    case 'pixel-charge':
      return raw;
    default:
      return 'none';
  }
}

export const DEFAULT_PET_OPACITY = 100;
export const DEFAULT_PET_GHOST_OPACITY = 42;
export const MIN_PET_OPACITY = 10;
export const MAX_PET_OPACITY = 100;

export function normalizePetOpacity(raw: unknown, fallback = DEFAULT_PET_OPACITY): number {
  if (typeof raw === 'number' && Number.isFinite(raw)) {
    return Math.min(MAX_PET_OPACITY, Math.max(MIN_PET_OPACITY, Math.round(raw)));
  }
  return fallback;
}

export function normalizePetGhostOpacity(
  raw: unknown,
  fallback = DEFAULT_PET_GHOST_OPACITY
): number {
  return normalizePetOpacity(raw, fallback);
}

/**
 * Resolve effective CSS opacity (0.0 | 0.10..=1.00) for any pet surface given its focus mode
 * and percentage settings (`petOpacity` for normal/muted, `petGhostOpacity` for ghost, 0 for hidden).
 */
export function resolvePetEffectiveOpacity(
  focusMode: PetFocusMode,
  petOpacity: unknown,
  petGhostOpacity: unknown
): number {
  if (focusMode === 'hidden') return 0;
  if (focusMode === 'ghost') {
    return normalizePetGhostOpacity(petGhostOpacity) / 100;
  }
  return normalizePetOpacity(petOpacity) / 100;
}

export function isLateNight(date: Date = new Date()): boolean {
  const hour = date.getHours();
  return hour >= 23 || hour < 5;
}
