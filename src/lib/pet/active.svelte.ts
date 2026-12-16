import type { PetSpecies } from './species';

// Plain non-reactive registry so mutating it never creates reactive read dependencies
const activeMap = new Map<string, PetSpecies>();

let activeCount = $state(0);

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
