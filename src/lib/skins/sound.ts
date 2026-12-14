import type { ConcreteSkinId } from './types';

let audioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  const Ctor =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  if (!audioCtx) {
    audioCtx = new Ctor();
  }
  if (audioCtx.state === 'suspended') {
    audioCtx.resume().catch(() => {
      // Ignore autoplay lock errors
    });
  }
  return audioCtx;
}

/**
 * Tiny zero-asset Web Audio feedback sound for check/create actions.
 * Only plays when user enables soundEnabled in settings.
 */
export function playSkinSound(
  skinId: ConcreteSkinId,
  kind: 'check' | 'uncheck' | 'create' = 'check'
): void {
  const ctx = getAudioContext();
  if (!ctx) return;

  const now = ctx.currentTime;
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.connect(gain);
  gain.connect(ctx.destination);

  if (skinId === 'cyber-neon') {
    // Crisp short mechanical / terminal bip
    osc.type = 'square';
    const startFreq = kind === 'check' ? 980 : kind === 'create' ? 760 : 480;
    const endFreq = kind === 'check' ? 1420 : kind === 'create' ? 1040 : 320;
    osc.frequency.setValueAtTime(startFreq, now);
    osc.frequency.exponentialRampToValueAtTime(endFreq, now + 0.032);
    gain.gain.setValueAtTime(0.035, now);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.042);
    osc.start(now);
    osc.stop(now + 0.045);
    return;
  }

  if (skinId === 'pixel-pet') {
    // Gentle 8-bit 2-step chime
    osc.type = 'triangle';
    const base = kind === 'check' ? 660 : kind === 'create' ? 540 : 420;
    osc.frequency.setValueAtTime(base, now);
    if (kind !== 'uncheck') {
      osc.frequency.setValueAtTime(base * 1.25, now + 0.045);
    }
    gain.gain.setValueAtTime(0.05, now);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.11);
    osc.start(now);
    osc.stop(now + 0.115);
    return;
  }

  // Soft warm tactile pop for cute/native skins
  osc.type = 'sine';
  const freqA = kind === 'check' ? 520 : kind === 'create' ? 440 : 380;
  const freqB = kind === 'check' ? 780 : kind === 'create' ? 580 : 300;
  osc.frequency.setValueAtTime(freqA, now);
  osc.frequency.exponentialRampToValueAtTime(freqB, now + 0.055);
  gain.gain.setValueAtTime(0.045, now);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.075);
  osc.start(now);
  osc.stop(now + 0.08);
}
