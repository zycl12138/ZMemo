import type { PetSpecies } from './species';

// Plain non-reactive registries so mutating them never creates reactive read dependencies
const activeMap = new Map<string, PetSpecies>();
const emptySet = new Set<string>();

let activeCount = $state(0);
let emptyCount = $state(0);

export function setPetInstanceActive(instanceId: string, species: PetSpecies | null): void {
  if (species === null) {
    if (activeMap.delete(instanceId)) {
      activeCount = activeMap.size;
    }
    return;
  }
  const had = activeMap.has(instanceId);
  activeMap.set(instanceId, species);
  if (!had) {
    activeCount = activeMap.size;
  }
}

export function clearPetInstanceActive(instanceId: string): void {
  if (activeMap.delete(instanceId)) {
    activeCount = activeMap.size;
  }
}

export function hasActivePet(): boolean {
  return activeCount > 0;
}

export function setEmptyPetActive(instanceId: string, visible: boolean): void {
  if (!visible) {
    if (emptySet.delete(instanceId)) {
      emptyCount = emptySet.size;
    }
    return;
  }
  if (!emptySet.has(instanceId)) {
    emptySet.add(instanceId);
    emptyCount = emptySet.size;
  }
}

export function hasEmptyPetActive(): boolean {
  return emptyCount > 0;
}
