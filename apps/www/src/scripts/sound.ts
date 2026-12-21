import { createSoundEngine, type SharedSoundId } from "@codesesh/sound";

type WwwOnlySoundId = "tactile.vault" | "tactile.coin";

export type SoundId = SharedSoundId | WwwOnlySoundId;

export interface PlaySoundOptions {
  /** Positional index for segmented tabs/ranges (+2.2% pitch step per slot). */
  index?: number;
  /** Skip playback if AudioContext has not yet been unlocked by a prior gesture. */
  requireUnlocked?: boolean;
  /** Bypass the enabled check (used when providing feedback on turning sound on). */
  force?: boolean;
}

const STORAGE_KEY = "codesesh.sound-enabled";

const WWW_COOLDOWN_MS: Record<WwwOnlySoundId, number> = {
  "tactile.vault": 800,
  "tactile.coin": 800,
};

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

export function isSoundEnabled(): boolean {
  if (typeof window === "undefined") return false;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw === "0" || raw === "false") return false;
    if (raw === "1" || raw === "true") return true;
  } catch {
    // Storage unavailable; fall back to default.
  }
  return !prefersReducedMotion();
}

export function setSoundEnabled(enabled: boolean): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(STORAGE_KEY, enabled ? "1" : "0");
  } catch {
    // Ignore storage quota / privacy mode errors.
  }
}

const engine = createSoundEngine<WwwOnlySoundId>({
  isEnabled: isSoundEnabled,
  extraCooldowns: WWW_COOLDOWN_MS,
  playExtra: (id, { t, playNoiseBurst, playTone }) => {
    switch (id) {
      case "tactile.vault": {
        for (let i = 0; i < 3; i++) {
          const ti = t + i * 0.038;
          playNoiseBurst({
            at: ti,
            dur: 0.008,
            freq: 3400 + i * 160,
            q: 3.4,
            gain: 0.12,
          });
          playTone({
            at: ti,
            dur: 0.016,
            freq: 1420 + i * 70,
            gain: 0.06,
          });
        }
        playTone({
          at: t + 0.135,
          dur: 0.048,
          type: "triangle",
          freq: 195,
          freqEnd: 132,
          gain: 0.24,
          lp: 720,
        });
        break;
      }
      case "tactile.coin": {
        playNoiseBurst({
          at: t,
          dur: 0.007,
          filterType: "highpass",
          freq: 3200,
          q: 1.2,
          gain: 0.09,
        });
        playTone({
          at: t,
          dur: 0.135,
          freq: 1680,
          gain: 0.13,
        });
        playTone({
          at: t,
          dur: 0.095,
          freq: 2790,
          gain: 0.055,
        });
        break;
      }
    }
  },
});

export function playSound(id: SoundId, options: PlaySoundOptions = {}): void {
  engine.playSound(id, options);
}
