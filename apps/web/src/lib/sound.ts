import { createSoundEngine, type SharedSoundId } from "@codesesh/sound";
import bookmarkAdd from "../sounds/bookmark-add.wav?inline";
import bookmarkRemove from "../sounds/bookmark-remove.wav?inline";
import receiptFeed from "../sounds/receipt-feed.wav?inline";

const SAMPLES = {
  "bookmark.add": bookmarkAdd,
  "bookmark.remove": bookmarkRemove,
  "receipt.feed": receiptFeed,
};

type WebOnlySoundId = keyof typeof SAMPLES | "action.success";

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
  playExtra: (id, { t, playSample, playTone }) => {
    if (id !== "action.success") {
      playSample(SAMPLES[id]);
      return;
    }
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
