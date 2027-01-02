import { createSoundEngine, type SharedSoundId } from "@codesesh/sound";

type SampleSoundId = "bookmark.add" | "bookmark.remove" | "receipt.feed";

const SAMPLE_LOADERS: Record<SampleSoundId, () => Promise<{ default: string }>> = {
  "bookmark.add": () => import("../sounds/bookmark-add.wav?inline"),
  "bookmark.remove": () => import("../sounds/bookmark-remove.wav?inline"),
  "receipt.feed": () => import("../sounds/receipt-feed.wav?inline"),
};

const loadedSamples = new Map<SampleSoundId, string>();
const inflightSamples = new Map<SampleSoundId, Promise<string>>();

function loadSampleUrl(id: SampleSoundId): Promise<string> {
  const cached = loadedSamples.get(id);
  if (cached !== undefined) return Promise.resolve(cached);
  const existing = inflightSamples.get(id);
  if (existing) return existing;
  const promise = SAMPLE_LOADERS[id]()
    .then((mod) => {
      loadedSamples.set(id, mod.default);
      return mod.default;
    })
    .finally(() => {
      inflightSamples.delete(id);
    });
  inflightSamples.set(id, promise);
  return promise;
}

type WebOnlySoundId = SampleSoundId | "action.success";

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
      const cached = loadedSamples.get(id);
      if (cached !== undefined) {
        playSample(cached);
      } else {
        void loadSampleUrl(id)
          .then((url) => playSample(url))
          .catch(() => undefined);
      }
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
  loadedSamples.clear();
  inflightSamples.clear();
  engine.resetForTests();
}

export function playSound(id: SoundId, options: PlaySoundOptions = {}): void {
  engine.playSound(id, options);
}
