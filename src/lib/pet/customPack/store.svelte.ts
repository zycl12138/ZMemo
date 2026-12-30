import { listCustomPetPacks, onPetPacksChanged } from '../../ipc';
import type { CustomPetPackDto, CustomPetPacksListDto, UnlistenFn } from '../../ipc/types';
import { isCustomPetId } from '../species';

export interface CustomPetPacksStoreState {
  readonly packsDir: string;
  readonly packs: CustomPetPackDto[];
  readonly warnings: string[];
  readonly loaded: boolean;
  readonly loading: boolean;
  readonly error: string | null;
}

const state = $state({
  packsDir: '',
  packs: [] as CustomPetPackDto[],
  warnings: [] as string[],
  loaded: false,
  loading: false,
  error: null as string | null
});

let inFlightRefresh: Promise<CustomPetPacksListDto> | null = null;
let subscribed = false;
let subscriptionPromise: Promise<void> | null = null;
let unlistenFn: UnlistenFn | null = null;

function applyList(list: CustomPetPacksListDto): void {
  state.packsDir = list.packsDir;
  state.packs = Array.isArray(list.packs) ? list.packs : [];
  state.warnings = Array.isArray(list.warnings) ? list.warnings : [];
  state.loaded = true;
  state.error = null;
}

function ensureSubscribed(): void {
  if (subscribed || subscriptionPromise) return;
  subscriptionPromise = onPetPacksChanged((list) => {
    if (list && Array.isArray(list.packs)) {
      applyList(list);
    } else {
      void refreshCustomPetPacks().catch(() => {});
    }
  })
    .then((unlisten) => {
      unlistenFn = unlisten;
      subscribed = true;
    })
    .catch(() => {
      // Non-fatal; manual refresh still works.
    })
    .finally(() => {
      subscriptionPromise = null;
    });
}

export function getCustomPetPacksState(): CustomPetPacksStoreState {
  return state;
}

/**
 * Pure reactive lookup (safe inside Svelte 5 `$derived`).
 * Call `ensureCustomPetPacksLoaded()` from an `$effect` when `isCustomPetId(petId)` or when
 * the Settings pet tab opens so standard users pay zero extra IPC on startup.
 */
export function getCustomPetPackByPetId(
  petId: string | null | undefined
): CustomPetPackDto | null {
  if (!isCustomPetId(petId)) return null;
  const trimmed = petId.trim();
  for (const pack of state.packs) {
    if (pack.petId === trimmed) return pack;
  }
  return null;
}

export async function refreshCustomPetPacks(): Promise<CustomPetPacksListDto> {
  ensureSubscribed();
  if (inFlightRefresh) {
    return inFlightRefresh;
  }
  state.loading = true;
  state.error = null;
  inFlightRefresh = listCustomPetPacks()
    .then((list) => {
      applyList(list);
      return list;
    })
    .catch((err) => {
      state.error = err instanceof Error ? err.message : String(err || '扫描本地图集包失败');
      throw err;
    })
    .finally(() => {
      state.loading = false;
      inFlightRefresh = null;
    });
  return inFlightRefresh;
}

export async function ensureCustomPetPacksLoaded(): Promise<CustomPetPacksListDto> {
  ensureSubscribed();
  if (state.loaded) {
    return {
      packsDir: state.packsDir,
      packs: state.packs,
      warnings: state.warnings
    };
  }
  return refreshCustomPetPacks();
}

export function disposeCustomPetPacksSubscription(): void {
  if (unlistenFn) {
    unlistenFn();
    unlistenFn = null;
  }
  subscribed = false;
}
