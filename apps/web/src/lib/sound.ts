import { createSoundEngine, type SharedSoundId } from "@codesesh/sound";

type WebOnlySoundId = "bookmark.add" | "bookmark.remove" | "action.success" | "receipt.feed";

export type SoundId = SharedSoundId | WebOnlySoundId;

export interface PlaySoundOptions {
  /** Positional index for segmented controls (+2.2% pitch step per slot). */
  index?: number;
  /** Bypass the enabled check (used when giving feedback while turning sound on). */
  force?: boolean;
}

const WEB_COOLDOWN_MS: Record<WebOnlySoundId, number> = {
  "bookmark.add": 80,
  "bookmark.remove": 80,
  "action.success": 180,
  "receipt.feed": 400,
};

let soundEnabled = true;

const engine = createSoundEngine<WebOnlySoundId>({
  isEnabled: () => soundEnabled,
  extraCooldowns: WEB_COOLDOWN_MS,
  playExtra: (id, { t, playNoiseBurst, playTone }) => {
    switch (id) {
      case "bookmark.add": {
        playTone({
          at: t,
          dur: 0.075,
          freq: 739.99,
          gain: 0.22,
          lp: 3400,
        });
        playTone({
          at: t,
          dur: 0.032,
          type: "triangle",
          freq: 739.99,
          gain: 0.07,
        });
        playTone({
          at: t + 0.04,
          dur: 0.115,
          freq: 987.77,
          gain: 0.24,
          lp: 3400,
        });
        break;
      }
      case "bookmark.remove": {
        playTone({
          at: t,
          dur: 0.056,
          freq: 640,
          freqEnd: 430,
          gain: 0.2,
          lp: 1800,
        });
        break;
      }
      case "action.success": {
        playTone({
          at: t,
          dur: 0.09,
          freq: 523.25,
          gain: 0.2,
          lp: 3000,
        });
        playTone({
          at: t + 0.055,
          dur: 0.13,
          freq: 783.99,
          gain: 0.24,
          lp: 3000,
        });
        playTone({
          at: t + 0.065,
          dur: 0.095,
          freq: 1046.5,
          gain: 0.05,
          lp: 2800,
        });
        break;
      }
      case "receipt.feed": {
        for (let i = 0; i < 4; i++) {
          playNoiseBurst({
            at: t + i * 0.024,
            dur: 0.011,
            freq: 3000 + i * 220,
            q: 3.1,
            gain: 0.11 + i * 0.014,
          });
        }
        playNoiseBurst({
          at: t,
          dur: 0.095,
          filterType: "highpass",
          freq: 2400,
          q: 0.9,
          gain: 0.045,
        });
        break;
      }
    }
  },
});

export function setSoundEnabled(enabled: boolean): void {
  soundEnabled = enabled;
}

export function isSoundEnabled(): boolean {
  return soundEnabled;
}

export function resetSoundEngineForTests(): void {
  soundEnabled = true;
  engine.resetForTests();
}

export function playSound(id: SoundId, options: PlaySoundOptions = {}): void {
  engine.playSound(id, options);
}
