import type { PetSpecies } from './species';

let activeInstances = $state<Record<string, PetSpecies>>({});
let emptyInstances = $state<Record<string, true>>({});

export function setPetInstanceActive(instanceId: string, species: PetSpecies | null): void {
  if (species === null) {
    if (instanceId in activeInstances) {
      const next = { ...activeInstances };
      delete next[instanceId];
      activeInstances = next;
    }
    return;
  }
  if (activeInstances[instanceId] === species) return;
  activeInstances = {
    ...activeInstances,
    [instanceId]: species
  };
}

export function clearPetInstanceActive(instanceId: string): void {
  if (!(instanceId in activeInstances)) return;
  const next = { ...activeInstances };
  delete next[instanceId];
  activeInstances = next;
}

export function hasActivePet(): boolean {
  return Object.keys(activeInstances).length > 0;
}

export function setEmptyPetActive(instanceId: string, visible: boolean): void {
  if (!visible) {
    if (instanceId in emptyInstances) {
      const next = { ...emptyInstances };
      delete next[instanceId];
      emptyInstances = next;
    }
    return;
  }
  if (emptyInstances[instanceId]) return;
  emptyInstances = {
    ...emptyInstances,
    [instanceId]: true
  };
}

export function hasEmptyPetActive(): boolean {
  return Object.keys(emptyInstances).length > 0;
}

