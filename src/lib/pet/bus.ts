export type PetEvent =
  | { type: 'drawer-opened' }
  | { type: 'note-added' }
  | { type: 'note-completed'; remaining: number }
  | { type: 'all-done' }
  | { type: 'note-deleted' }
  | { type: 'typing' }
  | { type: 'row-hover'; top: number; left: number; height: number }
  | { type: 'overdue'; count: number }
  | { type: 'onboarding'; step: number };

type Listener = (e: PetEvent) => void;

const listeners = new Set<Listener>();

export function emitPet(e: PetEvent): void {
  listeners.forEach((l) => l(e));
}

export function onPet(l: Listener): () => void {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
}
