import { afterEach, describe, expect, it, vi } from "vitest";
import { createSoundEngine, type SharedSoundId } from "./index";

interface MockParam {
  value: number;
  setValueAtTime: ReturnType<typeof vi.fn>;
  linearRampToValueAtTime: ReturnType<typeof vi.fn>;
  exponentialRampToValueAtTime: ReturnType<typeof vi.fn>;
}

interface MockGainNode {
  connect: ReturnType<typeof vi.fn>;
  gain: MockParam;
}

interface MockBiquadFilterNode {
  connect: ReturnType<typeof vi.fn>;
  type: string;
  frequency: MockParam;
  gain: MockParam;
  Q: MockParam;
}

interface MockOscillatorNode {
  connect: ReturnType<typeof vi.fn>;
  type: string;
  frequency: MockParam;
  start: ReturnType<typeof vi.fn>;
  stop: ReturnType<typeof vi.fn>;
}

interface MockBufferSourceNode {
  connect: ReturnType<typeof vi.fn>;
  buffer: { getChannelData: () => Float32Array } | null;
  start: ReturnType<typeof vi.fn>;
  stop: ReturnType<typeof vi.fn>;
}

function createMockAudioContext(initialState: AudioContextState = "running") {
  const createdGains: MockGainNode[] = [];
  const createdFilters: MockBiquadFilterNode[] = [];
  const createdOscillators: MockOscillatorNode[] = [];
  const createdBufferSources: MockBufferSourceNode[] = [];
  const createdBuffers: Float32Array[] = [];
  const instances: MockAudioContext[] = [];

  const mockParam = (): MockParam => ({
    value: 0,
    setValueAtTime: vi.fn(),
    linearRampToValueAtTime: vi.fn(),
    exponentialRampToValueAtTime: vi.fn(),
  });

  class MockAudioContext {
    state: AudioContextState = initialState;
    currentTime = 0;
    sampleRate = 44100;
    destination = { connect: vi.fn() };
    resume = vi.fn().mockResolvedValue(undefined);
    suspend = vi.fn().mockResolvedValue(undefined);

    constructor() {
      instances.push(this);
    }

    createGain() {
      const node: MockGainNode = { connect: vi.fn(), gain: mockParam() };
      createdGains.push(node);
      return node;
    }

    createBiquadFilter() {
      const node: MockBiquadFilterNode = {
        connect: vi.fn(),
        type: "lowpass",
        frequency: mockParam(),
        gain: mockParam(),
        Q: mockParam(),
      };
      createdFilters.push(node);
      return node;
    }

    createBuffer(_channels: number, length: number) {
      const data = new Float32Array(length);
      createdBuffers.push(data);
      return { getChannelData: () => data };
    }

    createBufferSource() {
      const node: MockBufferSourceNode = {
        connect: vi.fn(),
        buffer: null,
        start: vi.fn(),
        stop: vi.fn(),
      };
      createdBufferSources.push(node);
      return node;
    }

    createOscillator() {
      const node: MockOscillatorNode = {
        connect: vi.fn(),
        type: "sine",
        frequency: mockParam(),
        start: vi.fn(),
        stop: vi.fn(),
      };
      createdOscillators.push(node);
      return node;
    }
  }

  return {
    MockAudioContext,
    instances,
    createdGains,
    createdFilters,
    createdOscillators,
    createdBufferSources,
    createdBuffers,
  };
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("createSoundEngine", () => {
  it("initializes master gain, 4800 Hz highshelf filter, and deterministic seeded noise buffer", () => {
    const { MockAudioContext, createdGains, createdFilters, createdBuffers } =
      createMockAudioContext();
    vi.stubGlobal("AudioContext", MockAudioContext);
    vi.spyOn(performance, "now").mockReturnValue(1000);

    const engine = createSoundEngine({ isEnabled: () => true });
    engine.playSound("toggle.on");

    expect(createdGains[0]?.gain.value).toBe(0.24);
    expect(createdFilters[0]?.type).toBe("highshelf");
    expect(createdFilters[0]?.frequency.value).toBe(4800);
    expect(createdFilters[0]?.gain.value).toBe(-4.5);

    const noise = createdBuffers[0];
    expect(noise).toBeDefined();
    expect(noise?.length).toBe(Math.floor(44100 * 0.5));
    const expectedFirst = (((0x51a9c3 * 1664525 + 1013904223) >>> 0) / 0xffffffff) * 2 - 1;
    expect(noise?.[0]).toBeCloseTo(expectedFirst, 6);
  });

  it("gates requireUnlocked before mutating cooldown state", () => {
    const { MockAudioContext, instances, createdOscillators } = createMockAudioContext("running");
    vi.stubGlobal("AudioContext", MockAudioContext);
    const now = vi.spyOn(performance, "now");

    const engine = createSoundEngine({ isEnabled: () => true });

    // Context is not initialized yet: requireUnlocked must return early without setting cooldown.
    now.mockReturnValue(1000);
    engine.playSound("copy.confirm", { requireUnlocked: true });
    expect(instances).toHaveLength(0);
    expect(createdOscillators).toHaveLength(0);

    // Playing immediately without requireUnlocked at the same timestamp must not be throttled.
    engine.playSound("copy.confirm");
    expect(instances).toHaveLength(1);
    const countAfterUnlock = createdOscillators.length;
    expect(countAfterUnlock).toBeGreaterThan(0);

    // If context transitions to suspended, requireUnlocked must again skip without mutating cooldown.
    const ctx = instances[0];
    expect(ctx).toBeDefined();
    if (ctx) {
      ctx.state = "suspended";
    }
    now.mockReturnValue(2000);
    engine.playSound("copy.confirm", { requireUnlocked: true });
    expect(createdOscillators).toHaveLength(countAfterUnlock);
    expect(ctx?.resume).not.toHaveBeenCalled();

    // Once running again at the same timestamp, requireUnlocked succeeds immediately.
    if (ctx) {
      ctx.state = "running";
    }
    engine.playSound("copy.confirm", { requireUnlocked: true });
    expect(createdOscillators.length).toBeGreaterThan(countAfterUnlock);
  });

  it("resumes suspended audio context when playing without requireUnlocked", () => {
    const { MockAudioContext, instances } = createMockAudioContext("suspended");
    vi.stubGlobal("AudioContext", MockAudioContext);
    vi.spyOn(performance, "now").mockReturnValue(1000);

    const engine = createSoundEngine({ isEnabled: () => true });
    engine.playSound("toggle.off");

    expect(instances).toHaveLength(1);
    expect(instances[0]?.resume).toHaveBeenCalledTimes(1);
  });

  it("suspends running audio context on document visibilitychange when hidden", () => {
    const { MockAudioContext, instances } = createMockAudioContext("running");
    vi.stubGlobal("AudioContext", MockAudioContext);
    vi.spyOn(performance, "now").mockReturnValue(1000);

    const engine = createSoundEngine({ isEnabled: () => true });
    engine.playSound("toggle.on");

    Object.defineProperty(document, "hidden", { value: true, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
    expect(instances[0]?.suspend).toHaveBeenCalledTimes(1);

    Object.defineProperty(document, "hidden", { value: false, configurable: true });
  });

  it("plays all 11 shared recipes and dispatches extra recipes with extra cooldowns", () => {
    const { MockAudioContext, createdOscillators, createdBufferSources } = createMockAudioContext();
    vi.stubGlobal("AudioContext", MockAudioContext);
    const now = vi.spyOn(performance, "now");

    const extraPlayed: string[] = [];
    const engine = createSoundEngine<"custom.chime">({
      isEnabled: () => true,
      extraCooldowns: { "custom.chime": 500 },
      playExtra: (id, { t, playTone }) => {
        extraPlayed.push(id);
        playTone({ at: t, dur: 0.05, freq: 880, gain: 0.2 });
      },
    });

    const sharedIds: SharedSoundId[] = [
      "segment.tick",
      "toggle.on",
      "toggle.off",
      "theme.light",
      "theme.dark",
      "fold.open",
      "fold.close",
      "copy.confirm",
      "overlay.open",
      "overlay.close",
      "feedback.error",
    ];

    let timestamp = 1000;
    for (const id of sharedIds) {
      now.mockReturnValue(timestamp);
      const before = createdOscillators.length + createdBufferSources.length;
      engine.playSound(id);
      const after = createdOscillators.length + createdBufferSources.length;
      expect(after).toBeGreaterThan(before);
      timestamp += 500;
    }

    now.mockReturnValue(10000);
    engine.playSound("custom.chime");
    expect(extraPlayed).toEqual(["custom.chime"]);

    now.mockReturnValue(10200);
    engine.playSound("custom.chime");
    expect(extraPlayed).toEqual(["custom.chime"]);

    now.mockReturnValue(10600);
    engine.playSound("custom.chime");
    expect(extraPlayed).toEqual(["custom.chime", "custom.chime"]);
  });

  it("resets audio context and cooldown state via resetForTests", () => {
    const { MockAudioContext, instances } = createMockAudioContext();
    vi.stubGlobal("AudioContext", MockAudioContext);
    vi.spyOn(performance, "now").mockReturnValue(1000);

    const engine = createSoundEngine({ isEnabled: () => true });
    engine.playSound("toggle.on");
    expect(instances).toHaveLength(1);

    engine.resetForTests();
    engine.playSound("toggle.on");
    expect(instances).toHaveLength(2);
  });
});
