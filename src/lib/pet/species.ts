import type { DesktopPetPose, PetId } from '../ipc/types';
import type { ConcreteSkinId } from '../skins/types';

export type { PetId };
export type PetSpecies = 'puppy' | 'cat' | 'pixel';
export type PetContext = 'drawer' | 'sticky' | 'compose' | 'empty' | 'desktop';
export type PetPose = DesktopPetPose;
export type PetAnim =
  | 'none'
  | 'walk'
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
  | 'wave';

export interface PetOptionMeta {
  id: PetId;
  label: string;
  title: string;
}

export const PET_OPTIONS: readonly PetOptionMeta[] = [
  { id: 'auto', label: '跟随皮肤', title: '根据当前皮肤自动匹配伙伴形象' },
  { id: 'puppy', label: '小狗', title: '奶油线条小狗' },
  { id: 'cat', label: '奶猫', title: '云朵绘本奶猫' },
  { id: 'pixel', label: '像素', title: '元气像素宠物' },
  { id: 'none', label: '不要伙伴', title: '隐藏桌面伙伴，保留皮肤原有装饰' }
];

export function normalizePetId(petId: string | null | undefined): PetId {
  if (
    petId === 'auto' ||
    petId === 'none' ||
    petId === 'puppy' ||
    petId === 'cat' ||
    petId === 'pixel'
  ) {
    return petId;
  }
  return 'auto';
}

export function resolvePetSpecies(
  petId: string | null | undefined,
  skinId: ConcreteSkinId
): PetSpecies | null {
  const normalized = normalizePetId(petId);
  if (normalized === 'none') return null;
  if (normalized === 'puppy' || normalized === 'cat' || normalized === 'pixel') {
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

export function normalizePetAnim(raw: string | null | undefined): PetAnim {
  switch (raw) {
    case 'walk':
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
      return raw;
    default:
      return 'none';
  }
}

export function isLateNight(date: Date = new Date()): boolean {
  const hour = date.getHours();
  return hour >= 23 || hour < 5;
}
