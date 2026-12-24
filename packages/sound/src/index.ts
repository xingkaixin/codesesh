export type SharedSoundId =
  | "segment.tick"
  | "toggle.on"
  | "toggle.off"
  | "theme.light"
  | "theme.dark"
  | "fold.open"
  | "fold.close"
  | "copy.confirm"
  | "overlay.open"
  | "overlay.close"
  | "feedback.error";

export interface PlaySoundOptions {
  /** Positional index for segmented controls (+2.2% pitch step per slot). */
  index?: number;
  /** Skip playback if AudioContext has not yet been unlocked by a prior gesture. */
  requireUnlocked?: boolean;
  /** Bypass the enabled check (used when giving feedback while turning sound on). */
  force?: boolean;
}

export interface NoiseBurstOptions {
  at: number;
  dur: number;
  freq: number;
  freqEnd?: number;
  q?: number;
  gain: number;
  filterType?: BiquadFilterType;
}

export interface ToneOptions {
  at: number;
  dur: number;
  freq: number;
  freqEnd?: number;
  gain: number;
  type?: OscillatorType;
  lp?: number;
}

export interface SoundRecipeContext {
  t: number;
  jitter: number;
  options: PlaySoundOptions;
  playNoiseBurst: (opts: NoiseBurstOptions) => void;
  playTone: (opts: ToneOptions) => void;
  playSample: (dataUrl: string) => void;
}

export interface CreateSoundEngineOptions<TExtraId extends string = never> {
  isEnabled: () => boolean;
  extraCooldowns?: Record<TExtraId, number>;
  playExtra?: (id: TExtraId, context: SoundRecipeContext) => void;
}

export interface SoundEngine<TExtraId extends string = never> {
  playSound: (id: SharedSoundId | TExtraId, options?: PlaySoundOptions) => void;
  resetForTests: () => void;
}

const MASTER_GAIN = 0.24;

const SHARED_COOLDOWN_MS: Record<SharedSoundId, number> = {
  "segment.tick": 45,
  "toggle.on": 45,
  "toggle.off": 45,
  "theme.light": 80,
  "theme.dark": 80,
  "fold.open": 60,
  "fold.close": 60,
  "copy.confirm": 120,
  "overlay.open": 100,
  "overlay.close": 100,
  "feedback.error": 200,
};

function isSharedSoundId(id: string): id is SharedSoundId {
  return Object.hasOwn(SHARED_COOLDOWN_MS, id);
}

function getAudioContextConstructor(): typeof AudioContext | null {
  if (typeof window === "undefined") return null;
  const win = window as Window & {
    AudioContext?: typeof AudioContext;
    webkitAudioContext?: typeof AudioContext;
  };
  return win.AudioContext ?? win.webkitAudioContext ?? null;
}

function playSharedRecipe(id: SharedSoundId, context: SoundRecipeContext): void {
  const { t, jitter, options, playNoiseBurst, playTone } = context;

  switch (id) {
    case "segment.tick": {
      const stepPitch = Math.pow(1.022, options.index ?? 0) * jitter;
      playNoiseBurst({
        at: t,
        dur: 0.011,
        freq: 2500 * stepPitch,
        q: 2.3,
        gain: 0.22,
      });
      playTone({
        at: t,
        dur: 0.019,
        type: "triangle",
        freq: 520 * stepPitch,
        freqEnd: 215 * stepPitch,
        gain: 0.34,
      });
      break;
    }
    case "toggle.on": {
      playNoiseBurst({
        at: t,
        dur: 0.009,
        filterType: "highpass",
        freq: 2200,
        q: 1.0,
        gain: 0.14,
      });
      playTone({
        at: t,
        dur: 0.028,
        freq: 410 * jitter,
        freqEnd: 690 * jitter,
        gain: 0.28,
      });
      playTone({
        at: t + 0.004,
        dur: 0.024,
        freq: 1380 * jitter,
        gain: 0.055,
      });
      break;
    }
    case "toggle.off": {
      playNoiseBurst({
        at: t,
        dur: 0.009,
        freq: 1300,
        q: 1.6,
        gain: 0.13,
      });
      playTone({
        at: t,
        dur: 0.025,
        freq: 530 * jitter,
        freqEnd: 300 * jitter,
        gain: 0.24,
      });
      break;
    }
    case "theme.light": {
      playNoiseBurst({
        at: t,
        dur: 0.011,
        filterType: "highpass",
        freq: 2900,
        q: 1.1,
        gain: 0.17,
      });
      playTone({
        at: t,
        dur: 0.034,
        freq: 460,
        freqEnd: 780,
        gain: 0.26,
      });
      break;
    }
    case "theme.dark": {
      playNoiseBurst({
        at: t,
        dur: 0.013,
        freq: 1100,
        q: 1.7,
        gain: 0.18,
      });
      playTone({
        at: t,
        dur: 0.042,
        freq: 320,
        freqEnd: 175,
        gain: 0.3,
      });
      break;
    }
    case "fold.open": {
      playNoiseBurst({
        at: t,
        dur: 0.024,
        freq: 1850,
        q: 1.3,
        gain: 0.15,
      });
      playTone({
        at: t,
        dur: 0.036,
        type: "triangle",
        freq: 480 * jitter,
        freqEnd: 710 * jitter,
        gain: 0.19,
      });
      break;
    }
    case "fold.close": {
      playNoiseBurst({
        at: t,
        dur: 0.02,
        freq: 980,
        q: 1.4,
        gain: 0.14,
      });
      playTone({
        at: t,
        dur: 0.031,
        freq: 420 * jitter,
        freqEnd: 245 * jitter,
        gain: 0.2,
      });
      break;
    }
    case "copy.confirm": {
      playNoiseBurst({
        at: t,
        dur: 0.01,
        freq: 2400,
        q: 2.0,
        gain: 0.18,
      });
      playTone({
        at: t,
        dur: 0.015,
        type: "triangle",
        freq: 360,
        freqEnd: 190,
        gain: 0.16,
      });
      playTone({
        at: t + 0.018,
        dur: 0.075,
        freq: 587.33,
        gain: 0.24,
        lp: 3800,
      });
      playTone({
        at: t + 0.018,
        dur: 0.038,
        freq: 1174.66,
        gain: 0.035,
      });
      playTone({
        at: t + 0.058,
        dur: 0.11,
        freq: 880.0,
        gain: 0.26,
        lp: 3800,
      });
      playTone({
        at: t + 0.058,
        dur: 0.048,
        freq: 1760.0,
        gain: 0.028,
      });
      break;
    }
    case "overlay.open": {
      playNoiseBurst({
        at: t,
        dur: 0.062,
        freq: 380,
        freqEnd: 1450,
        q: 1.2,
        gain: 0.11,
      });
      playTone({
        at: t,
        dur: 0.065,
        freq: 240,
        freqEnd: 390,
        gain: 0.18,
      });
      break;
    }
    case "overlay.close": {
      playNoiseBurst({
        at: t,
        dur: 0.046,
        freq: 1000,
        freqEnd: 340,
        q: 1.2,
        gain: 0.09,
      });
      playTone({
        at: t,
        dur: 0.05,
        freq: 330,
        freqEnd: 205,
        gain: 0.17,
      });
      break;
    }
    case "feedback.error": {
      playTone({
        at: t,
        dur: 0.044,
        type: "triangle",
        freq: 205,
        freqEnd: 148,
        gain: 0.34,
        lp: 680,
      });
      playNoiseBurst({
        at: t,
        dur: 0.014,
        filterType: "lowpass",
        freq: 600,
        q: 1,
        gain: 0.14,
      });
      const t2 = t + 0.058;
      playTone({
        at: t2,
        dur: 0.056,
        type: "triangle",
        freq: 172,
        freqEnd: 122,
        gain: 0.3,
        lp: 640,
      });
      playNoiseBurst({
        at: t2,
        dur: 0.014,
        filterType: "lowpass",
        freq: 520,
        q: 1,
        gain: 0.12,
      });
      break;
    }
  }
}

export function createSoundEngine<TExtraId extends string = never>(
  config: CreateSoundEngineOptions<TExtraId>,
): SoundEngine<TExtraId> {
  let audioCtx: AudioContext | null = null;
  let masterGain: GainNode | null = null;
  let noiseBuffer: AudioBuffer | null = null;
  const samples = new Map<string, Promise<AudioBuffer>>();
  let visibilityBound = false;
  const lastPlayedAt = new Map<SharedSoundId | TExtraId, number>();

  function handleVisibilityChange(): void {
    if (document.hidden && audioCtx?.state === "running") {
      void audioCtx.suspend();
    }
  }

  function ensureAudio(): AudioContext | null {
    const Ctx = getAudioContextConstructor();
    if (!Ctx) return null;

    if (!audioCtx) {
      try {
        audioCtx = new Ctx();
        masterGain = audioCtx.createGain();
        masterGain.gain.value = MASTER_GAIN;

        const shelf = audioCtx.createBiquadFilter();
        shelf.type = "highshelf";
        shelf.frequency.value = 4800;
        shelf.gain.value = -4.5;

        masterGain.connect(shelf);
        shelf.connect(audioCtx.destination);

        const length = Math.floor(audioCtx.sampleRate * 0.5);
        noiseBuffer = audioCtx.createBuffer(1, length, audioCtx.sampleRate);
        const data = noiseBuffer.getChannelData(0);
        let seed = 0x51a9c3;
        for (let i = 0; i < length; i++) {
          seed = (seed * 1664525 + 1013904223) >>> 0;
          data[i] = (seed / 0xffffffff) * 2 - 1;
        }

        if (!visibilityBound && typeof document !== "undefined") {
          visibilityBound = true;
          document.addEventListener("visibilitychange", handleVisibilityChange);
        }
      } catch {
        return null;
      }
    }

    if (audioCtx.state === "suspended") {
      void audioCtx.resume().catch(() => {});
    }
    return audioCtx;
  }

  function playNoiseBurst(ctx: AudioContext, dest: AudioNode, opts: NoiseBurstOptions): void {
    if (!noiseBuffer) return;
    const src = ctx.createBufferSource();
    src.buffer = noiseBuffer;
    const filter = ctx.createBiquadFilter();
    filter.type = opts.filterType ?? "bandpass";
    filter.frequency.setValueAtTime(opts.freq, opts.at);
    if (opts.freqEnd !== undefined) {
      filter.frequency.exponentialRampToValueAtTime(Math.max(40, opts.freqEnd), opts.at + opts.dur);
    }
    filter.Q.value = opts.q ?? 1.8;

    const gain = ctx.createGain();
    gain.gain.setValueAtTime(0.0001, opts.at);
    gain.gain.linearRampToValueAtTime(opts.gain, opts.at + Math.min(0.002, opts.dur * 0.25));
    gain.gain.exponentialRampToValueAtTime(0.0001, opts.at + opts.dur);

    src.connect(filter);
    filter.connect(gain);
    gain.connect(dest);

    src.start(opts.at, Math.random() * 0.25, opts.dur + 0.01);
    src.stop(opts.at + opts.dur + 0.015);
  }

  function playTone(ctx: AudioContext, dest: AudioNode, opts: ToneOptions): void {
    const osc = ctx.createOscillator();
    osc.type = opts.type ?? "sine";
    osc.frequency.setValueAtTime(opts.freq, opts.at);
    if (opts.freqEnd !== undefined) {
      osc.frequency.exponentialRampToValueAtTime(Math.max(30, opts.freqEnd), opts.at + opts.dur);
    }

    let out: AudioNode = osc;
    if (opts.lp !== undefined) {
      const lp = ctx.createBiquadFilter();
      lp.type = "lowpass";
      lp.frequency.value = opts.lp;
      osc.connect(lp);
      out = lp;
    }

    const gain = ctx.createGain();
    gain.gain.setValueAtTime(0.0001, opts.at);
    gain.gain.linearRampToValueAtTime(opts.gain, opts.at + 0.002);
    gain.gain.exponentialRampToValueAtTime(0.0001, opts.at + opts.dur);

    out.connect(gain);
    gain.connect(dest);

    osc.start(opts.at);
    osc.stop(opts.at + opts.dur + 0.015);
  }

  async function playSample(ctx: AudioContext, dataUrl: string, at: number): Promise<void> {
    let buffer = samples.get(dataUrl);
    if (!buffer) {
      const binary = atob(dataUrl.slice(dataUrl.indexOf(",") + 1));
      const bytes = Uint8Array.from(binary, (char) => char.charCodeAt(0));
      buffer = ctx.decodeAudioData(bytes.buffer);
      samples.set(dataUrl, buffer);
    }

    const src = ctx.createBufferSource();
    src.buffer = await buffer;
    // Samples are already mixed to their final level, unlike the synthesized voices.
    src.connect(ctx.destination);
    src.start(at);
  }

  function playSound(id: SharedSoundId | TExtraId, options: PlaySoundOptions = {}): void {
    if (typeof window === "undefined") return;
    if (!options.force && !config.isEnabled()) return;
    if (options.requireUnlocked && (!audioCtx || audioCtx.state !== "running")) return;

    const nowMs = performance.now();
    const prev = lastPlayedAt.get(id) ?? 0;
    const cooldownMs = isSharedSoundId(id)
      ? SHARED_COOLDOWN_MS[id]
      : (config.extraCooldowns?.[id] ?? 0);
    if (nowMs - prev < cooldownMs) return;
    lastPlayedAt.set(id, nowMs);

    const ctx = ensureAudio();
    if (!ctx || !masterGain) return;

    const dest = masterGain;
    const jitter = 1 + (Math.random() - 0.5) * 0.032;
    const t = ctx.currentTime + 0.003;
    const context: SoundRecipeContext = {
      t,
      jitter,
      options,
      playNoiseBurst: (opts) => playNoiseBurst(ctx, dest, opts),
      playTone: (opts) => playTone(ctx, dest, opts),
      playSample: (dataUrl) => {
        void playSample(ctx, dataUrl, t).catch(() => samples.delete(dataUrl));
      },
    };

    if (isSharedSoundId(id)) {
      playSharedRecipe(id, context);
      return;
    }

    config.playExtra?.(id, context);
  }

  function resetForTests(): void {
    if (visibilityBound && typeof document !== "undefined") {
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      visibilityBound = false;
    }
    audioCtx = null;
    masterGain = null;
    noiseBuffer = null;
    samples.clear();
    lastPlayedAt.clear();
  }

  return {
    playSound,
    resetForTests,
  };
}
